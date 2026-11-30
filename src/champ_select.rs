use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

const SESSION: &str = "/lol-champ-select/v1/session";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
const DODGE: &str = "/lol-gameflow/v1/session/dodge";
const DODGE_FALLBACK: &str = "/lol-login/v1/session/invoke?destination=lcdsServiceProxy&method=call&args=%5B%22%22%2C%22teambuilder-draft%22%2C%22quitV2%22%2C%22%22%5D";
pub const RANDOM_PICK: u64 = u64::MAX;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwapKind {
    Champion,
    Position,
    Order,
}

impl SwapKind {
    fn field(self) -> &'static str {
        match self {
            Self::Champion => "championSwaps",
            Self::Position => "positionSwaps",
            Self::Order => "pickOrderSwaps",
        }
    }
    fn route(self) -> &'static str {
        match self {
            Self::Champion => "champion-swaps",
            Self::Position => "position-swaps",
            Self::Order => "pick-order-swaps",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Champion => "Champ",
            Self::Position => "Lane",
            Self::Order => "Order",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Reply {
    Request,
    Cancel,
    Accept,
    Decline,
}

impl Reply {
    pub fn label(self) -> &'static str {
        match self {
            Self::Request => "Request",
            Self::Cancel => "Cancel",
            Self::Accept => "Accept",
            Self::Decline => "Decline",
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Swap {
    pub kind: SwapKind,
    pub id: u64,
    pub state: String,
    pub cell: u64,
}

impl Swap {
    pub fn replies(&self) -> &[Reply] {
        match self.state.as_str() {
            "AVAILABLE" => &[Reply::Request],
            "SENT" => &[Reply::Cancel],
            "RECEIVED" => &[Reply::Accept, Reply::Decline],
            _ => &[],
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Panel {
    pub game: Option<u64>,
    pub active: bool,
    pub phase: String,
    pub bench: Vec<(u64, String)>,
    pub swaps: Vec<Swap>,
    pub teammates: Vec<Teammate>,
    pub bench_enabled: bool,
    pub local_champion: Option<String>,
    pub own_position: String,
    pub enemies: Vec<(u64, String)>,
    pub unavailable: Vec<u64>,
    pub pickable: Option<std::sync::Arc<[u64]>>,
    pub turn: String,
    pub timer_phase: String,
    pub timer_sample: Option<TimerSample>,
    pub deadline: Option<Instant>,
    pub champions: std::sync::Arc<[(u64, String)]>,
    pub owned: Option<std::sync::Arc<[(u64, String)]>>,
}

#[derive(Clone, PartialEq)]
pub struct TimerSample {
    remaining: u64,
    total: Option<u64>,
    actions: Vec<(u64, u64)>,
}

#[derive(Clone, PartialEq)]
pub struct Teammate {
    pub cell: u64,
    pub name: String,
    pub champion: String,
    pub position: String,
}

pub enum Action {
    Dodge(Option<u64>),
    Swap(Option<u64>, SwapKind, u64, Reply),
    ReplyAll(bool),
    Complete(bool, u64),
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn bench(session: &Value) -> impl Iterator<Item = u64> + '_ {
    list(&session["benchChampions"]).iter().filter_map(|row| {
        id(&row["championId"])
            .or_else(|| id(row))
            .filter(|id| *id > 0)
    })
}

fn slots(session: &Value, kind: SwapKind) -> &[Value] {
    let field = &session[kind.field()];
    if kind == SwapKind::Champion && !field.is_array() {
        list(&session["trades"])
    } else {
        list(field)
    }
}

fn active_actions(session: &Value) -> impl Iterator<Item = &Value> {
    list(&session["actions"])
        .iter()
        .flat_map(list)
        .filter(|action| action["completed"] == false && action["isInProgress"] == true)
}

fn local_action<'a>(session: &'a Value, kind: &str) -> Option<&'a Value> {
    let local = id(&session["localPlayerCellId"])?;
    active_actions(session)
        .find(|action| id(&action["actorCellId"]) == Some(local) && action["type"] == kind)
}

fn hovered_champion(session: &Value, action: &Value, ban: bool) -> Option<u64> {
    id(&action["championId"]).filter(|id| *id > 0).or_else(|| {
        if ban {
            return None;
        }
        let cell = id(&session["localPlayerCellId"])?;
        let local = list(&session["myTeam"])
            .iter()
            .find(|member| id(&member["cellId"]) == Some(cell))?;
        id(&local["championPickIntent"]).filter(|id| *id > 0)
    })
}

fn panel(
    session: &Value,
    name: impl Fn(u64) -> String,
    mut player_name: impl FnMut(&Value) -> Option<String>,
) -> Panel {
    let bench: Vec<_> = bench(session).map(|id| (id, name(id))).collect();
    let local = id(&session["localPlayerCellId"]);
    let team = list(&session["myTeam"]);
    let own_position = team
        .iter()
        .find(|member| id(&member["cellId"]) == local)
        .and_then(|member| member["assignedPosition"].as_str())
        .unwrap_or_default()
        .to_owned();
    let locked_cells: HashSet<_> = list(&session["actions"])
        .iter()
        .flat_map(list)
        .filter(|action| action["type"] == "pick" && action["completed"] == true)
        .filter_map(|action| id(&action["actorCellId"]))
        .collect();
    let enemies = list(&session["theirTeam"])
        .iter()
        .filter(|member| {
            id(&member["cellId"]).is_some_and(|cell| locked_cells.contains(&cell))
                || session["timer"]["phase"] == "FINALIZATION"
        })
        .filter_map(|member| id(&member["championId"]).filter(|id| *id > 0))
        .map(|id| (id, name(id)))
        .collect();
    let mut unavailable: Vec<_> = unavailable_champions(session).into_iter().collect();
    unavailable.sort_unstable();
    let selected_champion = |member: &Value| {
        id(&member["championId"])
            .filter(|id| *id > 0)
            .or_else(|| id(&member["championPickIntent"]).filter(|id| *id > 0))
            .map(&name)
    };
    let local_champion = team
        .iter()
        .find(|member| id(&member["cellId"]) == local)
        .and_then(selected_champion);
    let teammates: Vec<_> = team
        .iter()
        .filter_map(|member| {
            let cell = id(&member["cellId"]).filter(|cell| Some(*cell) != local)?;
            let display = player_name(member).unwrap_or_else(|| format!("Teammate {}", cell + 1));
            Some(Teammate {
                cell,
                name: display,
                champion: selected_champion(member).unwrap_or_else(|| "picking...".into()),
                position: member["assignedPosition"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
            })
        })
        .collect();
    let swaps = [SwapKind::Champion, SwapKind::Position, SwapKind::Order]
        .into_iter()
        .flat_map(|kind| {
            slots(session, kind).iter().filter_map(move |row| {
                let cell = id(&row["cellId"])?;
                if Some(cell) == local {
                    return None;
                }
                Some(Swap {
                    kind,
                    id: id(&row["id"])?,
                    state: row["state"]
                        .as_str()
                        .filter(|state| !state.is_empty())?
                        .into(),
                    cell,
                })
            })
        })
        .collect();
    let turn = ["ban", "pick"]
        .into_iter()
        .find(|kind| local_action(session, kind).is_some())
        .unwrap_or("");
    let timer = &session["timer"];
    let timer_sample = timer_remaining(timer).map(|remaining| TimerSample {
        remaining,
        total: timer["totalTimeInPhase"].as_u64(),
        actions: active_actions(session)
            .filter_map(|action| Some((id(&action["id"])?, id(&action["actorCellId"])?)))
            .collect(),
    });
    let phase = timer["phase"].as_str().unwrap_or("champ select");
    let active = active_actions(session)
        .find_map(|action| {
            action["type"]
                .as_str()
                .filter(|kind| matches!(*kind, "pick" | "ban"))
        })
        .unwrap_or("");
    let label = match (active, phase) {
        ("pick", _) => "pick phase",
        ("ban", _) => "ban phase",
        (_, "PLANNING") => "planning",
        (_, "FINALIZATION") => "finalizing",
        (_, "BAN_PICK") => "ban/pick",
        (_, phase) => phase,
    };
    Panel {
        game: id(&session["gameId"]),
        active: true,
        phase: "ChampSelect".into(),
        bench_enabled: session["benchEnabled"] == true || !bench.is_empty(),
        bench,
        swaps,
        teammates,
        local_champion,
        own_position,
        enemies,
        unavailable,
        pickable: None,
        turn: turn.into(),
        timer_phase: label.into(),
        deadline: timer_sample
            .as_ref()
            .and_then(|sample| Instant::now().checked_add(Duration::from_millis(sample.remaining))),
        timer_sample,
        champions: Default::default(),
        owned: None,
    }
}

fn timer_remaining(timer: &Value) -> Option<u64> {
    if timer["isInfinite"] == true {
        return None;
    }
    timer["adjustedTimeLeftInPhase"]
        .as_i64()
        .map(|ms| ms.max(0) as u64)
}

#[derive(Default)]
pub struct TeammateNames {
    game: Option<u64>,
    entries: HashMap<String, CachedName>,
}

struct CachedName {
    name: Option<String>,
    attempted: Instant,
}

pub fn read(
    lcu: &mut Lcu,
    generation: u64,
    name: impl Fn(u64) -> String,
    teammates: &mut TeammateNames,
) -> Result<Panel> {
    let phase = lcu.get(generation, PHASE)?;
    if phase != "ChampSelect" {
        *teammates = TeammateNames::default();
        return Ok(Panel {
            phase: phase.as_str().unwrap_or_default().to_owned(),
            ..Panel::default()
        });
    }
    Ok(match lcu.get(generation, SESSION) {
        Ok(session) => {
            let game = id(&session["gameId"]);
            if teammates.game != game {
                teammates.game = game;
                teammates.entries.clear();
            }
            panel(&session, name, |member| {
                display_name(member).or_else(|| {
                    let puuid = visible_puuid(member)?;
                    let now = Instant::now();
                    if let Some(cached) = teammates.entries.get(puuid)
                        && (cached.name.is_some()
                            || now.duration_since(cached.attempted) < Duration::from_secs(60))
                    {
                        return cached.name.clone();
                    }
                    let resolved = crate::game::resolve_name(lcu, generation, puuid);
                    teammates.entries.insert(
                        puuid.to_owned(),
                        CachedName {
                            name: resolved.clone(),
                            attempted: now,
                        },
                    );
                    resolved
                })
            })
        }
        Err(_) => Panel {
            phase: "ChampSelect".into(),
            ..Panel::default()
        },
    })
}

pub fn owned_champions(lcu: &mut Lcu, generation: u64) -> Result<std::sync::Arc<[(u64, String)]>> {
    let value = lcu.get(generation, "/lol-champions/v1/owned-champions-minimal")?;
    let mut champions: Vec<_> = value
        .as_array()
        .ok_or("Invalid owned champions response")?
        .iter()
        .filter_map(|row| {
            if row["freeToPlay"] != true
                && row["ownership"]["owned"] != true
                && row["ownership"]["xboxGPReward"] != true
            {
                return None;
            }
            let id = id(&row["id"]).filter(|id| *id > 0 && *id < 1000)?;
            let name = row["name"].as_str().filter(|name| !name.is_empty())?;
            Some((id, name.to_owned()))
        })
        .collect();
    champions.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    champions.dedup_by(|a, b| a.1 == b.1);
    Ok(champions.into())
}

fn unavailable_champions(session: &Value) -> HashSet<u64> {
    ["myTeamBans", "theirTeamBans"]
        .into_iter()
        .flat_map(|key| list(&session["bans"][key]))
        .filter_map(id)
        .chain(
            ["myTeam", "theirTeam"]
                .into_iter()
                .flat_map(|key| list(&session[key]))
                .filter_map(|row| id(&row["championId"])),
        )
        .filter(|id| *id > 0)
        .collect()
}

fn resolve_pick(lcu: &mut Lcu, generation: u64, session: &Value, selected: u64) -> Result<u64> {
    use std::{collections::hash_map::RandomState, hash::BuildHasher};
    if selected != RANDOM_PICK {
        return Ok(selected);
    }
    let unavailable = unavailable_champions(session);
    let pickable = lcu.get(generation, "/lol-champ-select/v1/pickable-champion-ids")?;
    let candidates: Vec<_> = list(&pickable)
        .iter()
        .filter_map(id)
        .filter(|id| *id > 0 && !unavailable.contains(id))
        .collect();
    if candidates.is_empty() {
        return Err("No available champion for a random pick".into());
    }
    let index = RandomState::new().hash_one(candidates.len()) as usize % candidates.len();
    Ok(candidates[index])
}

#[derive(PartialEq)]
pub struct Completion {
    ban: bool,
    result: Result<(u64, bool)>,
}

impl Completion {
    pub fn message(&self, champions: &[(u64, String)]) -> String {
        match &self.result {
            Ok((id, from_box)) => {
                let champion = champions
                    .iter()
                    .find(|(champion_id, _)| champion_id == id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_else(|| format!("#{id}"));
                let verb = if self.ban { "Banned" } else { "Picked" };
                let source = if *from_box { "box" } else { "client hover" };
                format!("{verb} {champion} (from {source})")
            }
            Err(error) => error.clone(),
        }
    }

    pub fn late_message(&self, champions: &[(u64, String)]) -> String {
        let kind = if self.ban { "Ban late" } else { "Lock late" };
        format!("{kind}: {}", self.message(champions))
    }
}

fn complete(
    lcu: &mut Lcu,
    generation: u64,
    session: &Value,
    action: &Value,
    ban: bool,
    fallback: u64,
) -> Result<(u64, bool)> {
    let action_id = id(&action["id"]).ok_or("Champion select action has no ID")?;
    let hover = hovered_champion(session, action, ban);
    let selected = resolve_pick(lcu, generation, session, hover.unwrap_or(fallback))?;
    let kind = if ban { "ban" } else { "pick" };
    if selected == 0 {
        return Err(format!(
            "Hover a champion in the client or select one for the {kind}"
        ));
    }
    lcu.request(
        generation,
        Method::PATCH,
        &format!("{SESSION}/actions/{action_id}"),
        Some(&json!({"completed":true,"championId":selected})),
    )
    .map_err(|error| format!("{kind} failed: {error}"))?;
    Ok((selected, hover.is_none()))
}

#[derive(Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Config {
    pub chosen: [u64; 2],
    pub immediate: [bool; 2],
    pub late: [bool; 2],
    pub late_seconds: i32,
    pub swap_mode: usize,
    pub swap_delay: i32,
    pub side_notification: bool,
    pub message: String,
    pub message_delay: i32,
    pub message_count: i32,
    pub message_interval: i32,
    #[serde(skip)]
    pub bench: Option<BenchChoice>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BenchChoice {
    pub game: Option<u64>,
    pub champion: u64,
    pub started: Instant,
}

pub fn try_bench(
    lcu: &mut Lcu,
    generation: u64,
    session: &Value,
    choice: BenchChoice,
) -> Option<String> {
    if id(&session["gameId"]) != choice.game {
        return Some("Champ select changed; bench swap cancelled".into());
    }
    let local = id(&session["localPlayerCellId"]);
    let already_taken = list(&session["myTeam"]).iter().any(|member| {
        id(&member["cellId"]) == local && id(&member["championId"]) == Some(choice.champion)
    });
    if already_taken {
        return Some("Bench champion is yours".into());
    }
    if bench(session).any(|id| id == choice.champion) {
        match lcu.request(
            generation,
            Method::POST,
            &format!("{SESSION}/bench/swap/{}", choice.champion),
            None,
        ) {
            Ok(_) => return Some("Bench swap sent".into()),
            Err(error) if choice.game.is_none() => return Some(error),
            Err(_) => {}
        }
    } else if choice.game.is_none() {
        return Some("That champion is no longer on the bench".into());
    }
    None
}

impl Default for Config {
    fn default() -> Self {
        Self {
            chosen: [0; 2],
            immediate: [false; 2],
            late: [false; 2],
            late_seconds: 3,
            swap_mode: 0,
            swap_delay: 1500,
            side_notification: false,
            message: String::new(),
            message_delay: 0,
            message_count: 1,
            message_interval: 0,
            bench: None,
        }
    }
}

impl Config {
    pub fn enabled(&self) -> bool {
        self.bench.is_some()
            || self.side_notification
            || !self.message.trim().is_empty()
            || self.swap_mode != 0
            || self.late.contains(&true)
            || self
                .immediate
                .iter()
                .zip(self.chosen)
                .any(|(enabled, id)| *enabled && id > 0)
    }
}

#[derive(Default)]
pub struct Automation {
    game: Option<u64>,
    deadline: Option<(u64, u64, Instant)>,
    completed: HashSet<u64>,
    swap_seen: HashMap<(SwapKind, u64), Instant>,
    swap_sent: HashSet<(SwapKind, u64)>,
    retry_after: Option<Instant>,
    chat: ChatAutomation,
}

#[derive(Default)]
struct ChatAutomation {
    client: Option<Lcu>,
    conversation: Option<String>,
    started: Option<Instant>,
    next: Option<Instant>,
    notified: bool,
    sent: i32,
}

impl ChatAutomation {
    fn tick(
        &mut self,
        lcu: &mut Lcu,
        generation: u64,
        session: &Value,
        config: &Config,
    ) -> Result<()> {
        if (!config.side_notification || self.notified)
            && (config.message.trim().is_empty() || self.sent >= config.message_count.clamp(1, 10))
        {
            return Ok(());
        }
        let now = Instant::now();
        let began = *self.started.get_or_insert(now);
        if self.next.is_some_and(|time| now < time) {
            return Ok(());
        }
        if self.conversation.is_none() {
            if now.duration_since(began) > Duration::from_secs(10) {
                return Ok(());
            }
            self.next = Some(now + Duration::from_millis(750));
            if self.client.is_none() {
                self.client = Some(Lcu::riot()?);
            }
            let client = self.client.as_mut().ok_or("Riot Client unavailable")?;
            if !client.refresh()? {
                return Ok(());
            }
            let users = client.get(client.generation, "/chat/v5/participants")?;
            self.conversation = list(&users["participants"])
                .iter()
                .filter_map(|user| user["cid"].as_str())
                .find(|id| id.contains("champ-select"))
                .map(str::to_owned);
            if self.conversation.is_none() {
                return Ok(());
            }
            self.next =
                Some(now + Duration::from_millis(config.message_delay.clamp(0, 10000) as u64));
        }
        let cid = self
            .conversation
            .as_deref()
            .ok_or("Champion select chat unavailable")?;
        let mut url = reqwest::Url::parse("https://localhost/lol-chat/v1/conversations")
            .map_err(|_| "Invalid chat route")?;
        url.path_segments_mut()
            .map_err(|_| "Invalid chat route")?
            .extend([cid, "messages"]);
        if config.side_notification && !self.notified {
            let local = id(&session["localPlayerCellId"]);
            let team = list(&session["myTeam"])
                .iter()
                .find(|row| id(&row["cellId"]) == local)
                .and_then(|row| id(&row["team"]));
            let side = match team {
                Some(1 | 100) => Some("Blue"),
                Some(2 | 200) => Some("Red"),
                _ => None,
            };
            self.notified = true;
            if let Some(side) = side {
                lcu.request(
                    generation,
                    Method::POST,
                    url.path(),
                    Some(&json!({
                        "type":"celebration","body":format!("You are on the {side} Side")
                    })),
                )?;
            }
        }
        if !config.message.trim().is_empty()
            && self.sent < config.message_count.clamp(1, 10)
            && self.next.is_some_and(|time| now >= time)
        {
            self.next =
                Some(now + Duration::from_millis(config.message_interval.clamp(250, 4000) as u64));
            lcu.request(
                generation,
                Method::POST,
                url.path(),
                Some(&json!({"type":"chat","body":config.message})),
            )?;
            self.sent += 1;
        }
        Ok(())
    }
}

impl Automation {
    pub fn tick(
        &mut self,
        lcu: &mut Lcu,
        generation: u64,
        session: &Value,
        config: &Config,
        mut report_late: impl FnMut(Option<u64>, Completion),
    ) -> Result<()> {
        let game = id(&session["gameId"]);
        if game != self.game {
            *self = Self {
                game,
                ..Self::default()
            };
        }
        let now = Instant::now();
        if self.retry_after.is_some_and(|deadline| now < deadline) {
            return Ok(());
        }
        for (index, kind) in ["pick", "ban"].into_iter().enumerate() {
            let Some(action) = local_action(session, kind) else {
                continue;
            };
            let Some(action_id) = id(&action["id"]) else {
                continue;
            };
            if self.completed.contains(&action_id) {
                continue;
            }
            let late = if config.late[index] {
                if let Some(ms) = timer_remaining(&session["timer"]) {
                    if !self
                        .deadline
                        .is_some_and(|(id, snapshot, _)| id == action_id && snapshot == ms)
                    {
                        self.deadline = now
                            .checked_add(Duration::from_millis(ms))
                            .map(|deadline| (action_id, ms, deadline));
                    }
                    self.deadline.is_some_and(|(_, _, deadline)| {
                        deadline.saturating_duration_since(now)
                            <= Duration::from_secs(config.late_seconds.clamp(1, 25) as u64)
                    })
                } else {
                    false
                }
            } else {
                false
            };
            if late || config.immediate[index] && !config.late[index] && config.chosen[index] > 0 {
                self.retry_after = Some(now + Duration::from_millis(600));
                let result = complete(
                    lcu,
                    generation,
                    session,
                    action,
                    index == 1,
                    config.chosen[index],
                );
                if result.is_ok() {
                    self.completed.insert(action_id);
                }
                if late {
                    report_late(
                        game,
                        Completion {
                            ban: index == 1,
                            result,
                        },
                    );
                } else {
                    result?;
                }
            }
        }
        if config.swap_mode != 0 {
            let verb = if config.swap_mode == 2 {
                "accept"
            } else {
                "decline"
            };
            let mut current = HashSet::new();
            for kind in [SwapKind::Position, SwapKind::Order] {
                for slot in slots(session, kind)
                    .iter()
                    .filter(|slot| slot["state"] == "RECEIVED")
                {
                    let Some(swap) = id(&slot["id"]) else {
                        continue;
                    };
                    let key = (kind, swap);
                    current.insert(key);
                    let seen = *self.swap_seen.entry(key).or_insert(now);
                    if !self.swap_sent.contains(&key)
                        && now.duration_since(seen)
                            >= Duration::from_millis(config.swap_delay.clamp(0, 10000) as u64)
                    {
                        self.retry_after = Some(now + Duration::from_millis(600));
                        lcu.request(
                            generation,
                            Method::POST,
                            &format!("{SESSION}/{}/{swap}/{verb}", kind.route()),
                            None,
                        )?;
                        self.swap_sent.insert(key);
                    }
                }
            }
            self.swap_seen.retain(|key, _| current.contains(key));
            self.swap_sent.retain(|key| current.contains(key));
        }
        self.chat.tick(lcu, generation, session, config)?;
        Ok(())
    }
}

pub fn session(lcu: &mut Lcu, generation: u64) -> Result<Value> {
    lcu.get(generation, SESSION)
}

fn visible_riot_id(member: &Value) -> Option<(&str, &str)> {
    if member["nameVisibilityType"] == "HIDDEN" {
        return None;
    }
    let name = member["gameName"]
        .as_str()
        .filter(|value| !value.is_empty())?;
    let tag = member["tagLine"]
        .as_str()
        .filter(|value| !value.is_empty())?;
    Some((name, tag))
}

fn display_name(member: &Value) -> Option<String> {
    if member["nameVisibilityType"] == "HIDDEN" {
        return None;
    }
    if let Some((name, tag)) = visible_riot_id(member) {
        return Some(format!("{name}#{tag}"));
    }
    ["gameName", "summonerName"]
        .into_iter()
        .find_map(|key| member[key].as_str().filter(|name| !name.is_empty()))
        .map(str::to_owned)
}

fn visible_puuid(member: &Value) -> Option<&str> {
    if member["nameVisibilityType"] == "HIDDEN" {
        return None;
    }
    member["puuid"].as_str().filter(|puuid| {
        puuid.bytes().any(|byte| !matches!(byte, b'0' | b'-'))
            && puuid
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
}

pub fn scout(lcu: &mut Lcu, generation: u64, names: &HashMap<u64, String>) -> Result<String> {
    let session = session(lcu, generation)?;
    let mut report = Vec::new();
    for member in list(&session["myTeam"]) {
        let puuid = visible_puuid(member);
        let name = display_name(member)
            .or_else(|| crate::game::resolve_name(lcu, generation, puuid?))
            .unwrap_or_else(|| match id(&member["cellId"]) {
                Some(cell) => format!("Cell {cell}"),
                None => "Teammate".into(),
            });
        let Some(puuid) = puuid else {
            report.push(format!("{name}  ->  hidden"));
            continue;
        };
        let route = format!("/lol-champion-mastery/v1/{puuid}/champion-mastery/top?limit=3");
        let mastery = lcu.request(generation, Method::POST, &route, Some(&json!({})));
        let summary = match mastery {
            Ok(data) => list(&data)
                .iter()
                .take(3)
                .map(|row| {
                    let champion = id(&row["championId"])
                        .and_then(|id| names.get(&id))
                        .map_or("Unknown", String::as_str);
                    format!(
                        "{champion} (lvl {}, {} pts)",
                        row["championLevel"], row["championPoints"]
                    )
                })
                .collect::<Vec<_>>()
                .join(", "),
            Err(error) => error,
        };
        report.push(format!(
            "{name}  ->  {}",
            if summary.is_empty() {
                "No mastery data"
            } else {
                &summary
            }
        ));
    }
    if report.is_empty() {
        return Err("No teammates found in champ select".into());
    }
    Ok(report.join("\n"))
}

pub const SEARCH_SITES: [&str; 4] = ["OP.GG", "U.GG", "PORO.GG", "Porofessor.gg"];

pub fn multi_search(lcu: &mut Lcu, generation: u64, site: usize) -> Result<String> {
    let session = session(lcu, generation)?;
    let team = list(&session["myTeam"]);
    let mut ids = Vec::new();
    for member in team {
        if member["nameVisibilityType"] == "HIDDEN" {
            continue;
        }
        let mut profile = Value::Null;
        if visible_riot_id(member).is_none()
            && let Some(id) = id(&member["summonerId"]).filter(|id| *id > 0)
        {
            profile = lcu
                .get(generation, &format!("/lol-summoner/v1/summoners/{id}"))
                .unwrap_or(Value::Null);
        }
        if let Some((name, tag)) = visible_riot_id(member).or_else(|| visible_riot_id(&profile)) {
            ids.push(if site == 1 {
                format!("{name}-{tag}")
            } else {
                format!("{name}#{tag}")
            });
        }
    }
    if ids.is_empty() {
        return Err("No visible Riot IDs to search".into());
    }
    let (region, key) = if site == 1 {
        (
            lcu.get(generation, "/lol-rso-auth/v1/authorization")?,
            "currentPlatformId",
        )
    } else {
        (
            lcu.get(generation, "/riotclient/region-locale")?,
            "webRegion",
        )
    };
    let region = region[key]
        .as_str()
        .filter(|region| {
            !region.is_empty() && region.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .ok_or("Client region unavailable")?;
    let url = match site {
        0 => reqwest::Url::parse_with_params(
            &format!("https://op.gg/multisearch/{}", region.to_ascii_uppercase()),
            [("summoners", ids.join(","))],
        ),
        1 => reqwest::Url::parse_with_params(
            "https://u.gg/lol/multisearch",
            [
                ("summoners", ids.join(",")),
                ("region", region.to_ascii_lowercase()),
            ],
        ),
        2 => reqwest::Url::parse_with_params(
            "https://poro.gg/multi",
            [
                ("region", region.to_ascii_uppercase()),
                ("q", ids.join(",")),
            ],
        ),
        3 => {
            let mut url = reqwest::Url::parse("https://porofessor.gg/pregame/")
                .map_err(|_| "Invalid search URL")?;
            url.path_segments_mut()
                .map_err(|_| "Invalid search path")?
                .pop_if_empty()
                .extend([region, ids.join(",").as_str(), "soloqueue", "season"]);
            Ok(url)
        }
        _ => return Err("Unknown search site".into()),
    }
    .map_err(|_| "Invalid search URL")?;
    crate::windows_ops::open_url(&url)?;
    Ok(format!(
        "Opened {} for {} visible players",
        SEARCH_SITES[site],
        ids.len()
    ))
}

pub fn run(
    lcu: &mut Lcu,
    generation: u64,
    action: Action,
    closing: Option<&std::sync::atomic::AtomicBool>,
    champions: &[(u64, String)],
) -> Result<String> {
    if lcu.get(generation, PHASE)? != "ChampSelect" {
        return Err("Not in champ select".into());
    }
    let session = match lcu.get(generation, SESSION) {
        Ok(session) => session,
        Err(_) if matches!(action, Action::Dodge(None | Some(0))) => Value::Null,
        Err(error) => return Err(error),
    };
    let game = id(&session["gameId"]);
    match action {
        Action::Swap(expected, kind, swap, reply) => {
            let state = match reply {
                Reply::Request => "AVAILABLE",
                Reply::Cancel => "SENT",
                Reply::Accept | Reply::Decline => "RECEIVED",
            };
            if expected != game
                || !slots(&session, kind)
                    .iter()
                    .any(|row| id(&row["id"]) == Some(swap) && row["state"] == state)
            {
                return Err("That swap is no longer actionable".into());
            }
            let verb = reply.label().to_ascii_lowercase();
            lcu.request(
                generation,
                Method::POST,
                &format!("{SESSION}/{}/{swap}/{verb}", kind.route()),
                None,
            )?;
            Ok("Swap action sent".into())
        }
        Action::Complete(ban, fallback) => {
            let kind = if ban { "ban" } else { "pick" };
            let action = local_action(&session, kind)
                .ok_or_else(|| format!("It is not your turn to {kind}"))?;
            let selected = complete(lcu, generation, &session, action, ban, fallback)?;
            Ok(Completion {
                ban,
                result: Ok(selected),
            }
            .message(champions))
        }
        Action::ReplyAll(accept) => {
            let verb = if accept { "accept" } else { "decline" };
            let mut answered = 0;
            for kind in [SwapKind::Position, SwapKind::Order] {
                for row in slots(&session, kind)
                    .iter()
                    .filter(|row| row["state"] == "RECEIVED")
                {
                    if let Some(swap) = id(&row["id"]) {
                        lcu.request(
                            generation,
                            Method::POST,
                            &format!("{SESSION}/{}/{swap}/{verb}", kind.route()),
                            None,
                        )
                        .map_err(|error| {
                            format!("{answered} swaps answered before failure: {error}")
                        })?;
                        answered += 1;
                    }
                }
            }
            Ok(format!("{answered} swap requests answered"))
        }
        Action::Dodge(expected) => {
            let expected = expected.filter(|id| *id > 0);
            let game = game.filter(|id| *id > 0);
            if expected.is_some() && expected != game {
                return Err("Champ select changed; click Dodge again for the current room".into());
            }
            dodge(lcu, generation, game, closing)
        }
    }
}

fn dodge(
    lcu: &mut Lcu,
    generation: u64,
    game: Option<u64>,
    closing: Option<&std::sync::atomic::AtomicBool>,
) -> Result<String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut route = DODGE;
    let mut checked_custom = false;
    loop {
        if closing.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            return Err("Dodge cancelled because F1t is closing".into());
        }
        let result = lcu.request(generation, Method::POST, route, None);
        if result.as_ref().is_ok() || route == DODGE_FALLBACK {
            std::thread::sleep(Duration::from_millis(160));
        }
        let phase = lcu.get(generation, PHASE)?;
        if phase != "ChampSelect" {
            return dodge_result(&phase);
        }
        // Without a game id, try each route once but never keep retrying an unidentified room.
        if (game.is_none() && route == DODGE_FALLBACK) || Instant::now() >= deadline {
            return Err(result
                .err()
                .unwrap_or_else(|| "Dodge sent, but the room is still open".into()));
        }
        if id(&session(lcu, generation)?["gameId"]).filter(|id| *id > 0) != game {
            return Err("Champ select changed while waiting for the dodge".into());
        }
        if route == DODGE_FALLBACK && !checked_custom {
            checked_custom = true;
            if let Ok(room) = crate::private_room::Room::current(lcu, generation) {
                let phase = lcu.get(generation, PHASE)?;
                if phase != "ChampSelect" {
                    return dodge_result(&phase);
                }
                if id(&session(lcu, generation)?["gameId"]) != game {
                    return Err("Champ select changed while waiting for the dodge".into());
                }
                if closing.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                    return Err("Dodge cancelled because F1t is closing".into());
                }
                room.close(lcu)?;
                std::thread::sleep(Duration::from_millis(160));
                return dodge_result(&lcu.get(generation, PHASE)?);
            }
        }
        // A successful response can be just an acknowledgment while the room stays open.
        route = if route == DODGE {
            DODGE_FALLBACK
        } else {
            DODGE
        };
    }
}

fn dodge_result(phase: &Value) -> Result<String> {
    match phase.as_str() {
        Some("None" | "Lobby" | "Matchmaking" | "ReadyCheck") => Ok("Champ select closed".into()),
        Some(
            "GameStart" | "InProgress" | "Reconnect" | "WaitingForStats" | "PreEndOfGame"
            | "EndOfGame",
        ) => Err("Game started before dodge could be confirmed".into()),
        _ => Err("Could not confirm that champ select closed".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_context_contains_own_role_and_only_locked_visible_enemy_champions() {
        let session = json!({
            "gameId":42,
            "localPlayerCellId":0,
            "myTeam":[{"cellId":0,"assignedPosition":"bottom","championId":51}],
            "theirTeam":[
                {"cellId":5,"championId":22},
                {"cellId":6,"championId":222},
                {"cellId":7,"championPickIntent":21},
            ],
            "actions":[[
                {"actorCellId":5,"type":"pick","completed":true,"championId":22},
                {"actorCellId":6,"type":"pick","completed":false,"championId":222},
            ]],
            "bans":{"myTeamBans":[110],"theirTeamBans":[202]},
        });
        let view = panel(&session, |id| format!("#{id}"), |_| None);
        assert_eq!(view.own_position, "bottom");
        assert_eq!(view.enemies, [(22, "#22".into())]);
        assert_eq!(view.unavailable, [22, 51, 110, 202, 222]);
        assert!(view.pickable.is_none());
    }

    #[test]
    fn teammate_name_lookup_retries_a_failure_after_the_cooldown_and_keeps_success() {
        use crate::lcu::MockRequest;
        let session = json!({
            "gameId":123,
            "localPlayerCellId":0,
            "myTeam":[{"cellId":1,"puuid":"teammate"}]
        });
        let get = |endpoint, result| MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            get(PHASE, Ok(json!("ChampSelect"))),
            get(SESSION, Ok(session.clone())),
            get(
                "/lol-summoner/v1/summoners-by-puuid-cached/teammate",
                Err("Temporary failure".into()),
            ),
            get(PHASE, Ok(json!("ChampSelect"))),
            get(SESSION, Ok(session.clone())),
            get(PHASE, Ok(json!("ChampSelect"))),
            get(SESSION, Ok(session.clone())),
            get(
                "/lol-summoner/v1/summoners-by-puuid-cached/teammate",
                Ok(json!({"displayName":"Recovered player"})),
            ),
            get(PHASE, Ok(json!("ChampSelect"))),
            get(SESSION, Ok(session)),
        ]);
        let mut names = TeammateNames::default();
        assert_eq!(
            read(&mut lcu, 1, |id| id.to_string(), &mut names)
                .unwrap()
                .teammates[0]
                .name,
            "Teammate 2"
        );
        assert_eq!(
            read(&mut lcu, 1, |id| id.to_string(), &mut names)
                .unwrap()
                .teammates[0]
                .name,
            "Teammate 2"
        );
        names.entries.get_mut("teammate").unwrap().attempted -= Duration::from_secs(61);
        assert_eq!(
            read(&mut lcu, 1, |id| id.to_string(), &mut names)
                .unwrap()
                .teammates[0]
                .name,
            "Recovered player"
        );
        names.entries.get_mut("teammate").unwrap().attempted -= Duration::from_secs(61);
        assert_eq!(
            read(&mut lcu, 1, |id| id.to_string(), &mut names)
                .unwrap()
                .teammates[0]
                .name,
            "Recovered player"
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn only_own_active_action_can_be_completed_and_ban_never_uses_pick_intent() {
        let session = json!({
            "localPlayerCellId": 1,
            "myTeam": [{"cellId":1,"championPickIntent":22}],
            "actions": [[
                {"id":3,"actorCellId":2,"type":"ban","completed":false,"isInProgress":true,"championId":99},
                {"id":4,"actorCellId":1,"type":"ban","completed":false,"isInProgress":true,"championId":0},
                {"id":5,"actorCellId":1,"type":"pick","completed":false,"isInProgress":false,"championId":0}
            ]]
        });
        let ban = local_action(&session, "ban").unwrap();
        assert_eq!(ban["id"], 4);
        assert_eq!(hovered_champion(&session, ban, true), None);
        assert!(local_action(&session, "pick").is_none());
    }

    #[test]
    fn reads_bench_and_swap_types_without_inventing_a_timer() {
        let session = json!({
            "gameId": 123,
            "localPlayerCellId": 1,
            "benchChampions": [{"championId": 103}, 22, 0],
            "myTeam": [{"cellId": 2, "gameName": "Teammate", "assignedPosition":"jungle"}],
            "trades": [{"cellId": 2, "id": "2", "state": "AVAILABLE"}],
            "positionSwaps": [{"cellId": 2, "id": 3, "state": "RECEIVED"}],
            "pickOrderSwaps": [{"cellId": 2, "id": 4, "state": "BUSY"}],
            "actions":[[{"actorCellId":2,"id":5,"type":"pick","completed":false,"isInProgress":true}]],
            "timer": {"phase": "BAN_PICK", "isInfinite": true, "adjustedTimeLeftInPhase": 4000}
        });
        let state = panel(&session, |id| id.to_string(), display_name);
        assert_eq!(state.game, Some(123));
        assert_eq!(state.bench, [(103, "103".into()), (22, "22".into())]);
        assert!(state.deadline.is_none());
        assert_eq!(state.timer_phase, "pick phase");
        assert!(state.turn.is_empty());
        assert_eq!(state.teammates[0].position, "jungle");
        assert_eq!(state.swaps.len(), 3);
        assert_eq!(state.swaps[0].replies()[0].label(), "Request");
        assert_eq!(state.swaps[1].replies()[1].label(), "Decline");
        assert!(state.swaps[2].replies().is_empty());
    }

    #[test]
    fn automated_pick_prefers_client_hover_and_late_feedback_reports_the_source() {
        use crate::lcu::MockRequest;
        let session = json!({
            "gameId":123,
            "localPlayerCellId":1,
            "actions":[[{"actorCellId":1,"id":5,"type":"pick","completed":false,"isInProgress":true,"championId":103}]],
            "timer":{"phase":"BAN_PICK","adjustedTimeLeftInPhase":2000}
        });
        let mut lcu = Lcu::mocked((0..2).map(|_| MockRequest {
            method: Method::PATCH,
            endpoint: "/lol-champ-select/v1/session/actions/5",
            body: Some(json!({"completed":true,"championId":103})),
            result: Ok(Value::Null),
        }));
        let mut config = Config {
            chosen: [22, 0],
            immediate: [true, false],
            ..Config::default()
        };
        Automation::default()
            .tick(&mut lcu, 1, &session, &config, |_, _| {
                panic!("unexpected late result")
            })
            .unwrap();
        config.immediate = [false; 2];
        config.late = [true, false];
        let mut message = None;
        Automation::default()
            .tick(&mut lcu, 1, &session, &config, |game, outcome| {
                assert_eq!(game, Some(123));
                message = Some(outcome.late_message(&[(103, "Ahri".into())]));
            })
            .unwrap();
        assert_eq!(
            message.as_deref(),
            Some("Lock late: Picked Ahri (from client hover)")
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn scout_marks_hidden_players_without_looking_up_their_puuid() {
        use crate::lcu::MockRequest;
        let mut lcu = Lcu::mocked([MockRequest {
            method: Method::GET,
            endpoint: SESSION,
            body: None,
            result: Ok(json!({"myTeam":[{
                "cellId":2,"nameVisibilityType":"HIDDEN","gameName":"Private","tagLine":"Tag","puuid":"hidden-id"
            }]})),
        }]);
        assert_eq!(
            scout(&mut lcu, 1, &HashMap::new()).unwrap(),
            "Cell 2  ->  hidden"
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn dodge_revalidates_the_game_before_falling_back() {
        use crate::lcu::MockRequest;
        let step = |method, endpoint, result| MockRequest {
            method,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Ok(json!({"gameId":1}))),
            step(Method::POST, DODGE, Err("Client returned HTTP 404".into())),
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Ok(json!({"gameId":2}))),
        ]);
        assert!(run(&mut lcu, 1, Action::Dodge(Some(1)), None, &[]).is_err());
        lcu.assert_mock_complete();
    }

    #[test]
    fn dodge_falls_back_when_a_successful_request_leaves_the_room_open() {
        use crate::lcu::MockRequest;
        let step = |method, endpoint, value| MockRequest {
            method,
            endpoint,
            body: None,
            result: Ok(value),
        };
        let mut lcu = Lcu::mocked([
            step(Method::GET, PHASE, json!("ChampSelect")),
            step(Method::GET, SESSION, json!({"gameId":1})),
            step(Method::POST, DODGE, Value::Null),
            step(Method::GET, PHASE, json!("ChampSelect")),
            step(Method::GET, SESSION, json!({"gameId":1})),
            step(Method::POST, DODGE_FALLBACK, Value::Null),
            step(Method::GET, PHASE, json!("Lobby")),
        ]);
        assert_eq!(
            run(&mut lcu, 1, Action::Dodge(Some(1)), None, &[]).as_deref(),
            Ok("Champ select closed")
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn dodge_tries_legacy_route_when_the_current_session_has_no_assigned_game_id() {
        use crate::lcu::MockRequest;
        for game in [json!({"gameId":0}), json!({})] {
            let step = |method, endpoint, result| MockRequest {
                method,
                endpoint,
                body: None,
                result,
            };
            let mut lcu = Lcu::mocked([
                step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
                step(Method::GET, SESSION, Ok(game.clone())),
                step(Method::POST, DODGE, Err("Client returned HTTP 404".into())),
                step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
                step(Method::GET, SESSION, Ok(game)),
                step(Method::POST, DODGE_FALLBACK, Ok(Value::Null)),
                step(Method::GET, PHASE, Ok(json!("Lobby"))),
            ]);
            assert_eq!(
                run(&mut lcu, 1, Action::Dodge(None), None, &[]).as_deref(),
                Ok("Champ select closed")
            );
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn unidentified_dodge_stops_after_both_routes_are_refused() {
        use crate::lcu::MockRequest;
        let step = |method, endpoint, result| MockRequest {
            method,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Ok(json!({"gameId":0}))),
            step(Method::POST, DODGE, Err("Client returned HTTP 404".into())),
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Ok(json!({"gameId":0}))),
            step(
                Method::POST,
                DODGE_FALLBACK,
                Err("Client returned HTTP 500".into()),
            ),
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
        ]);
        assert_eq!(
            run(&mut lcu, 1, Action::Dodge(Some(0)), None, &[]).unwrap_err(),
            "Client returned HTTP 500"
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn unidentified_dodge_never_falls_back_into_a_newly_identified_game() {
        use crate::lcu::MockRequest;
        let step = |method, endpoint, result| MockRequest {
            method,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Ok(json!({"gameId":0}))),
            step(Method::POST, DODGE, Err("Client returned HTTP 404".into())),
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Ok(json!({"gameId":99}))),
        ]);
        assert_eq!(
            run(&mut lcu, 1, Action::Dodge(None), None, &[]).unwrap_err(),
            "Champ select changed while waiting for the dodge"
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn dodge_can_send_once_while_champ_select_details_are_unavailable() {
        use crate::lcu::MockRequest;
        let step = |method, endpoint, result| MockRequest {
            method,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Err("Client returned HTTP 404".into())),
            step(Method::POST, DODGE, Ok(Value::Null)),
            step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            step(Method::GET, SESSION, Err("Client returned HTTP 404".into())),
        ]);
        assert!(run(&mut lcu, 1, Action::Dodge(None), None, &[]).is_err());
        lcu.assert_mock_complete();
    }

    #[test]
    fn dodge_closes_a_verified_custom_lobby_when_both_dodge_routes_are_refused() {
        use crate::lcu::MockRequest;
        let step = |method, endpoint, result| MockRequest {
            method,
            endpoint,
            body: None,
            result,
        };
        let lobby = "/lol-lobby/v2/lobby";
        let phase = || Ok(json!("ChampSelect"));
        let room = || Ok(json!({"gameConfig":{"isCustom":true,"customLobbyName":"private-test"}}));
        let game = || Ok(json!({"gameId":9}));
        let refused = || Err("Client returned HTTP 404".into());
        let mut lcu = Lcu::mocked([
            step(Method::GET, PHASE, phase()),
            step(Method::GET, SESSION, game()),
            step(Method::POST, DODGE, refused()),
            step(Method::GET, PHASE, phase()),
            step(Method::GET, SESSION, game()),
            step(Method::POST, DODGE_FALLBACK, refused()),
            step(Method::GET, PHASE, phase()),
            step(Method::GET, SESSION, game()),
            step(Method::GET, lobby, room()),
            step(Method::GET, PHASE, phase()),
            step(Method::GET, SESSION, game()),
            step(Method::GET, lobby, room()),
            step(Method::DELETE, lobby, Ok(Value::Null)),
            step(Method::GET, lobby, refused()),
            step(Method::GET, PHASE, Ok(json!("None"))),
        ]);
        assert_eq!(
            run(&mut lcu, 1, Action::Dodge(Some(9)), None, &[]).as_deref(),
            Ok("Champ select closed")
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn bench_retry_rejects_a_new_champion_select() {
        use crate::lcu::MockRequest;
        let choice = BenchChoice {
            game: Some(1),
            champion: 22,
            started: Instant::now(),
        };
        let mut lcu = Lcu::mocked([MockRequest {
            method: Method::POST,
            endpoint: "/lol-champ-select/v1/session/bench/swap/22",
            body: None,
            result: Err("Client returned HTTP 409".into()),
        }]);
        assert!(
            try_bench(
                &mut lcu,
                1,
                &json!({"gameId":1,"benchChampions":[22]}),
                choice
            )
            .is_none()
        );
        assert!(
            try_bench(
                &mut lcu,
                1,
                &json!({"gameId":2,"benchChampions":[22]}),
                choice
            )
            .is_some()
        );
        lcu.assert_mock_complete();
    }
}
