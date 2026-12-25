use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashMap;

const LOBBY: &str = "/lol-lobby/v2/lobby";
const QUEUES: &str = "/lol-game-queues/v1/queues";
const SEARCH: &str = "/lol-lobby/v2/lobby/matchmaking/search";
const ROLES: &str = "/lol-lobby/v1/lobby/members/localMember/position-preferences";
const RECEIVED: &str = "/lol-lobby/v2/received-invitations";
const SENT: &str = "/lol-lobby/v2/lobby/invitations";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";

pub const POSITIONS: [&str; 7] = [
    "UNSELECTED",
    "TOP",
    "JUNGLE",
    "MIDDLE",
    "BOTTOM",
    "UTILITY",
    "FILL",
];

#[derive(Clone, Default, PartialEq)]
pub struct Panel {
    pub bots: crate::private_room::Bots,
    pub queues: Vec<(u64, String)>,
    pub friends: Vec<Friend>,
    pub received: Vec<Invite>,
    pub sent: Vec<(String, String)>,
    pub honor_targets: Vec<(String, String)>,
    invited: HashMap<String, String>,
    pub notice: String,
}

#[derive(Clone, PartialEq)]
pub struct Friend {
    pub puuid: String,
    pub id: u64,
    pub name: String,
    pub presence: String,
    pub note: String,
    pub in_lobby: bool,
}

#[derive(Clone, PartialEq)]
pub struct Invite {
    pub id: String,
    pub name: String,
    pub queue: u64,
}

pub enum Action {
    Queues,
    Create(u64, [usize; 2]),
    Roles([usize; 2]),
    Search(bool),
    Ready(bool),
    Dismiss,
    Close,
    RefreshInvites,
    Invite(Vec<String>),
    Answer(String, bool),
}

fn rows(value: &Value) -> Result<&Vec<Value>> {
    value.as_array().ok_or_else(|| "Invalid lobby list".into())
}

pub fn queues(lcu: &mut Lcu, generation: u64) -> Result<Vec<(u64, String)>> {
    let value = lcu.get(generation, QUEUES)?;
    let mut result: Vec<_> = rows(&value)?
        .iter()
        .filter(|queue| queue["queueAvailability"] == "Available")
        .filter_map(|queue| {
            let id = queue["id"].as_u64().filter(|id| *id > 0)?;
            Some((id, queue["name"].as_str().unwrap_or("Queue").to_owned()))
        })
        .collect();
    result.sort_by_key(|queue| queue.0);
    Ok(result)
}

fn mayhem(queues: &[(u64, String)]) -> u64 {
    queues
        .iter()
        .find_map(|(id, name)| {
            let name = name.to_lowercase();
            (!name.contains("arbede")
                && (name.contains("mayhem")
                    || name.contains("amata")
                    || (name.contains("aram") && name.contains("kaos"))))
            .then_some(*id)
        })
        .unwrap_or(2300)
}

fn role_body([first, second]: [usize; 2]) -> Value {
    json!({"firstPreference":POSITIONS[first], "secondPreference":POSITIONS[second]})
}

fn name(entry: &Value) -> &str {
    entry["gameName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| entry["name"].as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| entry["displayName"].as_str())
        .unwrap_or("")
}

fn riot_id(entry: &Value) -> String {
    match entry["tagLine"].as_str().filter(|s| !s.is_empty()) {
        Some(tag) if entry["gameName"].as_str().is_some_and(|s| !s.is_empty()) => {
            format!("{}#{tag}", name(entry))
        }
        _ => name(entry).into(),
    }
}

fn optional_lobby(lcu: &mut Lcu, generation: u64, panel: &mut Panel) -> Result<Value> {
    let result = match lcu.get(generation, LOBBY) {
        Err(error) if error == "Client returned HTTP 404" => Ok(Value::Null),
        other => other,
    };
    panel.bots.observe(result.as_ref().unwrap_or(&Value::Null));
    result
}

fn in_lobby(lobby: &Value, puuid: &str) -> bool {
    lobby["members"]
        .as_array()
        .is_some_and(|members| members.iter().any(|member| member["puuid"] == puuid))
}

fn presence(entry: &Value, availability: &str) -> &'static str {
    match entry["lol"]["gameStatus"].as_str().unwrap_or("") {
        "inGame" => "In game",
        "championSelect" => "Champ select",
        "inQueue" => "In queue",
        status if status.starts_with("hosting") => "In lobby",
        _ if availability == "dnd" => "Busy",
        _ if availability == "away" => "Away",
        _ => "Available",
    }
}

pub(crate) fn resolve_name(lcu: &mut Lcu, generation: u64, puuid: &str) -> Option<String> {
    if puuid.is_empty()
        || !puuid
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return None;
    }
    let profile = lcu
        .get(
            generation,
            &format!("/lol-summoner/v1/summoners-by-puuid-cached/{puuid}"),
        )
        .ok()?;
    if profile.get("nameVisibilityType").is_some() && profile["nameVisibilityType"] != "VISIBLE" {
        return None;
    }
    let name = riot_id(&profile);
    (!name.is_empty()).then_some(name)
}

pub fn refresh_invites(lcu: &mut Lcu, generation: u64, panel: &mut Panel) -> Result<()> {
    let lobby = optional_lobby(lcu, generation, panel)?;
    let response = lcu.get(generation, "/lol-chat/v1/friends").ok();
    let mut friends: Vec<_> = if let Some(friends) = response.as_ref().and_then(Value::as_array) {
        friends
            .iter()
            .filter_map(|entry| {
                let availability = entry["availability"].as_str()?;
                let product = entry["product"].as_str().unwrap_or("");
                if matches!(availability, "" | "offline" | "mobile")
                    || !matches!(product, "" | "league_of_legends")
                {
                    return None;
                }
                let puuid = entry["puuid"].as_str()?.to_owned();
                let id = entry["summonerId"]
                    .as_u64()
                    .or_else(|| entry["summonerId"].as_str()?.parse().ok())
                    .unwrap_or(0);
                let name = riot_id(entry);
                (!puuid.is_empty() && !name.is_empty()).then(|| Friend {
                    in_lobby: false,
                    puuid,
                    id,
                    name,
                    presence: presence(entry, availability).into(),
                    note: entry["statusMessage"].as_str().unwrap_or_default().into(),
                })
            })
            .collect()
    } else {
        panel.friends.clone()
    };
    for friend in &mut friends {
        friend.in_lobby = in_lobby(&lobby, &friend.puuid);
    }
    friends.sort_by_cached_key(|f| f.name.to_lowercase());
    let local_puuid = lobby["localMember"]["puuid"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if lobby["members"].as_array().is_none_or(Vec::is_empty) {
                return None;
            }
            lcu.get(generation, "/lol-login/v1/session").ok()?["puuid"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_default();
    let honor_targets = lobby["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|member| {
            let puuid = member["puuid"]
                .as_str()
                .filter(|id| !id.is_empty() && *id != local_puuid)?;
            if member["isLocalMember"] == true || member["isBot"] == true {
                return None;
            }
            let member_name = riot_id(member);
            let name = friends
                .iter()
                .find(|f| f.puuid == puuid)
                .map(|f| f.name.clone())
                .or_else(|| (!member_name.is_empty()).then_some(member_name))
                .or_else(|| {
                    panel
                        .honor_targets
                        .iter()
                        .find(|(id, _)| id == puuid)
                        .map(|(_, name)| name.clone())
                })
                .or_else(|| resolve_name(lcu, generation, puuid))
                .unwrap_or_else(|| "Teammate".to_owned());
            Some((puuid.to_owned(), name))
        })
        .collect();
    panel.honor_targets = honor_targets;
    panel.friends = friends;
    let received = lcu.get(generation, RECEIVED)?;
    let received = rows(&received)?
        .iter()
        .filter_map(|entry| {
            let id = entry["invitationId"].as_str().filter(|s| !s.is_empty())?;
            if !matches!(
                entry["state"].as_str().unwrap_or(""),
                "" | "Pending" | "Requested"
            ) {
                return None;
            }
            let from = entry["fromPuuid"].as_str().unwrap_or("");
            let name = entry["fromSummonerName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    panel
                        .friends
                        .iter()
                        .find(|f| f.puuid == from)
                        .map(|f| f.name.as_str())
                })
                .map(str::to_owned)
                .or_else(|| {
                    panel
                        .received
                        .iter()
                        .find(|invite| invite.id == id)
                        .map(|invite| invite.name.clone())
                })
                .or_else(|| resolve_name(lcu, generation, from))
                .unwrap_or_else(|| "Unknown player".to_owned());
            Some(Invite {
                id: id.into(),
                name,
                queue: entry["gameConfig"]["queueId"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    panel.received = received;
    let sent = if lobby.is_null() {
        panel.invited.clear();
        Value::Array(vec![])
    } else {
        lcu.get(generation, SENT)?
    };
    panel.sent = rows(&sent)?
        .iter()
        .filter_map(|entry| {
            let to = entry["toPuuid"].as_str()?;
            let name = panel.invited.get(to)?;
            Some((
                name.clone(),
                entry["state"].as_str().unwrap_or("").to_owned(),
            ))
        })
        .collect();
    Ok(())
}

pub fn run(lcu: &mut Lcu, g: u64, panel: &mut Panel, action: Action) -> Result<()> {
    if matches!(
        action,
        Action::Create(..) | Action::Close | Action::Search(_) | Action::Answer(_, true)
    ) {
        panel.bots = Default::default();
    }
    panel.notice = match action {
        Action::Queues => {
            panel.queues = queues(lcu, g)?;
            format!("{} modes", panel.queues.len())
        }
        Action::Create(id, roles) => {
            let id = if id == 0 {
                panel.queues = queues(lcu, g)?;
                mayhem(&panel.queues)
            } else {
                id
            };
            lcu.request(g, Method::POST, LOBBY, Some(&json!({"queueId":id})))?;
            panel.invited.clear();
            panel.sent.clear();
            if matches!(id, 400 | 420 | 440 | 490) {
                lcu.request(g, Method::PUT, ROLES, Some(&role_body(roles)))
                    .map_err(|error| {
                        format!("Lobby request acknowledged. Role selection failed: {error}")
                    })?;
            }
            "Create lobby request acknowledged".into()
        }
        Action::Roles(roles) => {
            lcu.request(g, Method::PUT, ROLES, Some(&role_body(roles)))?;
            "Roles request acknowledged".into()
        }
        Action::Search(start) => {
            let expected = if start { "Lobby" } else { "Matchmaking" };
            if lcu.get(g, PHASE)? != expected {
                return Err("Matchmaking phase changed".into());
            }
            lcu.request(
                g,
                if start { Method::POST } else { Method::DELETE },
                SEARCH,
                None,
            )?;
            if start {
                "Start queue request acknowledged"
            } else {
                "Stop queue request acknowledged"
            }
            .into()
        }
        Action::Close => {
            if !matches!(lcu.get(g, PHASE)?.as_str(), Some("Lobby" | "Matchmaking")) {
                return Err("No open room to close".into());
            }
            lcu.request(g, Method::DELETE, LOBBY, None)?;
            panel.sent.clear();
            panel.invited.clear();
            "Close lobby request acknowledged".into()
        }
        Action::Ready(accept) => {
            if lcu.get(g, PHASE)? != "ReadyCheck" {
                return Err("No match is waiting for an answer".into());
            }
            let action = if accept { "accept" } else { "decline" };
            lcu.request(
                g,
                Method::POST,
                &format!("/lol-matchmaking/v1/ready-check/{action}"),
                None,
            )?;
            if accept {
                "Accept match request acknowledged"
            } else {
                "Decline match request acknowledged"
            }
            .into()
        }
        Action::Dismiss => {
            lcu.request(
                g,
                Method::POST,
                "/lol-end-of-game/v1/state/dismiss-stats",
                None,
            )?;
            "Dismiss stats request acknowledged".into()
        }
        Action::RefreshInvites => {
            refresh_invites(lcu, g, panel)?;
            String::new()
        }
        Action::Invite(ids) => {
            let lobby = optional_lobby(lcu, g, panel)?;
            if lobby.is_null() {
                return Err("Create a lobby before inviting friends".into());
            }
            let friends: Vec<_> = panel
                .friends
                .iter()
                .filter(|f| ids.contains(&f.puuid) && !in_lobby(&lobby, &f.puuid))
                .collect();
            if friends.is_empty() {
                return Err("Nobody to invite".into());
            }
            let count = friends.len();
            let targets = Value::Array(
                friends
                    .iter()
                    .map(|f| json!({"toSummonerId":f.id,"toSummonerPuuid":f.puuid}))
                    .collect(),
            );
            lcu.request(g, Method::POST, SENT, Some(&targets))?;
            panel.invited.extend(
                friends
                    .into_iter()
                    .map(|friend| (friend.puuid.clone(), friend.name.clone())),
            );
            format!("Lobby invitations acknowledged for {count} players")
        }
        Action::Answer(id, accept) => {
            let verb = if accept { "accept" } else { "decline" };
            let mut url = reqwest::Url::parse(&format!("https://localhost{RECEIVED}"))
                .map_err(|_| "Invalid invitation endpoint")?;
            url.path_segments_mut()
                .map_err(|_| "Invalid invitation endpoint")?
                .extend([id.as_str(), verb]);
            lcu.request(g, Method::POST, url.path(), None)?;
            panel.received.retain(|invite| invite.id != id);
            if accept {
                "Accept invitation request acknowledged"
            } else {
                "Decline invitation request acknowledged"
            }
            .into()
        }
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honor_targets_exclude_self_and_survive_social_read_failures() {
        use crate::lcu::MockRequest;
        let step = |endpoint, result| MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            step(
                LOBBY,
                Ok(json!({"members":[
                    {"puuid":"self","gameName":"My account"},
                    {"puuid":"premade","gameName":"Premade","tagLine":"TR1"},
                    {"puuid":"bot","isBot":true}
                ]})),
            ),
            step(
                "/lol-chat/v1/friends",
                Err("Client returned HTTP 503".into()),
            ),
            step("/lol-login/v1/session", Ok(json!({"puuid":"self"}))),
            step(RECEIVED, Err("Client returned HTTP 503".into())),
        ]);
        let mut panel = Panel::default();
        assert!(refresh_invites(&mut lcu, 1, &mut panel).is_err());
        assert_eq!(
            panel.honor_targets,
            [("premade".into(), "Premade#TR1".into())]
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn resolves_mayhem_without_selecting_skirmish() {
        let queues = vec![(1, "Arbede Kaos".into()), (2, "ARAM: Şamata".into())];
        assert_eq!(mayhem(&queues), 2);
        assert_eq!(mayhem(&queues[..1]), 2300);
    }
}
