use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

pub const DEFAULT_WINDOW: [u32; 2] = [785, 522];
pub const MIN_WINDOW: [u32; 2] = [765, 500];
// Recovery messages may appear in screenshots. Keep the location useful
// without expanding the profile directory or exposing a temporary filename.
const SETTINGS_LOCATION: &str = r"%APPDATA%\F1tExt\config.JSON";

#[derive(Clone, Copy)]
pub enum CloseAction {
    Request,
    Retry,
    Cancel,
    Discard,
}

#[derive(Default)]
enum Phase {
    #[default]
    Editing,
    AwaitingDecision,
    Exiting,
}

#[derive(Default)]
pub struct SaveState {
    phase: Phase,
    due: Option<Instant>,
    saved: bool,
    pub error: String,
}

impl SaveState {
    pub fn label(&self) -> Option<&'static str> {
        if !self.error.is_empty() {
            Some("Check preferences")
        } else if self.due.is_some() {
            Some("Save pending")
        } else if self.saved {
            Some("Preferences saved")
        } else {
            None
        }
    }

    pub fn record(&mut self, result: Result<(), String>) {
        self.saved = result.is_ok();
        self.error = result.err().unwrap_or_default();
    }

    pub fn pending(&self) -> bool {
        matches!(self.phase, Phase::AwaitingDecision)
    }

    pub fn exiting(&self) -> bool {
        matches!(self.phase, Phase::Exiting)
    }

    pub fn schedule(&mut self, now: Instant) {
        if matches!(self.phase, Phase::Editing) {
            self.due = Some(now + Duration::from_millis(500));
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.due
    }

    pub fn autosave(&mut self, now: Instant, save: impl FnOnce() -> Result<(), String>) -> bool {
        if self.due.is_none_or(|due| now < due) {
            return false;
        }
        self.due = None;
        self.record(save());
        true
    }

    pub fn close(&mut self, action: CloseAction, save: impl FnOnce() -> Result<(), String>) {
        use CloseAction::*;
        match (&self.phase, action) {
            (Phase::Editing, Request) | (Phase::AwaitingDecision, Retry) => {
                // The close attempt supersedes any outstanding debounced save, even on Cancel.
                self.due = None;
                self.phase = match save() {
                    Ok(()) => Phase::Exiting,
                    Err(error) => {
                        self.error = error;
                        Phase::AwaitingDecision
                    }
                };
            }
            (Phase::AwaitingDecision, Cancel) => self.phase = Phase::Editing,
            (Phase::AwaitingDecision, Discard) => self.phase = Phase::Exiting,
            _ => {}
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub arguments: String,
    pub locale: String,
    pub install: String,
    pub stream_proof: bool,
    pub auto_rename: bool,
    pub no_admin: bool,
    pub roles: [usize; 2],
    pub window_size: [u32; 2],
    pub multi_search: usize,
    pub player_name: String,
    pub builds_open: bool,
    pub game: crate::ready::Config,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            arguments: "--locale=en_US".into(),
            locale: "en_US".into(),
            install: String::new(),
            stream_proof: false,
            auto_rename: false,
            no_admin: false,
            roles: [0; 2],
            window_size: DEFAULT_WINDOW,
            multi_search: 0,
            player_name: String::new(),
            builds_open: false,
            game: Default::default(),
        }
    }
}

impl Preferences {
    fn path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("F1tExt/config.JSON"))
    }
    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }

    pub fn try_load() -> Result<Self, String> {
        Self::load_from(&Self::path().ok_or("APPDATA unavailable")?)
    }

    fn load_from(path: &Path) -> Result<Self, String> {
        let root = read_config(path)?;
        let old_path = path
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid config path")?
            .join("F1tRust/config.json");
        let mut prefs = fs::read(old_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default();
        // Existing shared values, including explicit false, win over old Rust settings.
        macro_rules! load {
            ($target:expr, $value:expr) => {
                if let Ok(value) = serde_json::from_value($value.clone()) {
                    $target = value;
                }
            };
        }
        load!(prefs.arguments, root["loginTab"]["leagueArgs"]);
        load!(prefs.locale, root["loginTab"]["language"]);
        load!(prefs.install, root["leaguePath"]);
        load!(prefs.stream_proof, root["streamProof"]);
        load!(prefs.auto_rename, root["autoRename"]);
        load!(prefs.no_admin, root["noAdmin"]);
        load!(prefs.window_size, root["rustWindowSize"]);
        load!(prefs.player_name, root["infoTab"]["playerName"]);
        load!(
            prefs.builds_open,
            root["uiSections"]["Manage builds & runes"]
        );
        let game = &root["gameTab"];
        load!(prefs.roles[0], game["indexFirstRole"]);
        load!(prefs.roles[1], game["indexSecondRole"]);
        load!(prefs.multi_search, game["indexMultiSearch"]);
        load!(prefs.game.enabled, game["autoAcceptEnabled"]);
        load!(prefs.game.delay_ms, game["autoAcceptDelay"]);
        load!(prefs.game.honor, game["autoHonor"]);
        load!(prefs.game.auto_lobby, game["autoLobby"]);
        load!(prefs.game.report_review, game["reportReview"]);
        let draft = &mut prefs.game.draft;
        for (index, key) in ["instalockId", "autoBanId"].into_iter().enumerate() {
            if let Some(id) = game[key].as_i64() {
                draft.chosen[index] = if id == -1 && index == 0 {
                    crate::champ_select::RANDOM_PICK
                } else {
                    id.max(0) as u64
                };
            }
        }
        load!(draft.immediate[0], game["instalockEnabled"]);
        load!(draft.immediate[1], game["autoBanEnabled"]);
        load!(draft.late[0], game["lockLateEnabled"]);
        load!(draft.late[1], game["banLateEnabled"]);
        load!(draft.late_seconds, game["lockLateSeconds"]);
        load!(draft.swap_mode, game["autoSwapResponse"]);
        load!(draft.swap_delay, game["autoSwapDelay"]);
        load!(draft.side_notification, game["sideNotification"]);
        load!(draft.message, game["instantMessage"]);
        load!(draft.message_delay, game["instantMessageDelay"]);
        load!(draft.message_count, game["instantMessageTimes"]);
        load!(draft.message_interval, game["instantMessageDelayTimes"]);
        prefs.normalize();
        Ok(prefs)
    }

    fn normalize(&mut self) {
        for role in &mut self.roles {
            if *role >= crate::game::POSITIONS.len() {
                *role = 0;
            }
        }
        for (size, minimum) in self.window_size.iter_mut().zip(MIN_WINDOW) {
            *size = (*size).clamp(minimum, 8192);
        }
        if self.multi_search >= crate::champ_select::SEARCH_SITES.len() {
            self.multi_search = 0;
        }
        self.game.delay_ms = self.game.delay_ms.clamp(0, 10000);
        let draft = &mut self.game.draft;
        draft.late_seconds = draft.late_seconds.clamp(1, 25);
        draft.swap_mode = draft.swap_mode.min(2);
        draft.swap_delay = draft.swap_delay.clamp(0, 5000);
        draft.message_delay = draft.message_delay.clamp(0, 10000);
        draft.message_count = draft.message_count.clamp(1, 10);
        draft.message_interval = draft.message_interval.clamp(0, 4000);
        for (immediate, late) in draft.immediate.iter_mut().zip(draft.late) {
            *immediate &= !late;
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("APPDATA unavailable")?;
        self.save_to(&path)
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        // Merge so C++-only and future fields survive a Rust save.
        let mut root = read_config(path)?;
        for section in ["loginTab", "gameTab", "infoTab", "uiSections"] {
            if !root[section].is_object() {
                root[section] = json!({});
            }
        }
        root["autoRename"] = json!(self.auto_rename);
        root["leaguePath"] = json!(self.install);
        root["streamProof"] = json!(self.stream_proof);
        root["noAdmin"] = json!(self.no_admin);
        root["rustWindowSize"] = json!(self.window_size);
        root["loginTab"]["language"] = json!(self.locale);
        root["loginTab"]["leagueArgs"] = json!(self.arguments);
        root["infoTab"]["playerName"] = json!(self.player_name);
        root["uiSections"]["Manage builds & runes"] = json!(self.builds_open);
        let game = &mut root["gameTab"];
        let draft = &self.game.draft;
        for (key, value) in [
            ("indexFirstRole", json!(self.roles[0])),
            ("indexSecondRole", json!(self.roles[1])),
            ("indexMultiSearch", json!(self.multi_search)),
            ("autoAcceptEnabled", json!(self.game.enabled)),
            ("autoAcceptDelay", json!(self.game.delay_ms)),
            ("autoHonor", json!(self.game.honor)),
            ("autoLobby", json!(self.game.auto_lobby)),
            ("reportReview", json!(self.game.report_review)),
            ("instalockEnabled", json!(draft.immediate[0])),
            ("autoBanEnabled", json!(draft.immediate[1])),
            (
                "instalockId",
                if draft.chosen[0] == crate::champ_select::RANDOM_PICK {
                    json!(-1)
                } else {
                    json!(draft.chosen[0])
                },
            ),
            ("autoBanId", json!(draft.chosen[1])),
            ("lockLateEnabled", json!(draft.late[0])),
            ("banLateEnabled", json!(draft.late[1])),
            ("lockLateSeconds", json!(draft.late_seconds)),
            ("autoSwapResponse", json!(draft.swap_mode)),
            ("autoSwapDelay", json!(draft.swap_delay)),
            ("sideNotification", json!(draft.side_notification)),
            ("instantMessage", json!(draft.message)),
            ("instantMessageDelay", json!(draft.message_delay)),
            ("instantMessageTimes", json!(draft.message_count)),
            ("instantMessageDelayTimes", json!(draft.message_interval)),
        ] {
            game[key] = value;
        }
        fs::create_dir_all(path.parent().ok_or("Invalid config path")?)
            .map_err(|error| format!("Could not create settings directory: {error}"))?;
        let tmp = path.with_extension(format!("rust-{}.tmp", std::process::id()));
        let bytes = serde_json::to_vec_pretty(&root).map_err(|error| error.to_string())?;
        let mut file = fs::File::create(&tmp).map_err(|error| {
            format!("Could not write a temporary copy of {SETTINGS_LOCATION}. {error}")
        })?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|error| format!("Could not save changes to {SETTINGS_LOCATION}. {error}"))?;
        drop(file);
        fs::rename(tmp, path)
            .map_err(|error| format!("Could not replace {SETTINGS_LOCATION}. {error}"))
    }
    pub fn set_locale(&mut self, locale: &str) {
        self.locale = locale.into();
        let mut updated = String::with_capacity(self.arguments.len());
        let mut start = 0;
        let mut copied = 0;
        let mut in_quotes = false;
        let mut backslashes = 0;
        for (end, character) in self
            .arguments
            .char_indices()
            .chain(std::iter::once((self.arguments.len(), ' ')))
        {
            if character == '"' && backslashes % 2 == 0 {
                in_quotes = !in_quotes;
            }
            backslashes = if character == '\\' {
                backslashes + 1
            } else {
                0
            };
            if character.is_ascii_whitespace() && !in_quotes {
                let arg = &self.arguments[start..end];
                let (value, quote) = if let Some(arg) =
                    arg.strip_prefix('"').and_then(|arg| arg.strip_suffix('"'))
                {
                    (arg, "\"")
                } else {
                    (arg, "")
                };
                if value.starts_with("--locale=") {
                    updated.push_str(&self.arguments[copied..start]);
                    updated.push_str(quote);
                    updated.push_str("--locale=");
                    updated.push_str(locale);
                    updated.push_str(quote);
                    copied = end;
                }
                start = end + character.len_utf8();
            }
        }
        updated.push_str(&self.arguments[copied..]);
        if copied == 0 {
            if !updated.is_empty()
                && !updated.ends_with(|character: char| character.is_ascii_whitespace())
            {
                updated.push(' ');
            }
            updated.push_str("--locale=");
            updated.push_str(locale);
        }
        self.arguments = updated;
    }
    fn installation(&self) -> Result<PathBuf, String> {
        if let Some(path) = self.install_path() {
            Ok(path)
        } else {
            Ok(crate::lcu::detected_lockfile()
                .parent()
                .ok_or("League installation path unavailable")?
                .to_owned())
        }
    }

    fn spawn(
        &self,
        executable: &std::path::Path,
        directory: &std::path::Path,
        prefix: &str,
    ) -> Result<(), String> {
        if !executable.is_file() {
            return Err("Client executable unavailable".into());
        }
        let arguments = format!("{prefix} {}", self.arguments);
        if self.no_admin {
            return crate::windows_ops::spawn_without_elevation(executable, &arguments, directory);
        }
        Command::new(executable)
            .current_dir(directory)
            .raw_arg(arguments)
            .spawn()
            .map_err(|_| "Could not launch the client")?;
        Ok(())
    }

    pub fn launch(&self) -> Result<(), String> {
        let install = self.installation()?;
        let adjacent = install
            .parent()
            .map(|p| p.join("Riot Client/RiotClientServices.exe"));
        let registered = std::env::var_os("ProgramData")
            .map(|dir| PathBuf::from(dir).join("Riot Games/RiotClientInstalls.json"))
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
            .and_then(|data| {
                ["rc_live", "rc_default"].into_iter().find_map(|key| {
                    data[key]
                        .as_str()
                        .map(PathBuf::from)
                        .filter(|path| path.is_file())
                })
            });
        let riot = registered.or(adjacent);
        if let Some(riot) = riot.filter(|p| p.is_file())
            && let Some(directory) = riot.parent()
            && self
                .spawn(
                    &riot,
                    directory,
                    "--launch-product=league_of_legends --launch-patchline=live",
                )
                .is_ok()
        {
            return Ok(());
        }
        self.spawn(&install.join("LeagueClient.exe"), &install, "")
    }

    pub fn launch_another(&self) -> Result<(), String> {
        let install = self.installation()?;
        self.spawn(
            &install.join("LeagueClient.exe"),
            &install,
            "--allow-multiple-clients",
        )
    }

    pub fn launch_legacy(&self) -> Result<(), String> {
        let install = self.installation()?;
        let yaml = fs::read_to_string(install.join("system.yaml"))
            .map_err(|_| "League system.yaml unavailable")?;
        let (prefix, _) = yaml
            .split_once("\nriotclient:")
            .ok_or("League system.yaml has no riotclient section")?;
        let folder = std::env::var_os("APPDATA")
            .map(|path| PathBuf::from(path).join("F1tRust"))
            .ok_or("F1tRust settings directory unavailable")?;
        fs::create_dir_all(&folder).map_err(|_| "Could not create the legacy client directory")?;
        let override_file = folder.join("legacy-system.yaml");
        fs::write(&override_file, format!("{prefix}\nriotclient:\n"))
            .map_err(|_| "Could not write legacy configuration")?;
        let arg = format!(
            "--system-yaml-override=\"{}\"",
            override_file.to_string_lossy()
        );
        self.spawn(&install.join("LeagueClient.exe"), &install, &arg)
    }

    // Keep an incomplete edit out of unrelated writes, including save on close.
    pub fn set_install(&mut self, input: &str) -> Result<(), &'static str> {
        let input = input.trim();
        if !input.is_empty() && Self::league_folder(input).is_none() {
            return Err("Path not saved. Select the folder containing LeagueClient.exe.");
        }
        self.install = input.into();
        Ok(())
    }

    pub fn install_path(&self) -> Option<PathBuf> {
        Self::league_folder(&self.install)
    }

    fn league_folder(input: &str) -> Option<PathBuf> {
        let path = PathBuf::from(input.trim());
        (path.is_absolute() && path.join("LeagueClient.exe").is_file()).then_some(path)
    }
}

fn read_config(path: &Path) -> Result<Value, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| {
                format!("Invalid settings in {SETTINGS_LOCATION}. The original file is unchanged.")
            }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(error) => Err(format!("Could not read {SETTINGS_LOCATION}. {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_edit_preserves_quoted_arguments_and_spacing() {
        let mut prefs = Preferences {
            arguments: r#" --test="keep  --locale=ja_JP \"quoted\""   "--locale=en_US" --tail "#
                .into(),
            ..Preferences::default()
        };
        prefs.set_locale("tr_TR");
        assert_eq!(prefs.locale, "tr_TR");
        assert_eq!(
            prefs.arguments,
            r#" --test="keep  --locale=ja_JP \"quoted\""   "--locale=tr_TR" --tail "#
        );
        prefs.arguments = r#"--test="keep  this""#.into();
        prefs.set_locale("fr_FR");
        assert_eq!(prefs.arguments, r#"--test="keep  this" --locale=fr_FR"#);
    }

    #[test]
    fn old_preferences_default_new_fields_and_game_settings_round_trip() {
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"roles":[4,5],"flash_on_d":true}"#).unwrap();
        assert_eq!(prefs.roles, [4, 5]);
        assert_eq!(prefs.window_size, DEFAULT_WINDOW);
        assert_eq!(prefs.game.draft.late_seconds, 3);

        prefs.window_size = [900, 620];
        prefs.multi_search = 2;
        prefs.game.enabled = true;
        prefs.game.delay_ms = 600;
        prefs.game.auto_lobby = true;
        prefs.game.report_review = true;
        prefs.game.session_generation = 0;
        prefs
            .game
            .preferred
            .push(("session-only".into(), "Player#TR1".into()));
        prefs.game.draft.chosen = [crate::champ_select::RANDOM_PICK, 103];
        prefs.game.draft.message = "test message".into();
        let restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(restored.window_size, [900, 620]);
        assert_eq!(restored.multi_search, 2);
        assert!(restored.game == prefs.game.saved());
        let mut switched = restored.game;
        switched.clear_session();
        assert!(switched.enabled);
        assert_eq!(switched.draft.message, "test message");
        assert_eq!(switched.draft.chosen[1], 103);
        assert_eq!(switched.delay_ms, 600);
    }

    struct ConfigFolder(crate::test_dir::TestDir);
    impl ConfigFolder {
        fn new() -> Self {
            let root = crate::test_dir::TestDir::new();
            fs::create_dir_all(root.join("F1tExt")).unwrap();
            fs::create_dir_all(root.join("F1tRust")).unwrap();
            Self(root)
        }
        fn path(&self) -> PathBuf {
            self.0.join("F1tExt/config.JSON")
        }
    }

    #[test]
    fn recovery_messages_identify_the_settings_file_without_the_profile_path() {
        let folder = ConfigFolder::new();
        let path = folder.path();
        let check = |message: String| {
            assert!(!message.contains(&*folder.0.as_ref().to_string_lossy()));
            assert!(message.contains(r"%APPDATA%\F1tExt\config.JSON"));
        };
        fs::write(&path, b"{broken").unwrap();
        check(read_config(&path).unwrap_err());
        check(Preferences::default().save_to(&path).unwrap_err());
        assert_eq!(fs::read(&path).unwrap(), b"{broken");

        fs::write(&path, b"{}").unwrap();
        let tmp = path.with_extension(format!("rust-{}.tmp", std::process::id()));
        fs::create_dir(&tmp).unwrap();
        let message = Preferences::default().save_to(&path).unwrap_err();
        assert!(!message.contains(".tmp"));
        check(message);
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        check(read_config(&path).unwrap_err());
    }

    #[test]
    fn capture_preference_round_trips_without_runtime_evidence() {
        use crate::capture::{Outcome, State};
        let folder = ConfigFolder::new();
        let path = folder.path();
        fs::write(
            folder.0.join("F1tRust/config.json"),
            br#"{"stream_proof":true}"#,
        )
        .unwrap();
        fs::write(&path, br#"{"future":{"keep":true}}"#).unwrap();
        let mut prefs = Preferences::load_from(&path).unwrap();
        assert!(prefs.stream_proof);
        let mut capture = State::startup(prefs.stream_proof, |_| Outcome::Windows {
            set: Err(5),
            read: Err(87),
        });
        assert!(capture.warning().is_some());
        assert_eq!(fs::read(&path).unwrap(), br#"{"future":{"keep":true}}"#);
        prefs.save_to(&path).unwrap();
        let mut expected = read_config(&path).unwrap();
        assert_eq!(expected["streamProof"], true);
        assert_eq!(expected["future"]["keep"], true);
        let removed = Outcome::Windows {
            set: Ok(()),
            read: Err(87),
        };
        assert!(capture.change(&mut prefs.stream_proof, false, removed));
        prefs.save_to(&path).unwrap();
        expected["streamProof"] = json!(false);
        assert_eq!(read_config(&path).unwrap(), expected);
        assert!(!Preferences::load_from(&path).unwrap().stream_proof);
        assert!(!capture.change(&mut prefs.stream_proof, true, Outcome::NoWindow));
        prefs.save_to(&path).unwrap();
        assert_eq!(read_config(&path).unwrap(), expected);
    }

    #[test]
    fn save_indicator_follows_the_write_and_never_calls_a_pending_edit_saved() {
        let mut saves = SaveState::default();
        let now = Instant::now();
        assert_eq!(saves.label(), None);
        saves.record(Ok(()));
        assert_eq!(saves.label(), Some("Preferences saved"));
        saves.schedule(now);
        assert!(!saves.autosave(now, || panic!("early save")));
        assert_eq!(saves.label(), Some("Save pending"));
        assert!(saves.autosave(now + Duration::from_millis(500), || Err("disk full".into())));
        assert_eq!(saves.label(), Some("Check preferences"));
        saves.record(Ok(()));
        assert!(saves.error.is_empty());
        assert_eq!(saves.label(), Some("Preferences saved"));
    }

    #[test]
    fn invalid_folder_edits_do_not_replace_the_last_valid_value_on_close() {
        let folder = ConfigFolder::new();
        let config = folder.path();
        let parent = config.parent().unwrap();
        fs::write(
            parent.join("LeagueClient.exe"),
            b"synthetic file, never launched",
        )
        .unwrap();
        let mut prefs = Preferences::default();
        prefs.set_install(&parent.to_string_lossy()).unwrap();
        assert_eq!(prefs.install_path().as_deref(), Some(parent));
        assert!(prefs.set_install("incomplete edit").is_err());
        let mut saves = SaveState::default();
        saves.close(CloseAction::Request, || prefs.save_to(&config));
        assert!(saves.exiting());
        assert_eq!(
            Preferences::load_from(&config)
                .unwrap()
                .install_path()
                .as_deref(),
            Some(parent)
        );
        prefs.set_install("   ").unwrap();
        assert!(prefs.install.is_empty());
        fs::remove_file(parent.join("LeagueClient.exe")).unwrap();
    }

    #[test]
    fn first_close_saves_once_and_ignores_queued_events() {
        let folder = ConfigFolder::new();
        let path = folder.path();
        let mut prefs = Preferences::load_from(&path).unwrap();
        prefs.no_admin = true;
        let mut saves = SaveState::default();
        let now = Instant::now();
        saves.schedule(now);
        saves.close(CloseAction::Request, || prefs.save_to(&path));
        assert!(saves.exiting());
        assert!(Preferences::load_from(&path).unwrap().no_admin);
        saves.close(CloseAction::Request, || panic!("duplicate close save"));
        saves.schedule(now);
        assert!(saves.deadline().is_none());
        assert!(!saves.autosave(now + Duration::from_secs(1), || panic!("late save")));
    }

    #[test]
    fn cancel_after_session_refresh_keeps_edits_and_drops_stale_saves() {
        let mut view = crate::ui::View::default();
        view.prefs.set_locale("tr_TR");
        view.ready.enabled = true;
        view.ready.session_generation = 42;
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        view.saves.schedule(now);
        view.saves
            .close(CloseAction::Request, || Err("locked".into()));
        assert!(view.saves.pending() && !view.saves.exiting());
        view.reset_session();
        assert_eq!(view.ready.session_generation, 0);
        assert!(view.saves.pending());
        view.saves
            .close(CloseAction::Request, || panic!("implicit retry"));
        view.saves.schedule(now);
        assert!(view.saves.deadline().is_none());
        assert!(!view.saves.autosave(later, || panic!("save behind dialog")));
        view.saves
            .close(CloseAction::Cancel, || panic!("save on cancel"));
        assert!(!view.saves.pending() && !view.saves.exiting());
        assert!(view.ready.enabled);
        assert_eq!(view.prefs.locale, "tr_TR");
        assert_eq!(view.saves.error, "locked");
        assert!(!view.saves.autosave(later, || panic!("stale timer")));
        view.saves.schedule(later);
        let due = later + Duration::from_millis(500);
        assert!(!view.saves.autosave(later, || panic!("too early")));
        assert!(view.saves.autosave(due, || Ok(())));
        assert!(view.saves.error.is_empty());
        view.saves.close(CloseAction::Request, || Ok(()));
        assert!(view.saves.exiting());
    }

    #[test]
    fn discard_after_failed_retry_preserves_invalid_settings() {
        let folder = ConfigFolder::new();
        let path = folder.path();
        for bytes in [b"{broken".as_slice(), b"[1,2,3]\r\n"] {
            fs::write(&path, bytes).unwrap();
            let mut saves = SaveState::default();
            let now = Instant::now();
            saves.schedule(now);
            for action in [CloseAction::Request, CloseAction::Retry] {
                saves.close(action, || Preferences::default().save_to(&path));
                assert!(saves.pending() && !saves.exiting());
                assert!(saves.error.contains("Invalid settings"));
                assert_eq!(fs::read(&path).unwrap(), bytes);
            }
            saves.close(CloseAction::Discard, || panic!("write on discard"));
            assert!(saves.exiting());
            assert!(!saves.autosave(now + Duration::from_secs(1), || panic!("late write")));
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn retry_updates_error_then_saves_after_temporary_file_is_unblocked() {
        let folder = ConfigFolder::new();
        let path = folder.path();
        let tmp = path.with_extension(format!("rust-{}.tmp", std::process::id()));
        let bytes = br#"{"future":true,"noAdmin":false}"#;
        fs::write(&path, bytes).unwrap();
        let mut prefs = Preferences::load_from(&path).unwrap();
        prefs.no_admin = true;
        fs::create_dir(&tmp).unwrap();
        let mut saves = SaveState::default();
        let mut attempts = 0;
        let mut save = || {
            attempts += 1;
            if attempts == 1 {
                return Err("first error".into());
            }
            prefs.save_to(&path)
        };
        saves.close(CloseAction::Request, &mut save);
        assert_eq!(saves.error, "first error");
        saves.close(CloseAction::Retry, &mut save);
        assert!(saves.pending());
        assert!(saves.error.contains("Could not write"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_dir(&tmp).unwrap();
        saves.close(CloseAction::Retry, &mut save);
        assert_eq!(attempts, 3);
        assert!(saves.exiting());
        let root = read_config(&path).unwrap();
        assert_eq!(root["noAdmin"], true);
        assert_eq!(root["future"], true);
    }

    #[test]
    fn shared_config_restores_cpp_settings_and_replaces_existing_file_in_both_directions() {
        let folder = ConfigFolder::new();
        let path = folder.path();
        let original = json!({
            "window": {"width": 800, "height": 560},
            "ignoredVersions": ["legacy"], "futureSetting": {"keep": true},
            "uiSections": {"Manage builds & runes": true, "Honor": false},
            "gameTab": {
                "sideNotification": true, "autoAcceptEnabled": true, "autoHonor": true,
                "autoLobby": true, "reportReview": true,
                "autoAcceptDelay": 800, "instalockId": -1, "autoBanId": 103,
                "instalockEnabled": true, "autoBanEnabled": true,
                "lockLateEnabled": false, "banLateEnabled": true, "lockLateSeconds": 5,
                "indexFirstRole": 4, "indexSecondRole": 5, "indexMultiSearch": 2,
                "instantMessage": "hello", "instantMessageDelay": 100,
                "instantMessageTimes": 3, "instantMessageDelayTimes": 200,
                "autoSwapResponse": 2, "autoSwapDelay": 1500, "flashOnD": true
            },
            "loginTab": {"language":"tr_TR", "leagueArgs":"--locale=tr_TR"},
            "infoTab": {"playerName":"Player#TEST"},
            "leaguePath":"C:/League", "streamProof":true, "autoRename":true, "noAdmin":true
        });
        fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
        let mut prefs = Preferences::load_from(&path).unwrap();
        assert!(prefs.game.draft.side_notification && prefs.game.enabled && prefs.game.honor);
        assert!(prefs.game.auto_lobby && prefs.game.report_review);
        assert_eq!(
            prefs.game.draft.chosen,
            [crate::champ_select::RANDOM_PICK, 103]
        );
        assert_eq!(prefs.game.draft.immediate, [true, false]);
        assert_eq!(prefs.game.draft.late, [false, true]);
        assert_eq!(prefs.game.draft.late_seconds, 5);
        assert_eq!(prefs.roles, [4, 5]);
        assert_eq!(prefs.player_name, "Player#TEST");
        assert!(prefs.builds_open && prefs.stream_proof && prefs.auto_rename && prefs.no_admin);

        for enabled in [false, true, false] {
            prefs.game.draft.side_notification = enabled;
            prefs.game.enabled = enabled;
            prefs.game.honor = enabled;
            prefs.game.auto_lobby = enabled;
            prefs.game.report_review = enabled;
            prefs.builds_open = enabled;
            prefs.window_size = [900, 630];
            prefs.save_to(&path).unwrap();
            let restored = Preferences::load_from(&path).unwrap();
            assert!(restored.game == prefs.game.saved());
            assert_eq!(restored.builds_open, enabled);
            assert_eq!(restored.window_size, prefs.window_size);
            assert_eq!(restored.arguments, prefs.arguments);
            assert_eq!(restored.multi_search, prefs.multi_search);
            let saved = read_config(&path).unwrap();
            assert_eq!(saved["gameTab"]["sideNotification"], enabled);
            assert_eq!(saved["window"], original["window"]);
            assert_eq!(saved["futureSetting"], original["futureSetting"]);
            assert_eq!(saved["ignoredVersions"], original["ignoredVersions"]);
            assert_eq!(saved["uiSections"]["Honor"], false);
            assert_eq!(saved["gameTab"]["flashOnD"], true);
        }
    }

    #[test]
    fn old_rust_migration_preserves_false_shared_values_and_missing_fields() {
        let folder = ConfigFolder::new();
        let mut old = Preferences::default();
        old.game.draft.side_notification = true;
        old.game.enabled = true;
        old.window_size = [1000, 700];
        old.roles = [4, 5];
        fs::write(
            folder.0.join("F1tRust/config.json"),
            serde_json::to_vec(&old).unwrap(),
        )
        .unwrap();
        let mut prefs = Preferences::load_from(&folder.path()).unwrap();
        assert!(prefs.game.enabled && prefs.game.draft.side_notification);
        fs::write(
            folder.path(),
            br#"{"gameTab":{"sideNotification":false,"autoAcceptEnabled":false}}"#,
        )
        .unwrap();
        prefs = Preferences::load_from(&folder.path()).unwrap();
        assert!(!prefs.game.enabled && !prefs.game.draft.side_notification);
        assert_eq!(prefs.roles, [4, 5]);
        assert_eq!(prefs.window_size, [1000, 700]);
    }

    #[test]
    fn invalid_or_unreadable_config_is_not_overwritten() {
        let folder = ConfigFolder::new();
        fs::write(folder.path(), b"incomplete config").unwrap();
        assert!(Preferences::load_from(&folder.path()).is_err());
        assert!(Preferences::default().save_to(&folder.path()).is_err());
        assert_eq!(fs::read(folder.path()).unwrap(), b"incomplete config");
        let unreadable = folder.0.join("F1tExt");
        assert!(Preferences::default().save_to(&unreadable).is_err());
    }
}
