use reqwest::blocking::Client;
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::Duration,
};

pub type Result<T> = std::result::Result<T, String>;
static SELECTED_PROCESS: AtomicU32 = AtomicU32::new(0);
const DEFAULT_LEAGUE_INSTALL: &str = r"C:\Riot Games\League of Legends";

pub fn selected_process() -> u32 {
    SELECTED_PROCESS.load(Ordering::Relaxed)
}

pub fn select_process(pid: u32) -> Result<()> {
    if pid != 0 {
        crate::windows_ops::league_connection(pid)?;
    }
    SELECTED_PROCESS.store(pid, Ordering::Relaxed);
    Ok(())
}

// Deliberately no Debug implementation: the lockfile contains a credential.
#[derive(PartialEq, Eq)]
struct Session {
    pid: u32,
    port: u16,
    token: String,
}

impl Session {
    fn parse(text: &str) -> Option<Self> {
        Self::parse_for(text, "LeagueClient")
    }

    fn parse_for(text: &str, expected_name: &str) -> Option<Self> {
        let fields: Vec<_> = text.trim().split(':').collect();
        let [name, pid, port, token, scheme] = fields.as_slice() else {
            return None;
        };
        if *name != expected_name || *scheme != "https" || token.is_empty() {
            return None;
        }
        let (pid, port) = (pid.parse().ok()?, port.parse().ok()?);
        (pid != 0 && port != 0).then(|| Self {
            pid,
            port,
            token: token.to_string(),
        })
    }
}

pub fn lockfile() -> PathBuf {
    if let Some(path) = std::env::var_os("F1T_LEAGUE_LOCKFILE") {
        return path.into();
    }
    if let Some(path) = crate::preferences::Preferences::load().install_path() {
        return path.join("lockfile");
    }
    detected_lockfile()
}

pub fn detected_lockfile() -> PathBuf {
    if let Some(path) = std::env::var_os("F1T_LEAGUE_LOCKFILE") {
        return path.into();
    }
    let dir = std::env::var_os("APPDATA").map(PathBuf::from);
    if let Some(dir) = dir
        && let Ok(data) = fs::read(dir.join("F1tExt/config.JSON"))
        && let Ok(value) = serde_json::from_slice::<Value>(&data)
        && let Some(path) = value["leaguePath"].as_str().filter(|p| !p.is_empty())
    {
        let candidate = Path::new(path).join("lockfile");
        if candidate.is_file() || Path::new(path).join("LeagueClient.exe").is_file() {
            return candidate;
        }
    }
    detect_league_installation()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_LEAGUE_INSTALL))
        .join("lockfile")
}

fn riot_install_from_metadata(metadata: &str) -> Option<PathBuf> {
    let value = metadata.lines().find_map(|line| {
        line.trim_start()
            .strip_prefix("product_install_full_path:")
            .map(str::trim)
    })?;
    let value = if let Some(path) = value
        .strip_prefix('"')
        .and_then(|path| path.strip_suffix('"'))
    {
        path.replace(r"\\", r"\")
    } else if let Some(path) = value
        .strip_prefix('\'')
        .and_then(|path| path.strip_suffix('\''))
    {
        path.replace("''", "'")
    } else {
        value.to_owned()
    };
    let path = PathBuf::from(value);
    path.is_absolute().then_some(path)
}

pub fn detect_league_installation() -> Option<PathBuf> {
    let override_dir = std::env::var_os("F1T_LEAGUE_LOCKFILE")
        .and_then(|path| PathBuf::from(path).parent().map(Path::to_owned));
    let riot_install = || {
        let base = PathBuf::from(std::env::var_os("ProgramData")?);
        let metadata = fs::read_to_string(base.join(
            "Riot Games/Metadata/league_of_legends.live/league_of_legends.live.product_settings.yaml",
        ))
        .ok()?;
        riot_install_from_metadata(&metadata).filter(|path| path.join("LeagueClient.exe").is_file())
    };
    override_dir
        .filter(|path| path.join("LeagueClient.exe").is_file())
        .or_else(riot_install)
        .or_else(|| {
            let default = PathBuf::from(DEFAULT_LEAGUE_INSTALL);
            default
                .join("LeagueClient.exe")
                .is_file()
                .then_some(default)
        })
}

// A worker must match the stats client's actual session, not its independent
// generation counter. This handle neither copies nor keeps a credential alive.
#[derive(Clone, Default)]
pub struct Binding(Weak<Session>);

impl Binding {
    pub fn matches(&self, client: &Lcu) -> bool {
        self.0
            .upgrade()
            .is_some_and(|owner| client.session.as_ref() == Some(&owner))
    }

    pub fn active(&self) -> bool {
        self.0.strong_count() != 0
    }
}

#[cfg(test)]
type AfterMock = Box<dyn FnMut(&str) + Send>;

pub struct Lcu {
    path: PathBuf,
    riot: bool,
    process: Option<u32>,
    session: Option<Arc<Session>>,
    http: Option<Client>,
    pub generation: u64,
    pub requests: u64,
    mock: Option<std::collections::VecDeque<MockRequest>>,
    #[cfg(test)]
    pub after_mock: Option<AfterMock>,
}

pub(crate) struct MockRequest {
    pub method: reqwest::Method,
    pub endpoint: &'static str,
    pub body: Option<Value>,
    pub result: Result<Value>,
}

// A failure after dispatch cannot establish whether a write took effect.
// Keep read errors and the existing route-absence signal stable for callers.
fn response_error(write: bool, reason: &str) -> String {
    if write {
        format!("Outcome unknown. {reason}. Check the client before repeating the action.")
    } else {
        reason.to_owned()
    }
}

fn status_error(write: bool, code: u16) -> String {
    if write && code != 404 {
        crate::automation::Outcome::http(code).message()
    } else {
        format!("Client returned HTTP {code}")
    }
}

impl Lcu {
    pub fn binding(&self) -> Binding {
        Binding(
            self.session
                .as_ref()
                .map(Arc::downgrade)
                .unwrap_or_default(),
        )
    }

    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            riot: false,
            process: None,
            session: None,
            http: None,
            generation: 0,
            requests: 0,
            mock: None,
            #[cfg(test)]
            after_mock: None,
        }
    }

    pub(crate) fn mocked(steps: impl IntoIterator<Item = MockRequest>) -> Self {
        let mut lcu = Self::new(PathBuf::new());
        lcu.generation = 1;
        lcu.mock = Some(steps.into_iter().collect());
        lcu
    }

    #[cfg(test)]
    pub(crate) fn assert_mock_complete(&self) {
        assert!(self.mock.as_ref().unwrap().is_empty());
    }

    pub fn riot() -> Result<Self> {
        let pid = selected_process();
        if pid != 0 {
            return Ok(Self {
                riot: true,
                ..Self::for_process(pid)
            });
        }
        let local = std::env::var_os("LOCALAPPDATA").ok_or("Riot Client config unavailable")?;
        let mut client =
            Self::new(PathBuf::from(local).join("Riot Games/Riot Client/Config/lockfile"));
        client.riot = true;
        Ok(client)
    }

    pub fn for_process(pid: u32) -> Self {
        Self {
            process: Some(pid),
            ..Self::new(PathBuf::new())
        }
    }

    pub fn refresh(&mut self) -> Result<bool> {
        // The offline Stats driver supplies its own session changes. A scripted
        // client must never fall through to process or lockfile discovery.
        if self.mock.is_some() {
            return Err("Offline client".into());
        }
        let pid = self
            .process
            .unwrap_or_else(|| if self.riot { 0 } else { selected_process() });
        let current = if pid == 0 {
            fs::read_to_string(&self.path).ok().and_then(|s| {
                if self.riot {
                    Session::parse_for(&s, "Riot Client")
                } else {
                    Session::parse(&s)
                }
            })
        } else {
            let connection = if self.riot {
                crate::windows_ops::riot_connection(pid)
            } else {
                crate::windows_ops::league_connection(pid)
            };
            connection
                .ok()
                .map(|(port, token)| Session { pid, port, token })
        };
        if self.session.as_deref() != current.as_ref() {
            self.generation += 1;
            self.session = current.map(Arc::new);
            self.http = None;
        }
        if self.session.is_some() && self.http.is_none() {
            // This client only sends to HTTPS loopback; never inherit proxy or follow redirects.
            self.http = Some(
                Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .danger_accept_invalid_certs(true)
                    .connect_timeout(Duration::from_millis(750))
                    .timeout(Duration::from_millis(2500))
                    .pool_max_idle_per_host(2)
                    .build()
                    .map_err(|_| "Could not initialize local HTTP client")?,
            );
        }
        Ok(self.session.is_some())
    }

    pub fn get(&mut self, generation: u64, endpoint: &str) -> Result<Value> {
        self.request(generation, reqwest::Method::GET, endpoint, None)
    }

    pub(crate) fn request(
        &mut self,
        generation: u64,
        method: reqwest::Method,
        endpoint: &str,
        body: Option<&Value>,
    ) -> Result<Value> {
        if let Some(requests) = &mut self.mock {
            assert_eq!(generation, self.generation);
            let step = requests.pop_front().expect("unexpected mock request");
            assert_eq!(method, step.method);
            assert_eq!(endpoint, step.endpoint);
            assert_eq!(body, step.body.as_ref());
            #[cfg(test)]
            if let Some(after) = &mut self.after_mock {
                after(endpoint);
            }
            return step.result;
        }
        let write = method != reqwest::Method::GET;
        let response = self
            .prepare(generation, method, endpoint, body)?
            .send()
            .map_err(|error| {
                response_error(
                    write,
                    if error.is_timeout() {
                        "Client request timed out"
                    } else {
                        "Client request failed"
                    },
                )
            })?;
        if !response.status().is_success() {
            return Err(status_error(write, response.status().as_u16()));
        }
        let bytes = response
            .bytes()
            .map_err(|_| response_error(write, "Could not read client response"))?;
        if bytes.is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_slice(&bytes)
                .map_err(|_| response_error(write, "Invalid client response"))
        }
    }

    fn prepare(
        &mut self,
        generation: u64,
        method: reqwest::Method,
        endpoint: &str,
        body: Option<&Value>,
    ) -> Result<reqwest::blocking::RequestBuilder> {
        if !self.refresh()? || generation != self.generation {
            return Err("Client connection changed".into());
        }
        let allowed = if self.riot {
            matches!(
                endpoint,
                "/chat/v1/suspend" | "/chat/v1/resume" | "/chat/v5/participants"
            )
        } else {
            endpoint.starts_with("/lol-")
                || matches!(
                    endpoint,
                    "/riotclient/ux-show"
                        | "/riotclient/ux-minimize"
                        | "/riotclient/kill-and-restart-ux"
                        | "/riotclient/region-locale"
                        | "/process-control/v1/process/quit"
                )
        };
        if !allowed {
            return Err("Unsupported local route".into());
        }
        let session = self.session.as_ref().ok_or("No client session")?;
        self.requests += 1;
        let mut request = self
            .http
            .as_ref()
            .ok_or("No HTTP client")?
            .request(
                method,
                format!("https://127.0.0.1:{}{endpoint}", session.port),
            )
            .basic_auth("riot", Some(&session.token));
        if let Some(body) = body {
            request = request.json(body);
        }
        Ok(request)
    }

    // These mutations consume only the HTTP acknowledgement. A body cannot
    // prove the effect, and a missing body must never cause another write.
    pub fn automate(
        &mut self,
        generation: u64,
        method: reqwest::Method,
        endpoint: &str,
        body: Option<&Value>,
        current: &dyn Fn() -> bool,
    ) -> Option<crate::automation::Outcome> {
        use crate::automation::Outcome;
        #[cfg(test)]
        if self.mock.is_some() {
            if self.generation != generation || !current() {
                return None;
            }
            // A scripted preparation failure checks the intended route and body
            // without counting a send. All other steps simulate dispatch.
            let result = self.request(generation, method, endpoint, body);
            if result.as_ref().err().map(String::as_str) == Some("Client connection changed") {
                return Some(Outcome::NotSent("client unavailable or changed"));
            }
            self.requests += 1;
            return Some(match result {
                Ok(_) => Outcome::Acknowledged,
                Err(error) if error == "Client request timed out" => Outcome::Unknown("timeout"),
                Err(error) => error
                    .strip_prefix("Client returned HTTP ")
                    .and_then(|s| s.parse().ok())
                    .map_or(Outcome::Unknown("transport error"), Outcome::http),
            });
        }
        let Ok(request) = self.prepare(generation, method, endpoint, body) else {
            return Some(Outcome::NotSent("client unavailable or changed"));
        };
        if !current() {
            return None;
        }
        Some(match request.send() {
            Ok(response) => Outcome::http(response.status().as_u16()),
            Err(error) if error.is_timeout() => Outcome::Unknown("timeout"),
            Err(_) => Outcome::Unknown("transport error"),
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn write_errors_distinguish_access_denial_and_lost_results_from_read_errors() {
        use super::{response_error, status_error};
        for reason in [
            "Client request timed out",
            "Client request failed",
            "Could not read client response",
            "Invalid client response",
        ] {
            assert_eq!(response_error(false, reason), reason);
            let message = response_error(true, reason);
            assert!(message.contains("Outcome unknown") && message.contains(reason));
        }
        assert_eq!(status_error(false, 500), "Client returned HTTP 500");
        assert!(status_error(true, 500).contains("unknown"));
        assert!(status_error(true, 403).contains("rejected"));
        assert_eq!(status_error(true, 404), "Client returned HTTP 404");
    }

    use super::Session;

    #[test]
    fn worker_ownership_requires_the_same_live_client_even_if_generation_numbers_agree() {
        use super::{Arc, Lcu, PathBuf};
        let session = || {
            Arc::new(Session {
                pid: 7,
                port: 1234,
                token: String::new(),
            })
        };
        let mut stats = Lcu::new(PathBuf::new());
        stats.session = Some(session());
        let binding = stats.binding();
        let mut worker = Lcu::new(PathBuf::new());
        worker.session = Some(session());
        worker.generation = 20;
        assert!(binding.matches(&worker));
        worker.generation = stats.generation;
        Arc::get_mut(worker.session.as_mut().unwrap()).unwrap().pid = 8;
        assert!(!binding.matches(&worker));
        worker.session = Some(session());
        stats.session = None;
        assert!(!binding.active() && !binding.matches(&worker));
    }

    #[test]
    fn detects_riot_install_paths_from_metadata() {
        use super::riot_install_from_metadata;
        use std::path::PathBuf;

        assert_eq!(
            riot_install_from_metadata(
                r#"  product_install_full_path: "D:\\Riot Games\\League of Legends""#
            ),
            Some(PathBuf::from(r"D:\Riot Games\League of Legends"))
        );
        assert_eq!(
            riot_install_from_metadata(
                "product_install_full_path: 'D:/Riot Games/League of Legends'"
            ),
            Some(PathBuf::from("D:/Riot Games/League of Legends"))
        );
        assert!(riot_install_from_metadata("product_install_full_path: relative/path").is_none());
    }
    #[test]
    fn validates_https_lockfile() {
        assert_eq!(
            Session::parse("LeagueClient:42:1234:sample:https\r\n")
                .unwrap()
                .port,
            1234
        );
        for invalid in [
            "LeagueClient:42:0:x:https",
            "LeagueClient:0:1234:x:https",
            "LeagueClient:42:1234::https",
            "LeagueClient:42:1234:x:http",
            "broken",
        ] {
            assert!(Session::parse(invalid).is_none());
        }
    }
}
