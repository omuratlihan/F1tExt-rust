use crate::automation::{Feedback, Line, Outcome, Scope, Turn};
use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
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
    pub roster: Option<Arc<Roster>>,
    pub scout_result: String,
    pub active: bool,
    pub phase: String,
    pub bench: Vec<(u64, String)>,
    pub swaps: Vec<Swap>,
    pub teammates: Vec<Teammate>,
    pub bench_enabled: bool,
    pub local_champion: Option<String>,
    pub own_position: String,
    pub enemies: Vec<(u64, String)>,
    pub invalid_enemy: bool,
    pub unavailable: Vec<u64>,
    pub pickable: Option<std::sync::Arc<[u64]>>,
    pub turn: String,
    pub local_actions: [Option<u64>; 2],
    pub timer_phase: String,
    pub timer_sample: Option<TimerSample>,
    pub deadline: Option<Instant>,
    pub champions: std::sync::Arc<[(u64, String)]>,
    pub owned: Option<std::sync::Arc<[(u64, String)]>>,
}

// Capture only identities the current session explicitly exposes. A visible
// name, a cached profile or the same cell number alone cannot identify a draft.
#[derive(PartialEq)]
pub struct Roster {
    game: u64,
    visible: Vec<VisibleMember>,
}

#[derive(PartialEq)]
struct VisibleMember {
    cell: u64,
    puuid: Option<String>,
    summoner: Option<u64>,
    name: Option<String>,
}

impl Roster {
    pub fn from_session(session: &Value) -> Option<Arc<Self>> {
        let game = id(&session["gameId"]).filter(|id| *id > 0)?;
        let mut visible = Vec::new();
        let mut cells = HashSet::new();
        for member in session["myTeam"].as_array()? {
            // A hidden row can contradict a visible one in the same cell.
            let cell = id(&member["cellId"])?;
            if !cells.insert(cell) {
                return None;
            }
            if !identity_visible(member) {
                continue;
            }
            visible.push(VisibleMember {
                cell,
                puuid: visible_puuid(member).map(str::to_owned),
                summoner: id(&member["summonerId"]),
                name: display_name(member),
            });
        }
        visible.sort_by_key(|row| row.cell);
        Some(Arc::new(Self { game, visible }))
    }

    fn checked_session(&self, lcu: &mut Lcu, generation: u64) -> Result<Value> {
        let current = session(lcu, generation)?;
        if Self::from_session(&current).as_deref() != Some(self) {
            return Err("Draft or visible players changed. Review the team again.".into());
        }
        Ok(current)
    }
}

impl Panel {
    pub fn forget_team(&mut self) {
        self.roster = None;
        self.scout_result.clear();
        for member in &mut self.teammates {
            member.name = format!("Teammate {}", member.cell.saturating_add(1));
        }
    }

    pub fn lookup_roster(&self) -> Option<&Arc<Roster>> {
        self.roster.as_ref().filter(|r| {
            self.phase == "ChampSelect" && self.game == Some(r.game) && !r.visible.is_empty()
        })
    }

    pub fn retain_scout_from(&mut self, previous: &Self) {
        if self.lookup_roster().is_some() && self.lookup_roster() == previous.lookup_roster() {
            self.scout_result.clone_from(&previous.scout_result);
        } else {
            self.scout_result.clear();
        }
    }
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
    let mut enemies = Vec::new();
    let mut invalid_enemy = false;
    let mut cells = HashMap::new();
    for member in list(&session["theirTeam"]).iter().filter(|member| {
        id(&member["cellId"]).is_some_and(|cell| locked_cells.contains(&cell))
            || session["timer"]["phase"] == "FINALIZATION"
    }) {
        let value = &member["championId"];
        let champion = id(value).filter(|&n| {
            n > 0
                && value
                    .as_str()
                    .is_none_or(|s| s.bytes().all(|b| b.is_ascii_digit()))
        });
        if let Some(cell) = id(&member["cellId"])
            && cells
                .insert(cell, champion)
                .is_some_and(|old| old != champion)
        {
            // Contradictory locked picks cannot identify a safe selection.
            invalid_enemy = true;
            enemies.clear();
            break;
        }
        let Some(champion) = champion else {
            invalid_enemy = true;
            continue;
        };
        if !enemies.iter().any(|(other, _)| *other == champion) {
            enemies.push((champion, name(champion)));
        }
    }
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
    let roster = Roster::from_session(session);
    let teammates: Vec<_> = team
        .iter()
        .filter_map(|member| {
            let cell = id(&member["cellId"]).filter(|cell| Some(*cell) != local)?;
            let display = roster
                .as_ref()
                .and_then(|_| player_name(member))
                .unwrap_or_else(|| format!("Teammate {}", cell.saturating_add(1)));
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
        roster,
        scout_result: String::new(),
        active: true,
        phase: "ChampSelect".into(),
        bench_enabled: session["benchEnabled"] == true || !bench.is_empty(),
        bench,
        swaps,
        teammates,
        local_champion,
        own_position,
        enemies,
        invalid_enemy,
        unavailable,
        pickable: None,
        turn: turn.into(),
        local_actions: ["pick", "ban"]
            .map(|kind| local_action(session, kind).and_then(|a| id(&a["id"]))),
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
    if selected != RANDOM_PICK {
        return Ok(selected);
    }
    let pickable = lcu.get(generation, "/lol-champ-select/v1/pickable-champion-ids")?;
    random_candidate(session, &pickable)
}

fn random_candidate(session: &Value, pickable: &Value) -> Result<u64> {
    use std::{collections::hash_map::RandomState, hash::BuildHasher};
    let unavailable = unavailable_champions(session);
    let candidates: Vec<_> = list(pickable)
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

pub fn try_bench(turn: &mut Turn, session: &Value, choice: BenchChoice) -> Option<String> {
    if id(&session["gameId"]) != choice.game {
        return Some("Champ select changed; bench swap cancelled".into());
    }
    let local = id(&session["localPlayerCellId"]);
    let already_taken = list(&session["myTeam"]).iter().any(|member| {
        local.is_some()
            && id(&member["cellId"]) == local
            && id(&member["championId"]) == Some(choice.champion)
    });
    if already_taken {
        return Some("Bench champion is yours".into());
    }
    if bench(session).any(|id| id == choice.champion) {
        return turn
            .write(
                Method::POST,
                &format!("{SESSION}/bench/swap/{}", choice.champion),
                None,
            )
            .map(|receipt| format!("Bench swap {}", receipt.message()));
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
    deadline: [Option<(u64, u64, Instant)>; 2],
    attempts: HashMap<(usize, u64, u64), Selection>,
    random: Option<RandomPick>,
    swap_seen: HashMap<(SwapKind, u64), Instant>,
    swap_sent: HashMap<(SwapKind, u64), (&'static str, Outcome)>,
    next_write: Option<Instant>,
    chat: ChatAutomation,
}

struct Selection {
    champion: u64,
    from_box: bool,
    late: bool,
    outcome: Outcome,
}

impl Selection {
    fn line(&self, index: usize, action_id: u64) -> Line {
        let label = match (index, self.late) {
            (0, true) => "Lock late",
            (0, false) => "Instalock",
            (_, true) => "Ban late",
            _ => "Auto ban",
        };
        Line {
            label: label.into(),
            action: Some((index, action_id)),
            champion: Some((self.champion, self.from_box)),
            outcome: self.outcome,
        }
    }
}

struct RandomPick {
    key: (usize, u64, u64),
    attempts: u8,
    champion: Option<u64>,
    due: Instant,
}

#[derive(Default)]
struct ChatAutomation {
    conversation: Option<String>,
    recheck: bool,
    retired: std::collections::VecDeque<String>,
    started: Option<Instant>,
    discovery_due: Option<Instant>,
    next: Option<Instant>,
    side: Option<Outcome>,
    // Each explicitly configured ordinal owns one receipt, including unknowns.
    messages: Vec<Outcome>,
}

impl ChatAutomation {
    fn tick(&mut self, session: &Value, config: &Config, turn: &mut Turn, feedback: &mut Feedback) {
        let count = config.message_count.clamp(1, 10) as usize;
        let chat = !config.message.trim().is_empty();
        if config.side_notification
            && let Some(status) = self.side
        {
            feedback.show("Side notice", status);
        }
        if chat {
            for (index, &outcome) in self.messages.iter().enumerate() {
                if outcome != Outcome::Acknowledged || index + 1 == self.messages.len() {
                    feedback.show(format!("Chat #{}", index + 1), outcome);
                }
            }
        }
        if (!config.side_notification || self.side.is_some())
            && (!chat || self.messages.len() >= count)
        {
            return;
        }
        let now = turn.now;
        if self.conversation.is_none() || self.recheck {
            let began = *self.started.get_or_insert(now);
            if now.duration_since(began) > Duration::from_secs(10) {
                feedback.show("Draft chat", Outcome::NotSent("conversation unavailable"));
                return;
            }
            feedback.show("Draft chat", Outcome::Waiting);
            if !turn.used && self.discovery_due.is_none_or(|due| now >= due) {
                turn.used = true;
                self.discovery_due = Some(now + Duration::from_millis(750));
                let found = turn
                    .client
                    .conversation()
                    .filter(|cid| !self.retired.contains(cid));
                if let Some(room) = found
                    && self.conversation.as_ref().is_none_or(|cid| *cid == room)
                {
                    self.conversation = Some(room);
                    self.recheck = false;
                    let due =
                        now + Duration::from_millis(config.message_delay.clamp(0, 10000) as u64);
                    self.next = Some(self.next.map_or(due, |old| old.max(due)));
                }
            }
            // Discovery can block. Re-read the draft before using the conversation.
            return;
        }
        if turn.used {
            return;
        }
        let cid = self.conversation.as_deref().unwrap();
        let mut url = reqwest::Url::parse("https://localhost/lol-chat/v1/conversations")
            .expect("constant chat URL");
        url.path_segments_mut()
            .expect("hierarchical URL")
            .extend([cid, "messages"]);
        if config.side_notification && self.side.is_none() {
            let local = id(&session["localPlayerCellId"]);
            let team = list(&session["myTeam"])
                .iter()
                .find(|row| local.is_some() && id(&row["cellId"]) == local)
                .and_then(|row| id(&row["team"]));
            let side = match team {
                Some(1 | 100) => Some("Blue"),
                Some(2 | 200) => Some("Red"),
                _ => None,
            };
            if let Some(side) = side {
                self.side = turn.write(
                    Method::POST,
                    url.path(),
                    Some(&json!({
                        "type":"celebration","body":format!("You are on the {side} Side")
                    })),
                );
                if let Some(outcome) = self.side {
                    feedback.show("Side notice", outcome);
                }
                return;
            }
            feedback.show("Side notice", Outcome::NotSent("side unavailable"));
        }
        if chat
            && self.messages.len() < count
            && self.next.is_some_and(|time| now >= time)
            && let Some(receipt) = turn.write(
                Method::POST,
                url.path(),
                Some(&json!({"type":"chat","body":config.message})),
            )
        {
            self.messages.push(receipt);
            feedback.show(format!("Chat #{}", self.messages.len()), receipt);
            self.next =
                Some(now + Duration::from_millis(config.message_interval.clamp(250, 4000) as u64));
        }
    }
}

impl Automation {
    // Only previously observed room IDs survive a session change. Never reuse
    // a stale participant list as the destination of a different draft.
    pub fn reset_session(&mut self) {
        let mut retired = std::mem::take(&mut self.chat.retired);
        if let Some(cid) = self.chat.conversation.take() {
            retired.push_front(cid);
            retired.truncate(8);
        }
        *self = Self::default();
        self.chat.retired = retired;
    }

    pub fn leave(&mut self) {
        // Even before the first positive game ID, a phase bounce alone is
        // insufficient to replay a local action. Only discard unsent work.
        self.deadline = Default::default();
        self.random = None;
        self.swap_seen.clear();
        self.chat.recheck = self.chat.conversation.is_some();
        self.chat.started = None;
    }

    pub fn reconnect(&mut self) {
        // A returning player may still be in the same draft. Preserve the
        // dispatch guard without attributing an old reply to this session.
        self.leave();
        let blocked = Outcome::NotSent("already attempted before reconnect");
        for selection in self.attempts.values_mut() {
            selection.outcome = blocked;
        }
        for (_, receipt) in self.swap_sent.values_mut() {
            *receipt = blocked;
        }
        self.chat.messages.fill(blocked);
        if self.chat.side.is_some() {
            self.chat.side = Some(blocked);
        }
    }

    pub fn configure(&mut self, old: &Config, next: &Config, now: Instant) {
        if old.swap_mode != next.swap_mode || old.swap_delay != next.swap_delay {
            self.swap_seen.clear();
        }
        for i in 0..2 {
            if old.immediate[i] != next.immediate[i]
                || old.late[i] != next.late[i]
                || old.chosen[i] != next.chosen[i]
            {
                self.deadline[i] = None;
                if self.random.as_ref().is_some_and(|r| r.key.0 == i) {
                    self.random = None;
                }
            }
        }
        if old.message != next.message
            || old.message_delay != next.message_delay
            || old.message_interval != next.message_interval
            || old.side_notification != next.side_notification
        {
            self.chat.started = None;
            let delay = next.message_delay.clamp(0, 10000);
            let interval = if self.chat.messages.is_empty() {
                0
            } else {
                next.message_interval.clamp(250, 4000)
            };
            let due = now + Duration::from_millis(delay.max(interval) as u64);
            if self.chat.conversation.is_some() {
                if next.message.trim().is_empty() && !next.side_notification {
                    self.chat.recheck = true;
                }
                self.chat.next = Some(self.chat.next.map_or(due, |old| old.max(due)));
            }
        }
    }

    pub fn owns(&self, session: &Value) -> bool {
        id(&session["localPlayerCellId"]).is_some()
            && (self.game.is_none() || id(&session["gameId"]).is_some_and(|g| g != 0))
    }

    pub fn tick(
        &mut self,
        session: &Value,
        config: &Config,
        turn: &mut Turn,
        feedback: &mut Feedback,
    ) {
        if !self.owns(session) {
            feedback.problem = Some("Draft identity unavailable. Automation paused.");
            return;
        }
        // A temporarily missing game ID is not evidence of a new draft.
        if let Some(game) = id(&session["gameId"]).filter(|id| *id != 0) {
            if self.game.is_some_and(|old| old != game) {
                self.reset_session();
            }
            self.game = Some(game);
        }
        feedback.scope = Scope::Draft(self.game);
        let now = turn.now;
        let cooling = self.next_write.is_some_and(|due| now < due);
        turn.used |= cooling;
        let busy = turn.used;
        for (index, kind) in ["pick", "ban"].into_iter().enumerate() {
            self.selection(session, config, index, kind, turn, feedback);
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
                        feedback.show(kind.label(), Outcome::NotSent("missing swap ID"));
                        continue;
                    };
                    let key = (kind, swap);
                    current.insert(key);
                    let seen = *self.swap_seen.entry(key).or_insert(now);
                    if !self.swap_sent.contains_key(&key)
                        && now.duration_since(seen)
                            >= Duration::from_millis(config.swap_delay.clamp(0, 10000) as u64)
                        && let Some(receipt) = turn.write(
                            Method::POST,
                            &format!("{SESSION}/{}/{swap}/{verb}", kind.route()),
                            None,
                        )
                    {
                        self.swap_sent.insert(key, (verb, receipt));
                    }
                    if let Some(&(sent, receipt)) = self.swap_sent.get(&key) {
                        feedback.show(format!("{} swap #{swap} {sent}", kind.label()), receipt);
                    }
                }
            }
            self.swap_seen.retain(|key, _| current.contains(key));
        } else {
            self.swap_seen.clear();
        }
        if !busy && turn.used {
            self.next_write = Some(now + Duration::from_millis(600));
        }
        self.chat.tick(session, config, turn, feedback);
    }

    fn selection(
        &mut self,
        session: &Value,
        config: &Config,
        index: usize,
        kind: &str,
        turn: &mut Turn,
        feedback: &mut Feedback,
    ) {
        let late = config.late[index];
        let fallback = config.chosen[index];
        if !late && (!config.immediate[index] || fallback == 0) {
            self.deadline[index] = None;
            return;
        }
        let Some(cell) = id(&session["localPlayerCellId"]) else {
            feedback.show(kind, Outcome::NotSent("player cell unavailable"));
            return;
        };
        let active = local_action(session, kind);
        // Only the latest local action of this kind can own the displayed result.
        let completed = list(&session["actions"]).iter().flat_map(list).rfind(|a| {
            id(&a["actorCellId"]) == Some(cell) && a["type"] == kind && a["completed"] == true
        });
        let Some(action) = active.or(completed) else {
            return;
        };
        let Some(action_id) = id(&action["id"]) else {
            feedback.show(kind, Outcome::NotSent("missing action ID"));
            return;
        };
        let key = (index, cell, action_id);
        if let Some(previous) = self.attempts.get_mut(&key) {
            if action["completed"] == true {
                if id(&action["championId"]) != Some(previous.champion) {
                    return;
                }
                previous.outcome = Outcome::Confirmed;
            }
            feedback.lines.push(previous.line(index, action_id));
            return;
        }
        if active.is_none() {
            return;
        }
        let now = turn.now;
        if late {
            let Some(ms) = timer_remaining(&session["timer"]) else {
                feedback.show(kind, Outcome::NotSent("no finite countdown"));
                return;
            };
            let deadline = &mut self.deadline[index];
            if !deadline.is_some_and(|(old, sample, _)| old == action_id && sample == ms) {
                *deadline = now
                    .checked_add(Duration::from_millis(ms))
                    .map(|time| (action_id, ms, time));
            }
            if !deadline.is_some_and(|(_, _, time)| {
                time.saturating_duration_since(now)
                    <= Duration::from_secs(config.late_seconds.clamp(1, 25) as u64)
            }) {
                return;
            }
        }
        let hover = hovered_champion(session, action, index == 1);
        let mut champion = hover.unwrap_or(fallback);
        if champion == RANDOM_PICK {
            if self.random.as_ref().is_none_or(|r| r.key != key) {
                self.random = Some(RandomPick {
                    key,
                    attempts: 0,
                    champion: None,
                    due: now,
                });
            }
            let random = self.random.as_mut().unwrap();
            if let Some(id) = random
                .champion
                .filter(|id| !unavailable_champions(session).contains(id))
            {
                champion = id;
            } else {
                if random.attempts != 0 {
                    feedback.show(kind, Outcome::NotSent("random choice unavailable"));
                }
                if !turn.used && random.attempts < 3 && now >= random.due {
                    turn.used = true;
                    random.attempts += 1;
                    random.due = now + Duration::from_millis(600);
                    random.champion = turn
                        .client
                        .pickable()
                        .and_then(|v| random_candidate(session, &v).ok());
                }
                return;
            }
        }
        if champion == 0 {
            feedback.show(kind, Outcome::NotSent("hover or select a champion"));
            return;
        }
        if let Some(outcome) = turn.write(
            Method::PATCH,
            &format!("{SESSION}/actions/{action_id}"),
            Some(&json!({"completed":true,"championId":champion})),
        ) {
            let selection = Selection {
                champion,
                from_box: hover.is_none(),
                late,
                outcome,
            };
            feedback.lines.push(selection.line(index, action_id));
            self.attempts.insert(key, selection);
        }
    }
}

pub fn session(lcu: &mut Lcu, generation: u64) -> Result<Value> {
    lcu.get(generation, SESSION)
}

// A roster can carry IDs even when the client conceals the player. Only the
// current draft row can authorize a lookup, including a hit in the name cache.
fn identity_visible(member: &Value) -> bool {
    member["nameVisibilityType"] == "VISIBLE"
}

fn riot_id_fields(member: &Value) -> Option<(&str, &str)> {
    if member.get("nameVisibilityType").is_some() && !identity_visible(member) {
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
    if !identity_visible(member) {
        return None;
    }
    if let Some((name, tag)) = riot_id_fields(member) {
        return Some(format!("{name}#{tag}"));
    }
    ["gameName", "summonerName"]
        .into_iter()
        .find_map(|key| member[key].as_str().filter(|name| !name.is_empty()))
        .map(str::to_owned)
}

fn visible_puuid(member: &Value) -> Option<&str> {
    if !identity_visible(member) {
        return None;
    }
    member["puuid"].as_str().filter(|puuid| {
        puuid.bytes().any(|byte| !matches!(byte, b'0' | b'-'))
            && puuid
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
}

pub fn scout(
    lcu: &mut Lcu,
    generation: u64,
    names: &HashMap<u64, String>,
    roster: &Roster,
) -> Result<String> {
    let session = roster.checked_session(lcu, generation)?;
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
            let reason = if member["nameVisibilityType"] == "HIDDEN" {
                "hidden"
            } else {
                "identity unavailable"
            };
            report.push(format!("{name}  ->  {reason}"));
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
    if !roster.visible.is_empty() {
        roster.checked_session(lcu, generation)?;
    }
    Ok(report.join("\n"))
}

pub const SEARCH_SITES: [&str; 4] = ["OP.GG", "U.GG", "PORO.GG", "Porofessor.gg"];

fn prepare_search(
    lcu: &mut Lcu,
    generation: u64,
    site: usize,
    roster: &Roster,
) -> Result<(reqwest::Url, usize)> {
    let session = roster.checked_session(lcu, generation)?;
    let team = list(&session["myTeam"]);
    let mut ids = Vec::new();
    for member in team {
        if !identity_visible(member) {
            continue;
        }
        let mut profile = Value::Null;
        if riot_id_fields(member).is_none()
            && let Some(id) = id(&member["summonerId"]).filter(|id| *id > 0)
        {
            profile = lcu
                .get(generation, &format!("/lol-summoner/v1/summoners/{id}"))
                .unwrap_or(Value::Null);
        }
        if let Some((name, tag)) = riot_id_fields(member).or_else(|| riot_id_fields(&profile)) {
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
    roster.checked_session(lcu, generation)?;
    Ok((url, ids.len()))
}

pub fn multi_search(
    lcu: &mut Lcu,
    generation: u64,
    site: usize,
    roster: &Roster,
) -> Result<String> {
    let (url, count) = prepare_search(lcu, generation, site, roster)?;
    crate::windows_ops::open_url(&url)?;
    Ok(format!(
        "Opened {} for {count} visible players",
        SEARCH_SITES[site]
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
            if expected != game {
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
        let phase = lcu
            .get(generation, PHASE)
            .map_err(|error| format!("Dodge outcome unknown. Check the current room. {error}"))?;
        if phase != "ChampSelect" {
            return dodge_result(&phase);
        }
        // Only a missing legacy route or an acknowledgement with an
        // observed still-open room can lead to the existing fallback.
        // Timeout, access denial and ambiguous HTTP results never authorize
        // another POST or a private-lobby close.
        if let Err(error) = &result
            && error != "Client returned HTTP 404"
        {
            return Err(error.clone());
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
    fn counter_rejects_ambiguous_locked_cells_and_malformed_champion_ids() {
        for id in [
            json!(0),
            json!("+22"),
            json!("22/51"),
            json!(null),
            json!(22.5),
        ] {
            let draft = panel(
                &json!({"timer":{"phase":"FINALIZATION"},
                "theirTeam":[{"cellId":5,"championId":id}]}),
                |_| unreachable!(),
                |_| None,
            );
            assert!(draft.invalid_enemy && draft.enemies.is_empty());
        }
        let mut session = json!({"timer":{"phase":"FINALIZATION"},"theirTeam":[
            {"cellId":5,"championId":"22"},{"cellId":5,"championId":51}]});
        let read = |s: &Value| panel(s, |_| "same".to_owned(), |_| None);
        let conflict = read(&session);
        assert!(conflict.invalid_enemy && conflict.enemies.is_empty());
        session["theirTeam"][1]["championId"] = json!(null);
        assert!(read(&session).enemies.is_empty());
        session["theirTeam"][1]["championId"] = json!(51);
        session["theirTeam"][1]["cellId"] = json!(6);
        assert_eq!(
            read(&session).enemies,
            [(22, "same".into()), (51, "same".into())]
        );
    }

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
            "myTeam":[{"cellId":1,"puuid":"teammate","nameVisibilityType":"VISIBLE"}]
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
        use crate::automation_fixture::Script;
        let session = json!({
            "gameId":123,"localPlayerCellId":1,
            "actions":[[{"actorCellId":1,"id":5,"type":"pick","completed":false,"isInProgress":true,"championId":103}]],
            "timer":{"phase":"BAN_PICK","adjustedTimeLeftInPhase":2000}
        });
        let mut script = Script::with([Outcome::Acknowledged; 2]);
        for late in [false, true] {
            let config = Config {
                chosen: [22, 0],
                immediate: [!late, false],
                late: [late, false],
                ..Config::default()
            };
            let mut draft = Automation::default();
            let now = Instant::now();
            let mut feedback = Feedback::default();
            for _ in 0..2 {
                feedback = Feedback::default();
                draft.tick(
                    &session,
                    &config,
                    &mut Turn::new(now, &mut script),
                    &mut feedback,
                );
            }
            assert!(matches!(feedback.scope, Scope::Draft(Some(123))));
            assert_eq!(feedback.lines.len(), 1);
            let label = if late { "Lock late" } else { "Instalock" };
            assert_eq!(
                feedback.lines[0].text(&[(103, "Ahri".into())]),
                format!("{label} Ahri (from client hover) - request acknowledged")
            );
        }
        assert_eq!(script.writes.len(), 2);
        for (method, endpoint, body) in script.writes {
            assert_eq!(method, Method::PATCH);
            assert_eq!(endpoint, "/lol-champ-select/v1/session/actions/5");
            assert_eq!(body, Some(json!({"completed":true,"championId":103})));
        }
    }
    #[test]
    fn draft_identity_requires_explicit_visibility_before_cache_scout_or_search() {
        use crate::lcu::MockRequest;
        let mut names = TeammateNames {
            game: Some(44),
            ..Default::default()
        };
        names.entries.insert(
            "fixture".into(),
            CachedName {
                name: Some("Previously visible".into()),
                attempted: Instant::now(),
            },
        );
        let get = |endpoint, value| MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result: Ok(value),
        };
        for visibility in [
            None,
            Some(Value::Null),
            Some(json!(true)),
            Some(json!("hidden")),
            Some(json!("HIDDEN")),
            Some(json!("FUTURE")),
        ] {
            let mut row = json!({"cellId":1,"puuid":"fixture","summonerId":15});
            let reason = if visibility.as_ref().is_some_and(|value| value == "HIDDEN") {
                "hidden"
            } else {
                "identity unavailable"
            };
            if let Some(value) = visibility {
                row["nameVisibilityType"] = value;
            }
            let mut session = json!({"gameId":44,"localPlayerCellId":0,"myTeam":[row]});
            let read_session = get(SESSION, session.clone());
            session["myTeam"][0]["gameName"] = json!("Synthetic");
            session["myTeam"][0]["tagLine"] = json!("TEST");
            let mut lcu = Lcu::mocked([
                get(PHASE, json!("ChampSelect")),
                read_session,
                get(SESSION, session.clone()),
                get(SESSION, session),
            ]);
            let panel = read(&mut lcu, 1, |id| id.to_string(), &mut names).unwrap();
            assert_eq!(panel.teammates[0].name, "Teammate 2");
            assert!(panel.lookup_roster().is_none());
            let roster = panel.roster.unwrap();
            assert_eq!(
                scout(&mut lcu, 1, &HashMap::new(), &roster).unwrap(),
                format!("Cell 1  ->  {reason}")
            );
            assert_eq!(
                prepare_search(&mut lcu, 1, 0, &roster).unwrap_err(),
                "No visible Riot IDs to search"
            );
            lcu.assert_mock_complete();
        }
        let visible =
            json!({"gameName":"Synthetic","tagLine":"TEST","nameVisibilityType":"VISIBLE"});
        assert_eq!(display_name(&visible).as_deref(), Some("Synthetic#TEST"));
    }

    #[test]
    fn ambiguous_cells_and_unidentified_games_never_resolve_player_names() {
        let visible = json!({"cellId":1,"nameVisibilityType":"VISIBLE","puuid":"fixture"});
        let hidden = json!({"cellId":"1","nameVisibilityType":"HIDDEN"});
        for session in [
            json!({"gameId":44,"myTeam":[visible,hidden]}),
            json!({"gameId":44,"myTeam":[hidden,visible]}),
            json!({"gameId":44,"myTeam":[visible,visible]}),
            json!({"gameId":0,"myTeam":[visible]}),
            json!({"myTeam":[visible]}),
        ] {
            let view = panel(
                &session,
                |_| String::new(),
                |_| panic!("unexpected identity lookup"),
            );
            assert!(view.roster.is_none());
            assert!(!view.teammates.is_empty());
            assert!(view.teammates.iter().all(|row| row.name == "Teammate 2"));
        }
    }

    #[test]
    fn failed_phase_read_forgets_names_once_even_when_roster_is_missing() {
        use crate::lcu::MockRequest;
        for has_game in [true, false] {
            let session = json!({"gameId":44,"myTeam":[
                {"cellId":1,"nameVisibilityType":"VISIBLE","gameName":"Example"}
            ]});
            let mut stats = crate::stats::Service::default();
            stats.reset(1, true);
            stats.model.draft = panel(&session, |_| String::new(), display_name);
            stats.model.draft.champions = Arc::from([(1, "Example champion".into())]);
            if !has_game {
                stats.model.draft.game = None;
                stats.model.draft.roster = None;
            }
            let mut lcu = Lcu::mocked([0, 1].map(|_| MockRequest {
                method: Method::GET,
                endpoint: PHASE,
                body: None,
                result: Err("Unavailable".into()),
            }));
            let next = stats.refresh_draft(&mut lcu).unwrap();
            assert!(next.lookup_roster().is_none());
            assert_eq!(next.teammates[0].name, "Teammate 2");
            assert!(stats.refresh_draft(&mut lcu).is_none());
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn scout_and_search_recheck_the_same_visible_roster_before_returning() {
        use crate::lcu::MockRequest;
        let session = json!({"gameId":44,"myTeam":[
            {"cellId":1,"nameVisibilityType":"VISIBLE","gameName":"Example","tagLine":"TEST","puuid":"fixture"},
            {"cellId":2,"nameVisibilityType":"HIDDEN","gameName":"Hidden","tagLine":"TEST","puuid":"other"}
        ]});
        let roster = Roster::from_session(&session).unwrap();
        let get = |endpoint, payload| MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result: Ok(payload),
        };
        for changed in [false, true] {
            let mut last = session.clone();
            if changed {
                last["myTeam"][0]["nameVisibilityType"] = json!("HIDDEN");
            }
            let mut lcu = Lcu::mocked([
                get(SESSION, session.clone()),
                MockRequest {
                    method: Method::POST,
                    endpoint: "/lol-champion-mastery/v1/fixture/champion-mastery/top?limit=3",
                    body: Some(json!({})),
                    result: Ok(json!([])),
                },
                get(SESSION, last.clone()),
                get(SESSION, session.clone()),
                get("/riotclient/region-locale", json!({"webRegion":"test"})),
                get(SESSION, last),
            ]);
            let report = scout(&mut lcu, 1, &HashMap::new(), &roster);
            let search = prepare_search(&mut lcu, 1, 0, &roster);
            if changed {
                assert!(report.unwrap_err().contains("visible players changed"));
                assert!(search.unwrap_err().contains("visible players changed"));
            } else {
                assert_eq!(
                    report.unwrap(),
                    "Example#TEST  ->  No mastery data\nCell 2  ->  hidden"
                );
                let (url, count) = search.unwrap();
                assert_eq!(count, 1);
                assert_eq!(
                    url.as_str(),
                    "https://op.gg/multisearch/TEST?summoners=Example%23TEST"
                );
            }
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn a_changed_draft_cannot_retain_or_restore_a_scout_report() {
        let session = json!({"gameId":44,"localPlayerCellId":0,"myTeam":[
            {"cellId":1,"nameVisibilityType":"VISIBLE","gameName":"Example","tagLine":"TEST","puuid":"fixture"}
        ]});
        let make = |s: &Value| panel(s, |_| String::new(), display_name);
        let mut previous = crate::fixture();
        previous.draft = make(&session);
        previous.draft.scout_result = "Example#TEST".into();
        let mut stable = make(&session);
        stable.retain_scout_from(&previous.draft);
        assert_eq!(stable.scout_result, "Example#TEST");
        for scenario in [
            "hidden",
            "different player",
            "different game",
            "missing game",
            "ended",
        ] {
            let mut next = session.clone();
            match scenario {
                "hidden" => next["myTeam"][0]["nameVisibilityType"] = json!("HIDDEN"),
                "different player" => next["myTeam"][0]["puuid"] = json!("new"),
                "different game" => next["gameId"] = json!(45),
                "missing game" => next["gameId"] = Value::Null,
                _ => {}
            }
            let mut current = previous.clone();
            current.draft = if scenario == "ended" {
                Panel::default()
            } else {
                make(&next)
            };
            current.draft.retain_scout_from(&previous.draft);
            assert!(current.draft.scout_result.is_empty());
            let mut delayed = previous.clone();
            delayed.guard_scout_result(&current);
            assert!(delayed.draft == current.draft);
            let mut service = crate::stats::Service::default();
            service.model = current;
            let mut lcu = Lcu::mocked([]);
            let old = previous.draft.lookup_roster().unwrap().clone();
            for job in [
                crate::stats::Job::Scout(old.clone()),
                crate::stats::Job::MultiSearch(0, old),
            ] {
                assert!(
                    service
                        .run(&mut lcu, job)
                        .unwrap_err()
                        .contains("visible players changed")
                );
            }
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn a_restricted_profile_cannot_supply_a_missing_visible_name() {
        use crate::lcu::MockRequest;
        let profile =
            json!({"gameName":"Synthetic", "tagLine":"TEST", "nameVisibilityType":"HIDDEN"});
        let mut client = Lcu::mocked([MockRequest {
            method: Method::GET,
            endpoint: "/lol-summoner/v1/summoners-by-puuid-cached/fixture",
            body: None,
            result: Ok(profile.clone()),
        }]);
        assert!(crate::game::resolve_name(&mut client, 1, "fixture").is_none());
        assert!(riot_id_fields(&profile).is_none());
        client.assert_mock_complete();
    }

    #[test]
    fn scout_marks_hidden_players_without_looking_up_their_puuid() {
        use crate::lcu::MockRequest;
        let session = json!({"gameId":44,"myTeam":[{
            "cellId":2,"nameVisibilityType":"HIDDEN","gameName":"Private","tagLine":"Tag","puuid":"hidden-id"
        }]});
        let roster = Roster::from_session(&session).unwrap();
        let mut lcu = Lcu::mocked([MockRequest {
            method: Method::GET,
            endpoint: SESSION,
            body: None,
            result: Ok(session),
        }]);
        assert_eq!(
            scout(&mut lcu, 1, &HashMap::new(), &roster).unwrap(),
            "Cell 2  ->  hidden"
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn dodge_does_not_replay_an_ambiguous_or_denied_write() {
        use crate::lcu::MockRequest;
        for error in [
            "Client request timed out",
            "outcome unknown (HTTP 500)",
            "access rejected (HTTP 403)",
            "Invalid client response",
        ] {
            let step = |method, endpoint, result| MockRequest {
                method,
                endpoint,
                body: None,
                result,
            };
            let mut lcu = Lcu::mocked([
                step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
                step(Method::GET, SESSION, Ok(json!({"gameId": 12}))),
                step(Method::POST, DODGE, Err(error.into())),
                step(Method::GET, PHASE, Ok(json!("ChampSelect"))),
            ]);
            assert_eq!(
                run(&mut lcu, 1, Action::Dodge(Some(12)), None, &[]).unwrap_err(),
                error
            );
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn unidentified_confirmation_cannot_dodge_a_newly_identified_game() {
        use crate::lcu::MockRequest;
        for confirmed in [None, Some(0)] {
            let step = |endpoint, value| MockRequest {
                method: Method::GET,
                endpoint,
                body: None,
                result: Ok(value),
            };
            let mut lcu = Lcu::mocked([
                step(PHASE, json!("ChampSelect")),
                step(SESSION, json!({"gameId": 73})),
            ]);
            assert!(
                run(&mut lcu, 1, Action::Dodge(confirmed), None, &[])
                    .unwrap_err()
                    .contains("changed")
            );
            lcu.assert_mock_complete();
        }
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
        let now = Instant::now();
        let choice = BenchChoice {
            game: Some(1),
            champion: 22,
            started: now,
        };
        let mut client = crate::automation_fixture::Script::with([Outcome::http(409)]);
        let status = try_bench(
            &mut Turn::new(now, &mut client),
            &json!({"gameId":1,"benchChampions":[22]}),
            choice,
        );
        assert_eq!(
            status.as_deref(),
            Some("Bench swap outcome unknown (HTTP 409)")
        );
        let next = try_bench(
            &mut Turn::new(now, &mut client),
            &json!({"gameId":2,"benchChampions":[22]}),
            choice,
        );
        assert_eq!(
            next.as_deref(),
            Some("Champ select changed; bench swap cancelled")
        );
        assert_eq!(
            client.writes,
            [(
                Method::POST,
                "/lol-champ-select/v1/session/bench/swap/22".into(),
                None
            )]
        );
    }
}
