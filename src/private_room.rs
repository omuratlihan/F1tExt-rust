use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

const LOBBY: &str = "/lol-lobby/v2/lobby";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
const BOTS: &str = "/lol-lobby/v2/lobby/custom/available-bots";
pub const BOT_DIFFICULTIES: [&str; 7] = [
    "NONE", "EASY", "MEDIUM", "HARD", "UBER", "TUTORIAL", "INTRO",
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

#[derive(Clone)]
pub struct Bot {
    pub id: u64,
    pub name: String,
    pub levels: Vec<String>,
}

impl Bot {
    pub fn supports(&self, difficulty: &str) -> bool {
        BOT_DIFFICULTIES.contains(&difficulty)
            || self.levels.iter().any(|level| level == difficulty)
    }
}

fn bot_name(id: u64, entry: &Value, names: &HashMap<u64, String>) -> String {
    let raw = entry["name"].as_str().unwrap_or_default();
    if raw.is_empty() || raw.parse::<u64>().is_ok() {
        names.get(&id).cloned().unwrap_or_else(|| id.to_string())
    } else {
        raw.to_owned()
    }
}

pub fn bots(lcu: &mut Lcu, generation: u64, names: &HashMap<u64, String>) -> Result<Vec<Bot>> {
    let payload = lcu.get(generation, BOTS)?;
    let mut bots: Vec<_> = payload
        .as_array()
        .ok_or("Invalid bot list")?
        .iter()
        .filter_map(|row| {
            if row["active"] == false {
                return None;
            }
            let id = row["id"].as_u64().filter(|id| *id > 0)?;
            let name = bot_name(id, row, names);
            let levels: Vec<_> = row["botDifficulties"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level.as_str().map(str::to_owned))
                .collect();
            Some(Bot { id, name, levels })
        })
        .collect();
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
    pub fn bot(&self, lcu: &mut Lcu, id: u64, difficulty: &str, red: bool) -> Result<()> {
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
        let before = count(&self.checked(lcu)?);
        let body = json!({"botDifficulty":difficulty, "championId":id, "teamId":team, "position":"MIDDLE", "botUuid":""});
        lcu.request(
            self.generation,
            Method::POST,
            "/lol-lobby/v1/lobby/custom/bots",
            Some(&body),
        )
        .map_err(|e| format!("Add bot: {e}"))?;
        // The POST completes before the lobby member snapshot necessarily updates.
        for _ in 0..12 {
            let lobby = self.checked(lcu)?;
            if count(&lobby) > before {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Err(format!(
            "Bot request succeeded ({difficulty}) but the selected bot was not found in team {team}"
        ))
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

pub fn smoke() -> Result<()> {
    let mut lcu = Lcu::new(crate::lcu::lockfile());
    if !lcu.refresh()? {
        return Err("League client not connected".into());
    }
    let generation = lcu.generation;
    let room = Room::create(&mut lcu, generation, RoomMode::Blind, true)?;
    let bot = room.checked(&mut lcu).and_then(|_| {
        println!("Verified password-protected custom lobby");
        let available = bots(&mut lcu, room.generation, &HashMap::new())?;
        let (id, level) = available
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
                .find(|choice| bot.levels.iter().any(|level| level == choice))
                .map(|level| (bot.id, level))
            })
            .ok_or("No active bot with a supported difficulty")?;
        room.bot(&mut lcu, id, level, true)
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
