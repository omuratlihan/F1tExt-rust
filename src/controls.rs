use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const CHAT: &str = "/lol-chat/v1/me";
const GAME: &str = "/lol-game-settings/v1/game-settings";
const INPUT: &str = "/lol-game-settings/v1/input-settings";
const SCALE_ACK: &str = "Minimap scale request acknowledged. Read the scale to verify it.";
const CHALLENGES: &str = "/lol-challenges/v1/summary-player-data/local-player";

pub const RANKS: [&str; 10] = [
    "Iron",
    "Bronze",
    "Silver",
    "Gold",
    "Platinum",
    "Emerald",
    "Diamond",
    "Master",
    "Grandmaster",
    "Challenger",
];
pub const DIVISIONS: [&str; 5] = ["I", "II", "III", "IV", "None"];
pub const QUEUES: [(&str, &str); 8] = [
    ("Solo/Duo", "RANKED_SOLO_5x5"),
    ("Flex 5v5", "RANKED_FLEX_SR"),
    ("Legacy Flex 3v3", "RANKED_FLEX_TT"),
    ("TFT", "RANKED_TFT"),
    ("Hyper Roll", "RANKED_TFT_TURBO"),
    ("Double Up", "RANKED_TFT_DOUBLE_UP"),
    ("Arena", "CHERRY"),
    ("Unspecified", ""),
];

pub enum Badges {
    Clear,
    CopyFirst,
    Repeat(u64),
}

pub enum Action {
    Status(String),
    Availability(&'static str),
    ChatConnection(bool),
    ProfileIcon(i32),
    ChatIcon(i32),
    MasteryScore(i32),
    ChallengePoints(String),
    RankDisplay(Option<[usize; 3]>),
    ChallengeRank(usize),
    Banner,
    Badges(Badges),
    LoadSkins,
    Background(i32),
    ShowClient,
    HideClient,
    RestartUx,
    CloseClient,
    ClientPerformance(bool),
    Reconnect,
    ReadMinimap,
    SetMinimap(f32),
    ExportSettings,
    ImportSettings(u64, String),
    Misc(crate::misc::Action),
    Cleanup(crate::windows_ops::Maintenance),
    LaunchLegacy,
}

#[derive(Clone, Default)]
pub struct Panel {
    pub minimap: Option<f32>,
    pub notice: String,
    pub skins: std::sync::Arc<[SkinGroup]>,
    pub groups: Vec<(u64, String)>,
    pub misc_notice: String,
    pub misc_details: String,
}

impl Panel {
    fn forget_minimap(&mut self) {
        self.minimap = None;
        if self.misc_notice == SCALE_ACK {
            self.misc_notice.clear();
            self.misc_details.clear();
        }
    }
}

pub struct SkinGroup {
    pub champion: String,
    pub skins: Vec<(i32, String)>,
}

pub fn client_list() -> Result<Vec<(u32, String)>> {
    Ok(crate::windows_ops::league_clients()?
        .into_iter()
        .map(|pid| {
            let mut client = Lcu::for_process(pid);
            let name = if client.refresh().ok() == Some(true) {
                client
                    .get(client.generation, "/lol-summoner/v1/current-summoner")
                    .ok()
                    .map(|player| crate::stats::person(&player).name)
                    .unwrap_or_default()
            } else {
                String::new()
            };
            (pid, name)
        })
        .collect())
}

pub fn read_minimap(lcu: &mut Lcu, generation: u64) -> Result<f32> {
    let value = lcu.get(generation, GAME)?;
    value["HUD"]["MinimapScale"]
        .as_f64()
        .map(|scale| scale as f32)
        .ok_or_else(|| "Minimap scale unavailable".into())
}

fn challenge_preferences(summary: &Value) -> Result<Value> {
    let mut prefs = serde_json::Map::new();
    let id_text = |value: &Value| {
        value
            .as_str()
            .map(str::to_owned)
            .or_else(|| value.as_i64().map(|id| id.to_string()))
    };
    let title = id_text(&summary["title"]["itemId"]);
    if let Some(title) = title.filter(|id| !id.is_empty() && id != "-1") {
        prefs.insert("title".into(), json!(title));
    }
    if let Some(banner) = id_text(&summary["bannerId"]).filter(|id| !id.is_empty()) {
        prefs.insert("bannerAccent".into(), json!(banner));
    }
    let challenges = summary["topChallenges"]
        .as_array()
        .ok_or("Challenge preferences unavailable")?;
    let ids: Vec<_> = challenges
        .iter()
        .filter_map(|entry| {
            entry["id"]
                .as_u64()
                .or_else(|| entry["id"].as_str()?.parse().ok())
        })
        .collect();
    prefs.insert("challengeIds".into(), json!(ids));
    Ok(Value::Object(prefs))
}

fn backup_base() -> Result<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "APPDATA unavailable".into())
}

fn settings_backup(base: &Path) -> PathBuf {
    base.join("F1tExt/game_settings_backup.JSON")
}

fn read_settings_backup(base: &Path) -> Result<Value> {
    use std::io::ErrorKind;

    let bytes = match fs::read(settings_backup(base)) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::read(base.join("F1tRust/game_settings_backup.json")).map_err(|error| {
                if error.kind() == ErrorKind::NotFound {
                    "No settings backup found; export first".into()
                } else {
                    format!("Could not read the legacy F1tRust backup: {error}")
                }
            })?
        }
        Err(error) => return Err(format!("Could not read the F1tExt backup: {error}")),
        Ok(bytes) => bytes,
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid backup JSON")?;
    validate_backup(&value)?;
    Ok(value)
}

fn validate_backup(payload: &Value) -> Result<()> {
    if payload["gameSettings"].is_object() && payload["inputSettings"].is_object() {
        Ok(())
    } else {
        Err("Backup must contain both game and input settings objects".into())
    }
}

fn import_settings(lcu: &mut Lcu, generation: u64, panel: &mut Panel, base: &Path) -> Result<()> {
    let value = read_settings_backup(base)?;
    // The two writes are independent. Even a lost first response can change the HUD.
    panel.forget_minimap();
    lcu.request(
        generation,
        Method::PATCH,
        GAME,
        Some(&value["gameSettings"]),
    )
    .map_err(|e| format!("Input settings were not sent. Game settings request — {e}"))?;
    lcu.request(
        generation,
        Method::PATCH,
        INPUT,
        Some(&value["inputSettings"]),
    )
    .map_err(|e| format!("Game settings request acknowledged. Input settings request — {e}"))?;
    panel.notice = "Game and input settings requests acknowledged. Check both in League.".into();
    Ok(())
}

pub fn run(lcu: &mut Lcu, generation: u64, panel: &mut Panel, action: Action) -> Result<()> {
    if !matches!(action, Action::Misc(crate::misc::Action::LoadGroups)) {
        panel.notice.clear();
    }
    let profile_notice = match &action {
        Action::Status(_) => Some("Status request acknowledged"),
        Action::Availability(_) => Some("Presence request acknowledged"),
        Action::ProfileIcon(_) => Some("Profile icon request acknowledged"),
        Action::ChatIcon(_) => Some("Chat icon request acknowledged"),
        Action::MasteryScore(_) => Some("Mastery display request acknowledged"),
        Action::RankDisplay(Some(_)) => Some("Rank display request acknowledged"),
        Action::RankDisplay(None) => Some("Clear rank request acknowledged"),
        Action::Banner => Some("Hide banner request acknowledged"),
        Action::Badges(_) => Some("Badge request acknowledged"),
        Action::ChallengePoints(_) => Some("Challenge points request acknowledged"),
        Action::ChallengeRank(_) => Some("Challenge rank request acknowledged"),
        _ => None,
    };
    let (method, endpoint, body) = match action {
        Action::ClientPerformance(restore) => {
            let result = crate::client_performance::run(lcu, generation, restore);
            let message = match &result {
                Ok(message) | Err(message) => message,
            };
            panel.misc_notice.clone_from(message);
            panel.misc_details.clone_from(message);
            return result.map(|_| ());
        }
        Action::Misc(action) => {
            let result = crate::misc::run(
                lcu,
                generation,
                &mut panel.groups,
                &mut panel.misc_details,
                action,
            );
            match &result {
                Ok(notice) if !notice.is_empty() => {
                    panel.misc_notice.clone_from(notice);
                    if panel.misc_details.is_empty() {
                        panel.misc_details.clone_from(notice);
                    }
                }
                Err(error) => {
                    panel.misc_notice.clone_from(error);
                    panel.misc_details.clone_from(error);
                }
                _ => {}
            }
            return result.map(|_| ());
        }
        Action::Cleanup(approved) => {
            panel.notice = crate::windows_ops::cleanup(approved)?;
            return Ok(());
        }
        Action::LaunchLegacy => {
            if lcu.refresh()? {
                if lcu.get(generation, "/lol-gameflow/v1/gameflow-phase")? != "None" {
                    return Err(
                        "Leave the current room or game before launching the legacy client".into(),
                    );
                }
                lcu.request(
                    generation,
                    Method::POST,
                    "/process-control/v1/process/quit",
                    None,
                )?;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while lcu.refresh()? {
                    if std::time::Instant::now() >= deadline {
                        return Err("The current client did not close".into());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            crate::lcu::select_process(0)?;
            crate::preferences::Preferences::load().launch_legacy()?;
            panel.notice = "Legacy client launch requested".into();
            return Ok(());
        }
        Action::Status(value) => (Method::PUT, CHAT, Some(json!({"statusMessage":value}))),
        Action::Availability(value) => (Method::PUT, CHAT, Some(json!({"availability":value}))),
        Action::ChatConnection(resume) => {
            let mut riot = Lcu::riot()?;
            if !riot.refresh()? {
                return Err("Riot chat client not available".into());
            }
            let (path, body) = if resume {
                ("/chat/v1/resume", None)
            } else {
                ("/chat/v1/suspend", Some(json!({"config":"disable"})))
            };
            riot.request(riot.generation, Method::POST, path, body.as_ref())?;
            panel.notice = if resume {
                "Chat reconnect request acknowledged"
            } else {
                "Chat disconnect request acknowledged"
            }
            .into();
            return Ok(());
        }
        Action::ProfileIcon(value) => (
            Method::PUT,
            "/lol-summoner/v1/current-summoner/icon",
            Some(json!({"profileIconId":value})),
        ),
        Action::ChatIcon(value) => (Method::PUT, CHAT, Some(json!({"icon":value}))),
        Action::MasteryScore(value) => (
            Method::PUT,
            CHAT,
            Some(json!({"lol":{"masteryScore":value.to_string()}})),
        ),
        Action::ChallengePoints(value) => (
            Method::PUT,
            CHAT,
            Some(json!({"lol":{"challengePoints":value}})),
        ),
        Action::RankDisplay(rank) => {
            let (tier, division, queue) = rank.map_or_else(
                || (String::new(), "", ""),
                |[tier, division, queue]| {
                    (
                        RANKS[tier].to_ascii_uppercase(),
                        if division == DIVISIONS.len() - 1 {
                            ""
                        } else {
                            DIVISIONS[division]
                        },
                        QUEUES[queue].1,
                    )
                },
            );
            (
                Method::PUT,
                CHAT,
                Some(json!({"lol":{
                    "rankedLeagueTier":tier,"rankedLeagueDivision":division,"rankedLeagueQueue":queue
                }})),
            )
        }
        Action::ChallengeRank(rank) => (
            Method::PUT,
            CHAT,
            Some(json!({"lol":{"challengeCrystalLevel":RANKS[rank].to_ascii_uppercase()}})),
        ),
        Action::Banner | Action::Badges(_) => {
            let mut prefs = challenge_preferences(&lcu.get(generation, CHALLENGES)?)?;
            match action {
                Action::Banner => prefs["bannerAccent"] = json!("2"),
                Action::Badges(Badges::Clear) => prefs["challengeIds"] = json!([]),
                Action::Badges(Badges::CopyFirst) => {
                    let first = prefs["challengeIds"][0]
                        .as_u64()
                        .ok_or("Choose a badge in the client first")?;
                    prefs["challengeIds"] = json!([first, first, first]);
                }
                Action::Badges(Badges::Repeat(id)) => prefs["challengeIds"] = json!([id, id, id]),
                _ => unreachable!(),
            }
            (
                Method::POST,
                "/lol-challenges/v1/update-player-preferences/",
                Some(prefs),
            )
        }
        Action::LoadSkins => {
            if panel.skins.is_empty() {
                let catalog = lcu.get(generation, "/lol-game-data/assets/v1/skins.json")?;
                let rows = catalog.as_object().ok_or("Invalid skin catalog")?;
                let mut groups = std::collections::BTreeMap::new();
                for (id, row) in rows {
                    let Ok(id) = id.parse::<i32>() else {
                        continue;
                    };
                    let Some((key, _)) = row["loadScreenPath"]
                        .as_str()
                        .and_then(|path| path.split_once("ASSETS/Characters/"))
                        .and_then(|(_, rest)| rest.split_once('/'))
                    else {
                        continue;
                    };
                    let name = row["name"].as_str().unwrap_or_default();
                    let group = groups.entry(key).or_insert_with(|| SkinGroup {
                        champion: String::new(),
                        skins: Vec::new(),
                    });
                    if row["isBase"] == true {
                        group.champion = if name.is_empty() { key } else { name }.into();
                        group.skins.insert(0, (id, "default".into()));
                    } else if let Some(tiers) = row["questSkinInfo"]["tiers"].as_array() {
                        group.skins.extend(tiers.iter().filter_map(|tier| {
                            let id = tier["id"]
                                .as_i64()
                                .and_then(|id| i32::try_from(id).ok())
                                .or_else(|| tier["id"].as_str()?.parse().ok())?;
                            Some((id, tier["name"].as_str()?.to_owned()))
                        }));
                    } else {
                        group.skins.push((id, name.into()));
                    }
                }
                let skins: Vec<_> = groups
                    .into_values()
                    .filter(|group| !group.champion.is_empty())
                    .collect();
                if skins.is_empty() {
                    return Err("Skin catalog is empty".into());
                }
                panel.skins = skins.into();
            }
            return Ok(());
        }
        Action::Background(value) => {
            lcu.request(
                generation,
                Method::POST,
                "/lol-summoner/v1/current-summoner/summoner-profile/",
                Some(&json!({"key":"backgroundSkinId","value":value})),
            )?;
            panel.notice = panel
                .skins
                .iter()
                .flat_map(|group| &group.skins)
                .find(|(id, _)| *id == value)
                .map_or_else(
                    || "Background request acknowledged".into(),
                    |(_, name)| format!("Background request acknowledged for {name}"),
                );
            return Ok(());
        }
        Action::ShowClient => (Method::POST, "/riotclient/ux-show", None),
        Action::HideClient => (Method::POST, "/riotclient/ux-minimize", None),
        Action::RestartUx => (Method::POST, "/riotclient/kill-and-restart-ux", None),
        Action::CloseClient => (Method::POST, "/process-control/v1/process/quit", None),
        Action::Reconnect => (Method::POST, "/lol-gameflow/v1/reconnect", None),
        Action::ReadMinimap => {
            panel.forget_minimap();
            panel.minimap = Some(read_minimap(lcu, generation)?);
            return Ok(());
        }
        Action::SetMinimap(value) => {
            if !value.is_finite() || !(0.0..=10.5).contains(&value) {
                return Err("Invalid minimap scale".into());
            }
            let value = (value * 100.).round() / 100.;
            panel.forget_minimap();
            lcu.request(
                generation,
                Method::PATCH,
                GAME,
                Some(&json!({"HUD":{"MinimapScale":value}})),
            )?;
            panel.notice = SCALE_ACK.into();
            panel.misc_notice.clone_from(&panel.notice);
            panel.misc_details.clone_from(&panel.notice);
            return Ok(());
        }
        Action::ExportSettings => {
            let game = lcu.get(generation, GAME)?;
            let input = lcu.get(generation, INPUT)?;
            let backup = json!({"gameSettings":game,"inputSettings":input});
            validate_backup(&backup)?;
            let path = settings_backup(&backup_base()?);
            let dir = path.parent().ok_or("Invalid backup path")?;
            fs::create_dir_all(dir).map_err(|_| "Could not create F1tExt data directory")?;
            let tmp = path.with_extension("tmp");
            fs::write(
                &tmp,
                serde_json::to_vec_pretty(&backup).map_err(|_| "Could not encode backup")?,
            )
            .map_err(|_| "Could not write settings backup")?;
            fs::rename(&tmp, &path).map_err(|_| "Could not replace settings backup")?;
            panel.notice = "Exported game and input settings".into();
            return Ok(());
        }
        Action::ImportSettings(..) => {
            return import_settings(lcu, generation, panel, &backup_base()?);
        }
    };
    let misc_notice = match endpoint {
        "/riotclient/ux-show" => Some("Show client requested"),
        "/riotclient/ux-minimize" => Some("Hide client requested"),
        "/riotclient/kill-and-restart-ux" => Some("Restart UX requested"),
        "/process-control/v1/process/quit" => Some("Close client requested"),
        "/lol-gameflow/v1/reconnect" => Some("Reconnect requested"),
        _ => None,
    };
    let response = lcu.request(generation, method, endpoint, body.as_ref());
    if let Some(notice) = misc_notice {
        panel.misc_notice = match &response {
            Ok(_) => notice.into(),
            Err(error) => error.clone(),
        };
        panel.misc_details = match &response {
            Ok(response) if !response.is_null() => {
                serde_json::to_string_pretty(response).unwrap_or_default()
            }
            Ok(_) => notice.into(),
            Err(error) => error.clone(),
        };
    }
    response?;
    panel.notice = misc_notice
        .or(profile_notice)
        .unwrap_or("Request acknowledged by the client")
        .into();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lcu::MockRequest;

    #[test]
    fn close_client_requests_normal_quit_directly_and_preserves_client_errors() {
        for response in [Ok(Value::Null), Err("Client returned HTTP 500".to_owned())] {
            let expected_error = response.as_ref().err().cloned();
            let mut client = Lcu::mocked([crate::lcu::MockRequest {
                method: Method::POST,
                endpoint: "/process-control/v1/process/quit",
                body: None,
                result: response,
            }]);
            let mut panel = Panel::default();
            assert_eq!(
                run(&mut client, 1, &mut panel, Action::CloseClient).err(),
                expected_error
            );
            assert_eq!(
                panel.misc_notice,
                expected_error
                    .as_deref()
                    .unwrap_or("Close client requested")
            );
            client.assert_mock_complete();
        }
    }

    #[test]
    fn import_requires_both_groups_before_writing() {
        assert!(validate_backup(&json!({"gameSettings":{},"inputSettings":{}})).is_ok());
        assert!(validate_backup(&json!({"gameSettings":{}})).is_err());
        assert!(validate_backup(&json!({"gameSettings":{},"inputSettings":[]})).is_err());
    }

    fn import_fixture(payload: Value, steps: Vec<MockRequest>) -> (Panel, Result<()>) {
        let folder = crate::test_dir::TestDir::new();
        fs::create_dir(folder.join("F1tExt")).unwrap();
        fs::write(settings_backup(folder.as_ref()), payload.to_string()).unwrap();
        let mut panel = Panel {
            minimap: Some(0.8),
            ..Default::default()
        };
        let mut client = Lcu::mocked(steps);
        let result = import_settings(&mut client, 1, &mut panel, folder.as_ref());
        client.assert_mock_complete();
        (panel, result)
    }

    fn patch(endpoint: &'static str, body: Value, result: Result<Value>) -> MockRequest {
        MockRequest {
            method: Method::PATCH,
            endpoint,
            body: Some(body),
            result,
        }
    }

    #[test]
    fn import_stops_before_dispatch_on_invalid_input_and_after_one_ambiguous_game_write() {
        let game = json!({"HUD":{"MinimapScale":0.5}});
        let (panel, result) =
            import_fixture(json!({"gameSettings":game,"inputSettings":[]}), vec![]);
        assert!(result.is_err());
        assert_eq!(panel.minimap, Some(0.8));

        let lost = "Outcome unknown. Client request timed out.";
        let (panel, result) = import_fixture(
            json!({"gameSettings":game,"inputSettings":{}}),
            vec![patch(GAME, game, Err(lost.into()))],
        );
        assert_eq!(
            result.unwrap_err(),
            format!("Input settings were not sent. Game settings request — {lost}")
        );
        assert_eq!(panel.minimap, None);
        assert!(panel.notice.is_empty());
    }

    #[test]
    fn import_reports_each_acknowledgement_and_preserves_input_uncertainty_without_retry() {
        for failure in [
            Some("outcome unknown (HTTP 500)"),
            Some("access rejected (HTTP 403)"),
            None,
        ] {
            let game = json!({"HUD":{"MinimapScale":0.5}});
            let input = json!({"bindings":{}});
            let (panel, result) = import_fixture(
                json!({"gameSettings":game,"inputSettings":input}),
                vec![
                    patch(GAME, game, Ok(Value::Null)),
                    patch(
                        INPUT,
                        input,
                        failure.map_or(Ok(Value::Null), |e| Err(e.into())),
                    ),
                ],
            );
            assert_eq!(panel.minimap, None);
            if let Some(reason) = failure {
                assert_eq!(
                    result.unwrap_err(),
                    format!(
                        "Game settings request acknowledged. Input settings request — {reason}"
                    )
                );
                assert!(panel.notice.is_empty());
            } else {
                result.unwrap();
                assert_eq!(
                    panel.notice,
                    "Game and input settings requests acknowledged. Check both in League."
                );
            }
        }
    }

    #[test]
    fn minimap_write_needs_a_fresh_read_before_showing_a_scale() {
        for result in [Ok(Value::Null), Err("Outcome unknown".into())] {
            let expected = result.clone().map(|_| ());
            let mut client = Lcu::mocked([
                patch(GAME, json!({"HUD":{"MinimapScale":0.5}}), result),
                MockRequest {
                    method: Method::GET,
                    endpoint: GAME,
                    body: None,
                    result: Ok(json!({"HUD":{"MinimapScale":0.75}})),
                },
            ]);
            let mut panel = Panel {
                minimap: Some(0.25),
                ..Default::default()
            };
            assert_eq!(
                run(&mut client, 1, &mut panel, Action::SetMinimap(0.5)),
                expected
            );
            assert_eq!(panel.minimap, None);
            assert_eq!(panel.misc_notice == SCALE_ACK, expected.is_ok());
            run(&mut client, 1, &mut panel, Action::ReadMinimap).unwrap();
            assert_eq!(panel.minimap, Some(0.75));
            assert!(panel.misc_notice.is_empty() && panel.misc_details.is_empty());
            client.assert_mock_complete();
        }
    }

    #[test]
    fn shared_settings_backup_takes_precedence_and_legacy_rust_backup_remains_readable() {
        let folder = crate::test_dir::TestDir::new();
        let base = folder.join("settings");
        let cpp_dir = base.join("F1tExt");
        let rust_dir = base.join("F1tRust");
        fs::create_dir_all(&cpp_dir).unwrap();
        fs::create_dir_all(&rust_dir).unwrap();
        let cpp = settings_backup(&base);
        let rust = rust_dir.join("game_settings_backup.json");
        let cpp_payload = json!({"gameSettings":{"HUD":{"MinimapScale":0.5}},"inputSettings":{}});
        let rust_payload = json!({"gameSettings":{"HUD":{"MinimapScale":0.75}},"inputSettings":{}});
        fs::write(&rust, rust_payload.to_string()).unwrap();
        let fallback = read_settings_backup(&base);
        fs::write(&cpp, cpp_payload.to_string()).unwrap();
        let preferred = read_settings_backup(&base);
        fs::write(&cpp, b"invalid").unwrap();
        let invalid = read_settings_backup(&base);
        fs::remove_file(cpp).unwrap();
        fs::remove_file(rust).unwrap();
        fs::remove_dir(cpp_dir).unwrap();
        fs::remove_dir(rust_dir).unwrap();
        fs::remove_dir(base).unwrap();

        assert_eq!(fallback.unwrap(), rust_payload);
        assert_eq!(preferred.unwrap(), cpp_payload);
        assert_eq!(invalid.unwrap_err(), "Invalid backup JSON");
    }
}
