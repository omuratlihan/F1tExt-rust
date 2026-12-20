use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const LOBBY: &str = "/lol-lobby/v2/lobby";
pub(crate) const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
pub(crate) const BOTS: &str = "/lol-lobby/v2/lobby/custom/available-bots";
pub(crate) const ADD_BOT: &str = "/lol-lobby/v1/lobby/custom/bots";
// Wire tokens already used by the UI or the private-room smoke command.
const BOT_DIFFICULTIES: [&str; 10] = [
    "NONE",
    "EASY",
    "MEDIUM",
    "HARD",
    "UBER",
    "TUTORIAL",
    "INTRO",
    "RSBEGINNER",
    "RSINTRO",
    "RSINTERMEDIATE",
];

#[derive(Clone, Copy)]
pub enum RoomMode {
    Blind,
    Aram,
    Practice,
}

pub struct Room {
    generation: u64,
    name: String,
}

#[derive(Debug, PartialEq)]
enum Levels {
    Missing,
    Invalid,
    Advertised(Vec<&'static str>),
}

impl Levels {
    fn parse(field: Option<&Value>) -> Self {
        let Some(field) = field else {
            return Self::Missing;
        };
        let Some(values) = field.as_array() else {
            return Self::Invalid;
        };
        let mut levels = Vec::new();
        for value in values {
            // A structural error invalidates the array. Future string enum
            // members do not invalidate other independently advertised tokens.
            let Some(token) = value.as_str() else {
                return Self::Invalid;
            };
            if let Some(level) = BOT_DIFFICULTIES.into_iter().find(|&level| level == token)
                && !levels.contains(&level)
            {
                levels.push(level);
            }
        }
        if !values.is_empty() && levels.is_empty() {
            Self::Invalid
        } else {
            Self::Advertised(levels)
        }
    }
}

#[derive(PartialEq)]
pub struct Bot {
    pub id: u64,
    pub name: String,
    levels: Levels,
}

impl Bot {
    pub fn choices(&self) -> &[&'static str] {
        match &self.levels {
            Levels::Advertised(levels) => levels,
            _ => &[],
        }
    }

    pub fn prompt(&self) -> &'static str {
        match &self.levels {
            Levels::Missing => "Difficulty info missing",
            Levels::Invalid => "Invalid difficulty info",
            Levels::Advertised(levels) if levels.is_empty() => "No levels advertised",
            Levels::Advertised(_) => "Choose difficulty",
        }
    }

    pub fn supports(&self, difficulty: &str) -> bool {
        self.choices().contains(&difficulty)
    }
}

fn bot_name(id: u64, entry: &Value, names: &HashMap<u64, String>) -> String {
    [entry["name"].as_str(), names.get(&id).map(String::as_str)]
        .into_iter()
        .flatten()
        .find(|name| {
            !name.trim().is_empty()
                && !name.contains("##")
                && !name.chars().any(char::is_control)
                && name.parse::<u64>().is_err()
        })
        .map_or_else(|| id.to_string(), str::to_owned)
}

fn parse_bots(payload: &Value, names: &HashMap<u64, String>) -> Result<Vec<Bot>> {
    let mut seen = HashSet::new();
    let mut ambiguous = HashSet::new();
    let mut bots: Vec<_> = payload
        .as_array()
        .ok_or("Invalid bot list")?
        .iter()
        .filter_map(|row| {
            let id = row["id"]
                .as_u64()
                .filter(|id| (1..=i32::MAX as u64).contains(id))?;
            if !seen.insert(id) {
                ambiguous.insert(id);
                return None;
            }
            if row.get("active").is_some_and(|v| v != true) {
                return None;
            }
            let name = bot_name(id, row, names);
            let levels = Levels::parse(row.get("botDifficulties"));
            Some(Bot { id, name, levels })
        })
        .collect();
    bots.retain(|bot| !ambiguous.contains(&bot.id));
    bots.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(bots)
}

fn owns_room(v: &Value, name: &str) -> bool {
    let config = &v["gameConfig"];
    config["isCustom"].as_bool() == Some(true) && config["customLobbyName"].as_str() == Some(name)
}

impl Room {
    pub fn current(lcu: &mut Lcu, generation: u64) -> Result<Self> {
        let lobby = lcu.get(generation, LOBBY)?;
        let name = lobby["gameConfig"]["customLobbyName"]
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or("Open a custom lobby first")?;
        if !owns_room(&lobby, name) {
            return Err("Open a custom lobby first".into());
        }
        Ok(Self {
            generation,
            name: name.into(),
        })
    }

    pub fn create(lcu: &mut Lcu, generation: u64, mode: RoomMode, test: bool) -> Result<Self> {
        let phase = lcu.get(generation, PHASE)?;
        if test && phase != "None" {
            return Err("Private test requires an idle client without an existing lobby".into());
        }
        if !test && !matches!(phase.as_str(), Some("None" | "Lobby")) {
            return Err("Leave the active game or queue before creating a room".into());
        }
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "Invalid clock")?
            .as_nanos();
        let name = if test {
            format!("F1t Rust {:x}", id as u64)
        } else {
            "F1tExt".into()
        };
        let (queue, map, mode, size) = match mode {
            RoomMode::Blind => (3100, 11, "CLASSIC", 5),
            RoomMode::Aram => (3220, 12, "ARAM", 5),
            RoomMode::Practice => (3140, 11, "PRACTICETOOL", 1),
        };
        let password = if test {
            format!("{:x}", (id as u64).rotate_left(21))
        } else {
            String::new()
        };
        let spectators = if test { "NotAllowed" } else { "AllAllowed" };
        let body = json!({"queueId":queue,"customGameLobby":{
            "lobbyName":name,"lobbyPassword":password,
            "configuration":{"mapId":map,"gameMode":mode,"mutators":{"id":queue},
                "spectatorPolicy":spectators,"teamSize":size,"maxPlayerCount":size * 2},
            "teamOne":[],"teamTwo":[],"spectators":[]
        }});
        lcu.request(generation, Method::POST, LOBBY, Some(&body))?;
        Ok(Self { generation, name })
    }
    fn checked(&self, lcu: &mut Lcu) -> Result<Value> {
        let lobby = lcu.get(self.generation, LOBBY)?;
        if owns_room(&lobby, &self.name) {
            Ok(lobby)
        } else {
            Err("Lobby no longer matches the private test room; no further changes sent".into())
        }
    }
    pub fn close(&self, lcu: &mut Lcu) -> Result<()> {
        self.checked(lcu)?;
        lcu.request(self.generation, Method::DELETE, LOBBY, None)?;
        match lcu.get(self.generation, LOBBY) {
            Err(e) if e == "Client returned HTTP 404" => Ok(()),
            _ => Err("Close request succeeded but the empty lobby was not confirmed".into()),
        }
    }
}

// Compare only observed lobby attributes. A party can change modes and
// different custom rooms can have the same name. Never store the room key.
#[derive(PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lobby {
    party_id: Option<String>,
    chat_room_id: Option<String>,
    game_config: GameConfig,
}

#[derive(PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameConfig {
    is_custom: bool,
    custom_lobby_name: String,
    queue_id: Option<i32>,
    map_id: Option<i32>,
    game_mode: Option<String>,
}

impl Lobby {
    fn read(value: &Value) -> Result<Self> {
        use serde::Deserialize;
        // Derived struct visitors can also accept positional arrays.
        if !value.get("gameConfig").is_some_and(Value::is_object) {
            return Err("Invalid lobby information. Reload bots.".into());
        }
        Self::deserialize(value)
            .ok()
            .filter(|lobby| {
                lobby.game_config.is_custom
                    && !lobby.game_config.custom_lobby_name.trim().is_empty()
            })
            .ok_or_else(|| "Open a custom lobby and reload bots".into())
    }
}

#[derive(PartialEq)]
struct Catalog {
    generation: u64,
    lobby: Lobby,
    entries: Vec<Bot>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Bots(Option<Arc<Catalog>>);

pub struct AddBot {
    origin: Arc<Catalog>,
    id: u64,
    level: &'static str,
    red: bool,
}

type Request<'a> = dyn FnMut(Method, &'static str, Option<&Value>) -> Result<Value> + 'a;
const CHANGED: &str = "Lobby or bot list changed. Reload bots and check your selection.";
const UNSUPPORTED: &str = "Bot or difficulty unavailable. Choose an advertised level.";

impl Bots {
    pub fn loaded(&self) -> bool {
        self.0.is_some()
    }

    pub fn entries(&self) -> &[Bot] {
        self.0.as_ref().map_or(&[], |list| &list.entries)
    }

    pub fn find(&self, id: u64) -> Option<&Bot> {
        self.entries().iter().find(|bot| bot.id == id)
    }

    pub fn choice(&self, id: u64, level: &'static str, red: bool) -> Option<AddBot> {
        let origin = self.0.as_ref()?;
        self.find(id)?.supports(level).then(|| AddBot {
            origin: origin.clone(),
            id,
            level,
            red,
        })
    }

    pub fn observe(&mut self, lobby: &Value) {
        self.0
            .take_if(|list| Lobby::read(lobby).as_ref() != Ok(&list.lobby));
    }

    // Bracket the per-lobby catalog read. Never install a response if the
    // surrounding snapshots disagree, even within one client generation.
    fn read(
        generation: u64,
        names: &HashMap<u64, String>,
        send: &mut Request<'_>,
    ) -> Result<(Arc<Catalog>, Value)> {
        let lobby = match send(Method::GET, LOBBY, None) {
            Err(error) if error == "Client returned HTTP 404" => {
                return Err("Open a custom lobby and reload bots".into());
            }
            response => Lobby::read(&response?)?,
        };
        let entries = parse_bots(&send(Method::GET, BOTS, None)?, names)?;
        if send(Method::GET, PHASE, None)? != "Lobby" {
            return Err("Return to the custom lobby and reload bots".into());
        }
        let latest = send(Method::GET, LOBBY, None)?;
        if Lobby::read(&latest)? != lobby {
            return Err(CHANGED.into());
        }
        Ok((
            Arc::new(Catalog {
                generation,
                lobby,
                entries,
            }),
            latest,
        ))
    }

    pub fn load(
        &mut self,
        generation: u64,
        names: &HashMap<u64, String>,
        created: Option<&Room>,
        send: &mut Request<'_>,
    ) -> Result<()> {
        self.0 = None;
        let (list, _) = Self::read(generation, names, send)?;
        if created.is_some_and(|room| {
            room.generation != generation || room.name != list.lobby.game_config.custom_lobby_name
        }) {
            return Err(CHANGED.into());
        }
        self.0 = Some(list);
        Ok(())
    }

    pub fn submit(
        &mut self,
        generation: u64,
        names: &HashMap<u64, String>,
        choice: AddBot,
        send: &mut Request<'_>,
    ) -> Result<()> {
        let AddBot {
            origin,
            id,
            level,
            red,
        } = choice;
        if origin.generation != generation
            || !self
                .0
                .as_ref()
                .is_some_and(|list| Arc::ptr_eq(list, &origin))
        {
            return Err(CHANGED.into());
        }
        if !self.find(id).is_some_and(|bot| bot.supports(level)) {
            return Err(UNSUPPORTED.into());
        }
        self.0 = None;
        let (fresh, latest) = Self::read(generation, names, send)
            .map_err(|error| format!("Bot not sent. {error}"))?;
        if fresh.lobby != origin.lobby {
            return Err(CHANGED.into());
        }
        self.0 = Some(fresh);
        if !self.find(id).is_some_and(|bot| bot.supports(level)) {
            return Err(UNSUPPORTED.into());
        }
        let team = if red { "200" } else { "100" };
        let team_field = format!("customTeam{team}");
        let count = |lobby: &Value| {
            lobby["gameConfig"][&team_field]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|member| {
                    member["isBot"] == true && member["botChampionId"].as_u64() == Some(id)
                })
                .count()
        };
        let before = count(&latest);
        let body = json!({"botDifficulty":level, "championId":id, "teamId":team, "position":"MIDDLE", "botUuid":""});
        send(Method::POST, ADD_BOT, Some(&body)).map_err(|e| {
            format!("Bot request unconfirmed. Check the lobby before retrying. {e}")
        })?;
        // The POST completes before the lobby member snapshot necessarily updates.
        for _ in 0..12 {
            let lobby = send(Method::GET, LOBBY, None).map_err(|error| {
                self.0 = None;
                format!("Bot request accepted. Could not verify the team. Check the lobby before retrying. {error}")
            })?;
            self.observe(&lobby);
            if !self.loaded() {
                return Err("Lobby changed after bot request. Check the client.".into());
            }
            if count(&lobby) > before {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Err(format!(
            "Bot request succeeded ({level}) but the selected bot was not found in team {team}"
        ))
    }
}

pub fn smoke() -> Result<()> {
    let mut lcu = Lcu::new(crate::lcu::lockfile());
    if !lcu.refresh()? {
        return Err("League client not connected".into());
    }
    let generation = lcu.generation;
    let room = Room::create(&mut lcu, generation, RoomMode::Blind, true)?;
    let bot = room.checked(&mut lcu).and_then(|_| {
        println!("Verified password-protected custom lobby");
        let mut available = Bots::default();
        let names = HashMap::new();
        let mut send =
            |method, path, body: Option<&Value>| lcu.request(generation, method, path, body);
        available.load(generation, &names, Some(&room), &mut send)?;
        let choice = available
            .entries()
            .iter()
            .find_map(|bot| {
                [
                    "EASY",
                    "MEDIUM",
                    "HARD",
                    "RSBEGINNER",
                    "INTRO",
                    "RSINTRO",
                    "RSINTERMEDIATE",
                ]
                .into_iter()
                .find_map(|level| available.choice(bot.id, level, true))
            })
            .ok_or("No active bot with a supported difficulty")?;
        available.submit(generation, &names, choice, &mut send)
    });
    let close = room.close(&mut lcu);
    if bot.is_ok() {
        println!("Verified bot member");
    }
    if close.is_ok() {
        println!("Verified Close room (HTTP 404)");
    }
    close?;
    bot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lcu::MockRequest;
    use crate::stats::{Job, Service};

    fn get(endpoint: &'static str, value: Value) -> MockRequest {
        MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result: Ok(value),
        }
    }

    fn lobby(party: &str, queue: i32) -> Value {
        json!({"partyId":party, "gameConfig":{"isCustom":true,"customLobbyName":"Test","queueId":queue,"customTeam200":[]}})
    }

    fn reads(payload: Value) -> Vec<MockRequest> {
        vec![
            get(LOBBY, lobby("one", 3100)),
            get(BOTS, payload),
            get(PHASE, json!("Lobby")),
            get(LOBBY, lobby("one", 3100)),
        ]
    }

    fn loaded(payload: Value) -> Service {
        let mut service = Service::default();
        service.reset(1, true);
        let names = get(
            "/lol-game-data/assets/v1/champion-summary.json",
            json!([{"id":22,"name":"Ashe"}]),
        );
        let mut lcu = Lcu::mocked(std::iter::once(names).chain(reads(payload)));
        service.run(&mut lcu, Job::LoadBots).unwrap();
        lcu.assert_mock_complete();
        service
    }

    fn easy() -> Value {
        json!([{"id":22,"botDifficulties":["EASY"]}])
    }

    #[test]
    fn known_difficulty_must_also_be_advertised() {
        let mut service =
            loaded(json!([{"id":22,"botDifficulties":["EASY","FUTURE","MEDIUM","EASY"]}]));
        let bots = &service.model.game.bots;
        let bot = bots.find(22).unwrap();
        assert!(bot.supports("EASY"));
        assert!(!bot.supports("HARD"));
        assert_eq!(bot.choices(), ["EASY", "MEDIUM"]);
        assert!(bots.choice(22, "MEDIUM", false).is_some());
        for level in ["HARD", "FUTURE", "easy", " EASY", "EASY ", "1", ""] {
            assert!(bots.choice(22, level, false).is_none());
        }
        let mut wrong_id = bots.choice(22, "EASY", false).unwrap();
        wrong_id.id = 99;
        let mut wrong_level = bots.choice(22, "EASY", false).unwrap();
        wrong_level.level = "HARD";
        let mut lcu = Lcu::mocked([]);
        for forged in [wrong_id, wrong_level] {
            assert_eq!(
                service.run(&mut lcu, Job::AddBot(forged)).unwrap_err(),
                UNSUPPORTED
            );
        }
    }

    #[test]
    fn unavailable_levels_are_distinct_and_never_authorize_a_post() {
        let mut service = loaded(json!([
            {"id":1}, {"id":2,"botDifficulties":[]}, {"id":3,"botDifficulties":null},
            {"id":4,"botDifficulties":"EASY"}, {"id":5,"botDifficulties":["EASY",2]},
            {"id":6,"botDifficulties":["NEW","hard"," EASY",""]},
            {"id":7,"botDifficulties":[null]}, {"id":8,"botDifficulties":{"EASY":true}},
            {"id":22,"botDifficulties":["EASY"]}
        ]));
        let mut lcu = Lcu::mocked([]);
        for id in 1..=8 {
            let bots = &service.model.game.bots;
            let bot = bots.find(id).unwrap();
            assert_eq!(
                bot.levels,
                match id {
                    1 => Levels::Missing,
                    2 => Levels::Advertised(vec![]),
                    _ => Levels::Invalid,
                }
            );
            assert!(bot.choices().is_empty());
            assert!(bots.choice(id, "EASY", false).is_none());
            let mut forged = bots.choice(22, "EASY", false).unwrap();
            forged.id = id;
            assert_eq!(
                service.run(&mut lcu, Job::AddBot(forged)).unwrap_err(),
                UNSUPPORTED
            );
        }
    }

    #[test]
    fn ambiguous_inactive_and_unrepresentable_bot_ids_are_excluded() {
        let service = loaded(json!([
            {"id":22,"botDifficulties":["EASY"]},{"id":22,"botDifficulties":["HARD"]},
            {"id":23,"active":false},{"id":24,"active":"yes"},{"id":"25"},{"id":0},
            {"id":-1},{"id":2147483648_u64}
        ]));
        let bots = &service.model.game.bots;
        assert!(bots.loaded() && bots.entries().is_empty());
        assert!(bots.choice(22, "EASY", true).is_none());
        assert!(parse_bots(&json!({}), &HashMap::new()).is_err());
        let names = HashMap::from([(22, "##hidden".into())]);
        assert_eq!(bot_name(22, &json!({"name":"Bad\u{0}name"}), &names), "22");
    }

    #[test]
    fn exact_supported_request_is_sent_once_and_never_replayed_after_response_loss() {
        for lost in [false, true] {
            let payload = json!([{"id":22,"active":true,"botDifficulties":["RSINTRO","MEDIUM"]}]);
            let mut service = loaded(payload.clone());
            let job = Job::AddBot(service.model.game.bots.choice(22, "RSINTRO", true).unwrap());
            let mut script = reads(payload);
            let body = json!({"botDifficulty":"RSINTRO","championId":22,"teamId":"200",
                "position":"MIDDLE","botUuid":""});
            script.push(MockRequest {
                method: Method::POST,
                endpoint: "/lol-lobby/v1/lobby/custom/bots",
                body: Some(body),
                result: if lost {
                    Err("Client request timed out".into())
                } else {
                    Ok(Value::Null)
                },
            });
            if !lost {
                let mut after = lobby("one", 3100);
                after["gameConfig"]["customTeam200"] = json!([{"isBot":true,"botChampionId":22}]);
                script.push(get(LOBBY, after));
            }
            service.model.game.notice = "Bot added".into();
            let mut lcu = Lcu::mocked(script);
            let result = service.run(&mut lcu, job);
            if lost {
                assert_eq!(
                    result.unwrap_err(),
                    "Bot request unconfirmed. Check the lobby before retrying. Client request timed out"
                );
                assert!(service.model.game.notice.is_empty());
            } else {
                result.unwrap();
                assert_eq!(service.model.game.notice, "Bot added");
            }
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn failed_read_before_and_after_submission_has_different_evidence() {
        for sent in [false, true] {
            let mut service = loaded(easy());
            let job = Job::AddBot(service.model.game.bots.choice(22, "EASY", false).unwrap());
            let mut script = reads(easy());
            if sent {
                let body = json!({"botDifficulty":"EASY","championId":22,"teamId":"100",
                    "position":"MIDDLE","botUuid":""});
                script.push(MockRequest {
                    method: Method::POST,
                    endpoint: "/lol-lobby/v1/lobby/custom/bots",
                    body: Some(body),
                    result: Ok(Value::Null),
                });
            } else {
                script.truncate(1);
            }
            let mut failed = get(if sent { LOBBY } else { BOTS }, Value::Null);
            failed.result = Err("Client request timed out".into());
            script.push(failed);
            let mut lcu = Lcu::mocked(script);
            let error = service.run(&mut lcu, job).unwrap_err();
            assert!(error.contains("timed out"));
            assert_eq!(error.contains("request accepted"), sent);
            assert!(!service.model.game.bots.loaded());
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn fresh_capabilities_and_lobby_are_required_before_any_write() {
        for payload in [
            json!([]),
            json!([{"id":22,"botDifficulties":["HARD"]}]),
            json!([{"id":22,"botDifficulties":["EASY"],"active":false}]),
            json!([{"id":22}]),
            json!([{"id":22,"botDifficulties":[]}]),
            json!([{"id":22,"botDifficulties":null}]),
        ] {
            let mut service = loaded(easy());
            let job = Job::AddBot(service.model.game.bots.choice(22, "EASY", false).unwrap());
            let mut lcu = Lcu::mocked(reads(payload));
            assert_eq!(service.run(&mut lcu, job).unwrap_err(), UNSUPPORTED);
            assert!(service.model.game.bots.choice(22, "EASY", false).is_none());
            lcu.assert_mock_complete();
        }
        for (before, after) in [
            (lobby("one", 3100), lobby("two", 3100)),
            (lobby("two", 3100), lobby("two", 3100)),
            (lobby("one", 3220), lobby("one", 3220)),
        ] {
            let mut service = loaded(easy());
            let job = Job::AddBot(service.model.game.bots.choice(22, "EASY", false).unwrap());
            let mut script = reads(easy());
            script[0] = get(LOBBY, before);
            script[3] = get(LOBBY, after);
            let mut lcu = Lcu::mocked(script);
            assert!(service.run(&mut lcu, job).unwrap_err().contains(CHANGED));
            assert!(!service.model.game.bots.loaded());
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn non_lobby_phase_and_non_object_snapshots_stop_at_preflight() {
        for malformed in [
            json!({"partyId":"one","gameConfig":[true,"Test",3100,null,null]}),
            json!(["one", null, [true, "Test", 3100, null, null]]),
            json!({"partyId":"one","gameConfig":{"isCustom":true,"customLobbyName":"  "}}),
        ] {
            assert!(Lobby::read(&malformed).is_err());
            let mut service = loaded(easy());
            let job = Job::AddBot(service.model.game.bots.choice(22, "EASY", false).unwrap());
            let mut script = reads(easy());
            script[3] = get(LOBBY, malformed);
            let mut lcu = Lcu::mocked(script);
            assert!(service.run(&mut lcu, job).is_err());
            assert!(!service.model.game.bots.loaded());
            lcu.assert_mock_complete();
        }
        let mut service = loaded(easy());
        let job = Job::AddBot(service.model.game.bots.choice(22, "EASY", false).unwrap());
        let mut script = reads(easy());
        script.truncate(2);
        script.push(get(PHASE, json!("ChampSelect")));
        let mut lcu = Lcu::mocked(script);
        assert!(
            service
                .run(&mut lcu, job)
                .unwrap_err()
                .contains("Return to the custom lobby")
        );
        assert!(!service.model.game.bots.loaded());
        lcu.assert_mock_complete();
    }

    #[test]
    fn catalog_cannot_cross_a_lobby_transition_or_survive_a_failed_reload() {
        let mut service = loaded(easy());
        let mut changed = reads(easy());
        changed[3] = get(LOBBY, lobby("two", 3100));
        let mut lcu = Lcu::mocked(changed);
        assert!(
            service
                .run(&mut lcu, Job::LoadBots)
                .unwrap_err()
                .contains(CHANGED)
        );
        lcu.assert_mock_complete();
        assert!(!service.model.game.bots.loaded());

        let mut service = loaded(easy());
        let mut failed = get(BOTS, Value::Null);
        failed.result = Err("Client request timed out".into());
        let mut lcu = Lcu::mocked([get(LOBBY, lobby("one", 3100)), failed]);
        assert!(
            service
                .run(&mut lcu, Job::LoadBots)
                .unwrap_err()
                .contains("timed out")
        );
        lcu.assert_mock_complete();
        assert!(!service.model.game.bots.loaded());
    }

    #[test]
    fn queued_choices_expire_on_refresh_observed_lobby_change_and_reconnect() {
        let mut service = loaded(easy());
        let select =
            |s: &Service| Job::AddBot(s.model.game.bots.choice(22, "EASY", false).unwrap());
        let old = select(&service);
        let mut lcu = Lcu::mocked(reads(easy()));
        service.run(&mut lcu, Job::LoadBots).unwrap();
        lcu.assert_mock_complete();
        assert_eq!(service.run(&mut lcu, old).unwrap_err(), CHANGED);
        let old = select(&service);
        service.model.game.bots.observe(&lobby("two", 3100));
        assert_eq!(service.run(&mut lcu, old).unwrap_err(), CHANGED);
        let mut service = loaded(easy());
        let old = select(&service);
        service.reset(2, true);
        assert_eq!(service.run(&mut lcu, old).unwrap_err(), CHANGED);
    }

    #[test]
    fn requires_exact_private_lobby_identity() {
        assert!(owns_room(
            &json!({"gameConfig":{"isCustom":true,"customLobbyName":"ours"}}),
            "ours"
        ));
        assert!(!owns_room(
            &json!({"gameConfig":{"isCustom":true,"customLobbyName":"theirs"}}),
            "ours"
        ));
        assert!(!owns_room(
            &json!({"gameConfig":{"isCustom":false,"customLobbyName":"ours"}}),
            "ours"
        ));
    }

    #[test]
    fn resolves_numeric_bot_names_without_overriding_localized_names() {
        let names = HashMap::from([(103, "Ahri".into())]);
        assert_eq!(bot_name(103, &json!({"name":"103"}), &names), "Ahri");
        assert_eq!(
            bot_name(103, &json!({"name":"Ahri (Bot)"}), &names),
            "Ahri (Bot)"
        );
    }
}
