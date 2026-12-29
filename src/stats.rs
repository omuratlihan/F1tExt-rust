pub mod presentation;
pub mod worker;

use crate::lcu::{Lcu, Result};
use crate::private_room::{Room, RoomMode};
use chrono::{Local, TimeZone};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const HISTORY: &str =
    "/lol-match-history/v1/products/lol/current-summoner/matches?begIndex=0&endIndex=19";
const FRIENDS: &str = "/lol-chat/v1/friends";
const RANKED: &str = "/lol-ranked/v1/current-ranked-stats";
const MASTERY: &str = "/lol-champion-mastery/v1/local-player/champion-mastery";
const RESTRICTIONS: [(&str, &str); 3] = [
    (
        "Restrictions",
        "/lol-summoner-profiles/v1/get-restriction-view",
    ),
    ("Reform cards", "/lol-player-behavior/v3/reform-cards"),
    (
        "Credibility warnings",
        "/lol-player-behavior/v1/credibility-behavior-warnings",
    ),
];

#[derive(Clone, Default)]
pub struct Match {
    pub id: u64,
    pub champion: String,
    pub queue: String,
    pub time: String,
    pub duration_seconds: u64,
    pub date: String,
    pub won: bool,
    pub kills: u64,
    pub deaths: u64,
    pub assists: u64,
}
impl Match {
    pub fn cs_per_minute(&self, cs: u64) -> Option<f64> {
        (self.duration_seconds != 0).then(|| cs as f64 * 60. / self.duration_seconds as f64)
    }
}
#[derive(Clone, Default)]
pub struct Person {
    pub name: String,
    pub puuid: String,
    pub friend: bool,
}
#[derive(Clone, Default)]
pub struct Participant {
    pub lane: &'static str,
    ranks: Option<MatchRanks>,
    pub person: Person,
    pub champion: String,
    pub team: u64,
    pub kda: String,
    pub won: bool,
    pub kills: u64,
    pub deaths: u64,
    pub assists: u64,
    pub damage: u64,
    pub cs: u64,
    pub gold: u64,
    pub vision: u64,
    pub level: u64,
}
impl Participant {
    pub fn rank_labels(&self) -> (&str, &str) {
        self.ranks
            .as_ref()
            .map_or(("-", "-"), |ranks| (&ranks.solo, &ranks.flex))
    }

    pub fn match_rank(&self, game: &Match) -> &str {
        let (solo, flex) = self.rank_labels();
        if game.queue == "Flex" { flex } else { solo }
    }
}

#[derive(Clone)]
struct MatchRanks {
    solo: String,
    flex: String,
}
impl MatchRanks {
    fn from_payload(payload: &Value) -> Self {
        let queues = &payload["queueMap"];
        Self {
            solo: tier_label(&queues["RANKED_SOLO_5x5"]),
            flex: tier_label(&queues["RANKED_FLEX_SR"]),
        }
    }
}

struct CachedMatch {
    rows: Vec<Participant>,
    enriched: bool,
}
#[derive(Clone, Default)]
pub struct Summary {
    pub champion: String,
    pub games: u64,
    pub wins: u64,
    pub kills: u64,
    pub deaths: u64,
    pub assists: u64,
}

type SharedMatches = (String, Vec<(usize, Match, Participant)>, usize);

#[derive(Clone, Default)]
pub struct Model {
    pub(crate) inspected_id: u64,
    pub inspected_json: std::sync::Arc<str>,
    pub inspected_notice: &'static str,
    pub builds: crate::builds::Lists,
    pub controls: crate::controls::Panel,
    pub game: crate::game::Panel,
    pub draft: crate::champ_select::Panel,
    pub reports: crate::reports::Model,
    pub generation: u64,
    pub binding: crate::lcu::Binding,
    pub connected: bool,
    pub player: Person,
    pub matches: Vec<Match>,
    pub people: Vec<Person>,
    pub ranks: Vec<String>,
    pub restrictions: Vec<String>,
    pub mastery: Vec<(String, u64, u64, u64)>,
    pub mastery_loaded: bool,
    pub detail: Option<(Match, Vec<Participant>)>,
    pub shared: Option<SharedMatches>,
    pub inspected: Option<(Person, Vec<String>)>,
}

impl Model {
    pub fn identified(&self) -> bool {
        self.connected && !self.player.puuid.trim().is_empty()
    }

    // A full snapshot can also carry Scout text. Never restore an older
    // roster over an intervening visibility change just to show a result.
    pub fn guard_scout_result(&mut self, current: &Self) {
        if self.draft.scout_result.is_empty() {
            return;
        }
        if !self.identified()
            || self.generation != current.generation
            || self.player.puuid != current.player.puuid
        {
            self.draft.forget_team();
        } else if self.draft.lookup_roster().is_none()
            || self.draft.lookup_roster() != current.draft.lookup_roster()
        {
            self.draft.clone_from(&current.draft);
        }
    }
}

pub enum Job {
    Reports(crate::reports::Action),
    CounterPickable(Option<u64>, u64, u64),
    InspectById(bool, String),
    Social(Social),
    Builds(crate::builds::Action),
    Control(crate::controls::Action),
    CreateRoom(RoomMode),
    LoadBots,
    AddBot(crate::private_room::AddBot),
    Game(crate::game::Action),
    Draft(crate::champ_select::Action),
    Scout(std::sync::Arc<crate::champ_select::Roster>),
    MultiSearch(usize, std::sync::Arc<crate::champ_select::Roster>),
    History,
    People,
    Rank,
    Restrictions,
    Mastery,
    Detail(u64),
    Shared(Person),
    Inspect(Option<String>),
    InspectRank,
}
pub enum Social {
    Lobby,
    Friend,
    Block,
}
impl Job {
    pub fn allowed_for(&self, model: &Model) -> bool {
        use crate::controls::Action;
        model.identified()
            || matches!(
                self,
                Self::Control(Action::LaunchLegacy | Action::Cleanup(_))
            )
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Reports(_) => "Updating report review...",
            Self::CounterPickable(..) => "Checking available champions...",
            Self::InspectById(..) => "Looking up player...",
            Self::Social(_) => "Waiting for client...",
            Self::Builds(_) => "Updating build lists...",
            Self::Control(_) => "Waiting for client...",
            Self::CreateRoom(_) => "Creating private room...",
            Self::LoadBots => "Loading available bots...",
            Self::AddBot(..) => "Adding bot...",
            Self::Game(_) => "Waiting for lobby...",
            Self::Draft(crate::champ_select::Action::Dodge(_)) => "Dodging...",
            Self::Draft(_) => "Waiting for champ select...",
            Self::Scout(_) => "Reading teammate mastery...",
            Self::MultiSearch(..) => "Preparing search...",
            Self::History => "Loading match history...",
            Self::People => "Loading players...",
            Self::Rank => "Loading ranked stats...",
            Self::Restrictions => "Loading restrictions...",
            Self::Mastery => "Loading mastery...",
            Self::Detail(_) => "Loading match details...",
            Self::Shared(_) => "Finding shared matches...",
            Self::Inspect(_) => "Looking up player...",
            Self::InspectRank => "Loading player rank...",
        }
    }
}

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn tier_label(queue: &Value) -> String {
    let tier = string(&queue["tier"]);
    if tier.is_empty() || tier == "NONE" {
        return "Unranked".into();
    }
    let mut chars = tier.chars();
    let mut label: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    label.push_str(&chars.as_str().to_lowercase());
    let division = string(&queue["division"]);
    if !division.is_empty() && division != "NA" {
        label.push(' ');
        label.push_str(division);
    }
    label
}
fn rank_lines(response: &Value) -> Result<Vec<String>> {
    let rows = response["queues"]
        .as_array()
        .ok_or("No ranked queues returned")?;
    let lines: Vec<_> = rows
        .iter()
        .filter_map(|v| {
            let raw = string(&v["queueType"]);
            if raw.is_empty() {
                return None;
            }
            let queue = match raw {
                "RANKED_SOLO_5x5" => "Solo/Duo",
                "RANKED_FLEX_SR" => "Flex",
                "RANKED_TFT" => "TFT",
                "RANKED_TFT_DOUBLE_UP" => "TFT Duo",
                "RANKED_TFT_TURBO" => "TFT Turbo",
                _ => raw,
            };
            let tier = string(&v["tier"]);
            let mut line = format!("{queue}: {}", tier_label(v));
            if !tier.is_empty() && tier != "NONE" {
                line.push_str(&format!(
                    " {} LP",
                    v["leaguePoints"].as_i64().unwrap_or_default()
                ));
            }
            let (wins, losses) = (number(&v["wins"]), number(&v["losses"]));
            if let Some(games) = std::num::NonZeroU64::new(wins + losses) {
                line.push_str(&format!("  {wins}W {losses}L  {}%", wins * 100 / games));
            }
            if v["isProvisional"].as_bool() == Some(true) {
                line.push_str("  provisional");
            }
            Some(line)
        })
        .collect();
    if lines.is_empty() {
        Err("No ranked queues returned".into())
    } else {
        Ok(lines)
    }
}
fn restriction(value: &Value) -> String {
    if value.is_null() || value.as_object().is_some_and(|v| v.is_empty()) {
        return "none".into();
    }
    if let Some(map) = value.as_object().filter(|m| m.len() == 1) {
        for key in ["restrictions", "warnings", "cards", "punishments"] {
            if let Some(rows) = map.get(key).and_then(Value::as_array) {
                return if rows.is_empty() {
                    "none".into()
                } else {
                    format!("{} active", rows.len())
                };
            }
        }
    }
    if let Some(rows) = value.as_array() {
        if rows.is_empty() {
            return "none".into();
        }
        let mut out = format!(
            "{} {}",
            rows.len(),
            if rows.len() == 1 { "entry" } else { "entries" }
        );
        for row in rows {
            if let Some(reason) = ["punishmentReason", "reason", "type"]
                .into_iter()
                .find_map(|key| row[key].as_str().filter(|s| !s.is_empty()))
            {
                out.push_str("\n    - ");
                out.push_str(reason);
            }
        }
        return out;
    }
    for key in [
        "restrictedGames",
        "gamesRemaining",
        "remainingGames",
        "numGames",
    ] {
        if let Some(count) = value[key].as_i64() {
            return if count > 0 {
                format!("{count} games remaining")
            } else {
                "none".into()
            };
        }
    }
    let raw = value.to_string();
    if raw.chars().count() > 200 {
        raw.chars().take(200).chain("...".chars()).collect()
    } else {
        raw
    }
}

fn encoded(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn person(v: &Value) -> Person {
    let (name, tag) = (string(&v["gameName"]), string(&v["tagLine"]));
    let name = if !name.is_empty() && !tag.is_empty() {
        format!("{name}#{tag}")
    } else if !name.is_empty() {
        name.to_string()
    } else {
        string(&v["summonerName"]).to_string()
    };
    Person {
        name,
        puuid: string(&v["puuid"]).to_string(),
        friend: false,
    }
}

pub fn summary(rows: &[Match]) -> Vec<Summary> {
    let mut groups = HashMap::new();
    for m in rows {
        let s = groups.entry(&m.champion).or_insert_with(|| Summary {
            champion: m.champion.clone(),
            ..Default::default()
        });
        s.games += 1;
        s.wins += u64::from(m.won);
        s.kills += m.kills;
        s.deaths += m.deaths;
        s.assists += m.assists;
    }
    let mut out: Vec<_> = groups.into_values().collect();
    out.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then_with(|| (b.wins * a.games).cmp(&(a.wins * b.games)))
            .then_with(|| a.champion.cmp(&b.champion))
    });
    out
}
fn queue(id: u64) -> String {
    match id {
        400 => "Draft",
        420 => "Solo/Duo",
        430 => "Blind",
        440 => "Flex",
        450 => "ARAM",
        490 => "Quickplay",
        700 => "Clash",
        870 => "Intro bots",
        880 => "Beginner bots",
        890 => "Intermediate bots",
        900 => "ARURF",
        1090 => "TFT",
        1100 => "TFT Ranked",
        1130 => "TFT Hyper Roll",
        1160 => "TFT Double Up",
        1300 => "Nexus Blitz",
        1400 => "Spellbook",
        1700 => "Arena",
        _ => return format!("Queue {id}"),
    }
    .into()
}
fn matches(v: &Value, names: &HashMap<u64, String>) -> Result<Vec<Match>> {
    let games = v["games"]["games"]
        .as_array()
        .ok_or("Invalid match history")?;
    let mut seen = HashSet::new();
    let rows: Vec<_> = games
        .iter()
        .take(20)
        .filter_map(|v| {
            let id = v["gameId"].as_u64()?;
            let p = list(&v["participants"]).first()?;
            if id == 0 || !p.is_object() || !seen.insert(id) {
                return None;
            }
            let s = &p["stats"];
            let duration_seconds = number(&v["gameDuration"]);
            let date = v["gameCreation"]
                .as_i64()
                .filter(|&ms| ms > 0)
                .and_then(|ms| Local.timestamp_millis_opt(ms).single())
                .map(|date| date.format("%d.%m %H:%M").to_string())
                .unwrap_or_else(|| {
                    let date = string(&v["gameCreationDate"]);
                    date.get(..16).map_or_else(
                        || date.to_owned(),
                        |prefix| format!("{} UTC", prefix.replace('T', " ")),
                    )
                });
            Some(Match {
                id,
                champion: champion(&p["championId"], names),
                queue: queue(number(&v["queueId"])),
                time: format!("{}:{:02}", duration_seconds / 60, duration_seconds % 60),
                duration_seconds,
                date,
                won: s["win"].as_bool().unwrap_or(false),
                kills: number(&s["kills"]),
                deaths: number(&s["deaths"]),
                assists: number(&s["assists"]),
            })
        })
        .collect();
    if rows.is_empty() && !games.is_empty() {
        return Err("Invalid match history".into());
    }
    Ok(rows)
}
fn champion(value: &Value, names: &HashMap<u64, String>) -> String {
    let id = number(value);
    names.get(&id).cloned().unwrap_or_else(|| {
        if id == 0 {
            "-".into()
        } else {
            format!("#{id}")
        }
    })
}
pub(crate) fn participants(v: &Value, names: &HashMap<u64, String>) -> Result<Vec<Participant>> {
    let rows = v["participants"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("No match participants")?;
    let identities: HashMap<_, _> = list(&v["participantIdentities"])
        .iter()
        .map(|v| (number(&v["participantId"]), person(&v["player"])))
        .collect();
    let mut output: Vec<_> = rows
        .iter()
        .map(|p| {
            let mut who = identities
                .get(&number(&p["participantId"]))
                .cloned()
                .unwrap_or_else(|| person(p));
            if let Some(id) = p["puuid"].as_str().filter(|id| !id.is_empty()) {
                who.puuid = id.to_string();
            }
            if who.name.is_empty() {
                who.name = person(p).name;
                if who.name.is_empty() {
                    who.name = "Hidden player".into();
                }
            }
            let s = &p["stats"];
            Participant {
                lane: match string(&p["timeline"]["lane"]) {
                    "TOP" => "top",
                    "MIDDLE" => "mid",
                    "JUNGLE" => "jungle",
                    "BOTTOM"
                        if matches!(string(&p["timeline"]["role"]), "SUPPORT" | "DUO_SUPPORT") =>
                    {
                        "support"
                    }
                    "BOTTOM" => "bottom",
                    _ => "",
                },
                ranks: None,
                person: who,
                champion: champion(&p["championId"], names),
                team: number(&p["teamId"]),
                kda: format!(
                    "{}/{}/{}",
                    number(&s["kills"]),
                    number(&s["deaths"]),
                    number(&s["assists"])
                ),
                won: s["win"].as_bool().unwrap_or(false),
                kills: number(&s["kills"]),
                deaths: number(&s["deaths"]),
                assists: number(&s["assists"]),
                damage: number(&s["totalDamageDealtToChampions"]),
                cs: number(&s["totalMinionsKilled"]) + number(&s["neutralMinionsKilled"]),
                gold: number(&s["goldEarned"]),
                vision: number(&s["visionScore"]),
                level: number(&s["champLevel"]),
            }
        })
        .collect();
    repair_lanes(&mut output, rows, number(&v["mapId"]));
    Ok(output)
}

fn repair_lanes(players: &mut [Participant], raw: &[Value], map: u64) {
    if map != 11 {
        for player in players {
            player.lane = "";
        }
        return;
    }
    for team in [100, 200] {
        let indexes: Vec<_> = (0..players.len())
            .filter(|&i| players[i].team == team)
            .collect();
        if indexes.len() == 5 {
            for &i in &indexes {
                if number(&raw[i]["spell1Id"]) == 11 || number(&raw[i]["spell2Id"]) == 11 {
                    players[i].lane = "jungle";
                } else if players[i].lane == "jungle" {
                    players[i].lane = "";
                }
            }
            let missing: Vec<_> = ["top", "jungle", "mid", "bottom", "support"]
                .into_iter()
                .filter(|lane| !indexes.iter().any(|&i| players[i].lane == *lane))
                .collect();
            if let [lane] = missing.as_slice() {
                let unassigned: Vec<_> = indexes
                    .iter()
                    .copied()
                    .filter(|&i| players[i].lane.is_empty())
                    .collect();
                if let [i] = unassigned.as_slice() {
                    players[*i].lane = lane;
                }
            }
            let seen: HashSet<_> = indexes.iter().map(|&i| players[i].lane).collect();
            if seen.len() == 5 && !seen.contains("") {
                continue;
            }
        }
        for i in indexes {
            players[i].lane = "";
        }
    }
}
fn same_person(a: &Person, b: &Person) -> bool {
    if !a.puuid.is_empty() && !b.puuid.is_empty() {
        a.puuid == b.puuid
    } else {
        !a.name.is_empty() && a.name.to_lowercase() == b.name.to_lowercase()
    }
}

fn friends(lcu: &mut Lcu, generation: u64) -> Vec<Person> {
    lcu.get(generation, FRIENDS)
        .ok()
        .map(|payload| list(&payload).iter().map(person).collect())
        .unwrap_or_default()
}

#[derive(Default)]
pub struct Service {
    closing: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    detail_ranks: HashMap<String, MatchRanks>,
    pub model: Model,
    cache: HashMap<u64, CachedMatch>,
    names: HashMap<u64, String>,
    teammate_names: crate::champ_select::TeammateNames,
}
impl Service {
    pub fn with_close_flag(closing: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self {
            closing: Some(closing),
            ..Self::default()
        }
    }
    fn clear_inspection(&mut self) {
        self.model.inspected_id = 0;
        self.model.inspected = None;
        self.model.inspected_json = Default::default();
        self.model.inspected_notice = "";
    }
    fn show_profile(&mut self, profile: &Value) -> Result<()> {
        self.model.inspected_json = serde_json::to_string_pretty(profile)
            .map_err(|_| "Could not format player data")?
            .into();
        let id = profile["summonerId"]
            .as_u64()
            .or_else(|| profile["summonerId"].as_str()?.parse().ok())
            .filter(|id| *id > 0)
            .ok_or("Lookup failed: missing summoner ID")?;
        if string(&profile["gameName"]).is_empty() || string(&profile["tagLine"]).is_empty() {
            return Err("Lookup failed: missing Riot ID".into());
        }
        self.model.inspected_id = id;
        self.model.inspected = Some((person(profile), Vec::new()));
        self.model.inspected_notice = "Lookup success.";
        Ok(())
    }
    pub fn reset(&mut self, generation: u64, connected: bool) {
        *self = Self {
            closing: self.closing.take(),
            ..Self::default()
        };
        self.model.generation = generation;
        self.model.connected = connected;
    }
    pub fn identify(&mut self, lcu: &mut Lcu) -> Result<()> {
        let g = self.model.generation;
        let player = person(&lcu.get(g, "/lol-summoner/v1/current-summoner")?);
        if self.model.player.puuid != player.puuid {
            self.model.builds = Default::default();
            self.model.controls = Default::default();
            self.model.game = Default::default();
            self.model.reports = Default::default();
            self.model.draft = Default::default();
            self.clear_history();
            self.detail_ranks.clear();
            self.model.ranks.clear();
            self.model.mastery.clear();
            self.model.mastery_loaded = false;
            self.model.restrictions.clear();
            self.model.people.clear();
            self.clear_inspection();
        }
        self.model.player = player;
        Ok(())
    }
    fn clear_history(&mut self) {
        self.model.matches.clear();
        self.model.shared = None;
        self.model.detail = None;
        self.cache.clear();
    }
    fn details(&mut self, lcu: &mut Lcu, id: u64, include_ranks: bool) -> Result<&[Participant]> {
        let g = self.model.generation;
        if !self.cache.contains_key(&id) {
            let payload = lcu.get(g, &format!("/lol-match-history/v1/games/{id}"))?;
            // Some responses omit gameId. An explicit contradiction must never
            // be cached under the requested game, including via Shared.
            if let Some(game) = payload.get("gameId")
                && game.as_u64().or_else(|| game.as_str()?.parse().ok()) != Some(id)
            {
                return Err("Match details do not match the requested game".into());
            }
            if list(&payload["participants"])
                .iter()
                .any(|p| !p.is_object())
            {
                return Err("Invalid match participants".into());
            }
            let mut rows = participants(&payload, &self.names)?;
            rows.sort_by_key(|p| p.team);
            self.cache.insert(
                id,
                CachedMatch {
                    rows,
                    enriched: false,
                },
            );
        }
        let cached = self.cache.get_mut(&id).expect("match was cached above");
        if include_ranks && !cached.enriched {
            let friends = friends(lcu, g);
            for row in &mut cached.rows {
                row.person.friend = friends.iter().any(|p| same_person(p, &row.person));
                let puuid = &row.person.puuid;
                if puuid.is_empty() || row.ranks.is_some() {
                    continue;
                }
                if !self.detail_ranks.contains_key(puuid)
                    && let Ok(payload) = lcu.get(
                        g,
                        &format!("/lol-ranked/v1/ranked-stats/{}", encoded(puuid)),
                    )
                    && payload.is_object()
                {
                    self.detail_ranks
                        .insert(puuid.clone(), MatchRanks::from_payload(&payload));
                }
                row.ranks = self.detail_ranks.get(puuid).cloned();
            }
            cached.enriched = cached
                .rows
                .iter()
                .all(|row| row.person.puuid.is_empty() || row.ranks.is_some());
        }
        Ok(&cached.rows)
    }
    fn load_champions(&mut self, lcu: &mut Lcu) {
        if !self.names.is_empty() {
            return;
        }
        for path in [
            "/lol-game-data/assets/v1/champion-summary.json",
            "/lol-champions/v1/owned-champions-minimal",
        ] {
            if let Ok(payload) = lcu.get(self.model.generation, path) {
                self.names = list(&payload)
                    .iter()
                    .filter_map(|v| Some((v["id"].as_u64()?, v["name"].as_str()?.to_owned())))
                    .collect();
                if !self.names.is_empty() {
                    break;
                }
            }
        }
    }
    pub fn refresh_draft(&mut self, lcu: &mut Lcu) -> Option<crate::champ_select::Panel> {
        let before = self.model.draft.champions.is_empty();
        self.load_champion_catalog(lcu);
        let next = crate::champ_select::read(
            lcu,
            self.model.generation,
            |id| {
                self.names
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("#{id}"))
            },
            &mut self.teammate_names,
        );
        let mut next = match next {
            Ok(next) => next,
            Err(_) => {
                let mut redacted = self.model.draft.clone();
                redacted.forget_team();
                if redacted == self.model.draft {
                    return None;
                }
                self.model.draft.clone_from(&redacted);
                return Some(redacted);
            }
        };
        next.champions = self.model.draft.champions.clone();
        next.owned = self
            .model
            .draft
            .owned
            .clone()
            .or_else(|| crate::champ_select::owned_champions(lcu, self.model.generation).ok());
        let previous = &self.model.draft;
        next.retain_scout_from(previous);
        if previous.game == next.game
            && previous.turn == next.turn
            && previous.timer_phase == next.timer_phase
            && previous.timer_sample == next.timer_sample
        {
            next.deadline = previous.deadline;
        }
        if next == self.model.draft && (!before || next.champions.is_empty()) {
            return None;
        }
        self.model.draft = next.clone();
        Some(next)
    }
    pub fn load_champion_catalog(&mut self, lcu: &mut Lcu) {
        if self.model.draft.champions.is_empty() {
            self.load_champions(lcu);
            let mut champions: Vec<_> = self
                .names
                .iter()
                .map(|(id, name)| (*id, name.clone()))
                .collect();
            champions.sort_by(|left, right| left.1.cmp(&right.1));
            self.model.draft.champions = champions.into();
        }
    }
    pub fn run(&mut self, lcu: &mut Lcu, job: Job) -> Result<()> {
        let g = self.model.generation;
        if matches!(
            job,
            Job::Draft(_)
                | Job::Scout(_)
                | Job::MultiSearch(..)
                | Job::Game(_)
                | Job::CreateRoom(_)
                | Job::LoadBots
                | Job::AddBot(_)
        ) {
            self.model.game.notice.clear();
            self.model.draft.scout_result.clear();
        }
        if let Job::Scout(roster) | Job::MultiSearch(_, roster) = &job
            && self.model.draft.lookup_roster() != Some(roster)
        {
            return Err("Draft or visible players changed. Review the team again.".into());
        }
        match job {
            Job::Reports(action) => {
                self.load_champions(lcu);
                let result = crate::reports::run(
                    lcu,
                    &mut self.model.reports,
                    g,
                    action,
                    &self.model.player.puuid,
                    &self.names,
                );
                if let Err(ref error) = result {
                    self.model.reports.notice.clone_from(error);
                }
                result?;
            }
            Job::CounterPickable(game, ..) => {
                if self.model.draft.phase != "ChampSelect" || self.model.draft.game != game {
                    return Err("Champion select changed".into());
                }
                let payload = lcu.get(g, "/lol-champ-select/v1/pickable-champion-ids")?;
                let ids = payload
                    .as_array()
                    .ok_or("Invalid available champion list")?
                    .iter()
                    .filter_map(Value::as_u64)
                    .filter(|id| *id > 0)
                    .collect::<Vec<_>>();
                self.model.draft.pickable = Some(ids.into());
            }
            Job::InspectById(is_puuid, value) => {
                self.clear_inspection();
                let value = value.trim();
                let path = if is_puuid {
                    if !(32..=128).contains(&value.len())
                        || !value
                            .bytes()
                            .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_'))
                    {
                        return Err("Invalid PUUID".into());
                    }
                    format!("/lol-summoner/v1/summoners-by-puuid-cached/{value}")
                } else {
                    let id: u64 = value
                        .parse()
                        .ok()
                        .filter(|id| *id > 0)
                        .ok_or("Invalid summoner ID")?;
                    format!("/lol-summoner/v1/summoners/{id}")
                };
                self.show_profile(&lcu.get(g, &path)?)?;
            }
            Job::Social(action) => {
                self.model.inspected_notice = "";
                use serde_json::json;
                let (p, _) = self
                    .model
                    .inspected
                    .as_ref()
                    .ok_or("Look up a player first")?;
                let id = self.model.inspected_id;
                let (path, payload, notice) = match action {
                    Social::Lobby if id > 0 => {
                        let mut invite = json!({"toSummonerId":id});
                        if !p.puuid.is_empty() {
                            invite["toSummonerPuuid"] = json!(p.puuid);
                        }
                        (
                            "/lol-lobby/v2/lobby/invitations",
                            json!([invite]),
                            "Invitation request acknowledged",
                        )
                    }
                    Social::Block if id > 0 => (
                        "/lol-chat/v1/blocked-players",
                        json!({"summonerId":id}),
                        "Block request acknowledged",
                    ),
                    Social::Friend => {
                        let (name, tag) = p.name.rsplit_once('#').ok_or("Riot ID unavailable")?;
                        (
                            "/lol-chat/v2/friend-requests",
                            json!({"gameName":name,"tagLine":tag}),
                            "Friend request acknowledged",
                        )
                    }
                    _ => return Err("Summoner ID unavailable".into()),
                };
                lcu.request(g, reqwest::Method::POST, path, Some(&payload))?;
                self.model.inspected_notice = notice;
            }
            Job::Builds(action) => crate::builds::run(lcu, g, &mut self.model.builds, action)?,
            Job::Control(action) => {
                if let crate::controls::Action::ImportSettings(generation, player) = &action
                    && (!self.model.connected
                        || *generation != g
                        || player.is_empty()
                        || *player != self.model.player.puuid)
                {
                    return Err("Player changed. Review the backup again before importing.".into());
                }
                crate::controls::run(lcu, g, &mut self.model.controls, action)?;
            }
            Job::Game(action) => crate::game::run(lcu, g, &mut self.model.game, action)?,
            Job::Draft(action) => {
                if matches!(action, crate::champ_select::Action::Dodge(_)) {
                    self.model.game.bots = Default::default();
                }
                self.model.game.notice = crate::champ_select::run(
                    lcu,
                    g,
                    action,
                    self.closing.as_deref(),
                    &self.model.draft.champions,
                )?;
                self.refresh_draft(lcu);
            }
            Job::Scout(roster) => {
                self.load_champions(lcu);
                self.model.draft.scout_result =
                    crate::champ_select::scout(lcu, g, &self.names, &roster)
                        .inspect_err(|_| self.model.draft.forget_team())?;
            }
            Job::MultiSearch(site, roster) => {
                self.model.game.notice = crate::champ_select::multi_search(lcu, g, site, &roster)
                    .inspect_err(|_| self.model.draft.forget_team())?;
            }
            Job::CreateRoom(_) | Job::LoadBots => {
                self.model.game.bots = Default::default();
                let room = if let Job::CreateRoom(mode) = job {
                    Some(Room::create(lcu, g, mode, false)?)
                } else {
                    None
                };
                self.load_champions(lcu);
                self.model
                    .game
                    .bots
                    .load(g, &self.names, room.as_ref(), &mut |method, path, body| {
                        lcu.request(g, method, path, body)
                    })
                    .map_err(|error| {
                        if room.is_some() {
                            format!("Room created. Could not load bots. {error}")
                        } else {
                            format!("Load bots failed. {error}")
                        }
                    })?;
            }
            Job::AddBot(choice) => {
                self.model.game.bots.submit(
                    g,
                    &self.names,
                    choice,
                    &mut |method, path, body| {
                        if self
                            .closing
                            .as_ref()
                            .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire))
                        {
                            return Err("Application closing".into());
                        }
                        lcu.request(g, method, path, body)
                    },
                )?;
                self.model.game.notice = "Add bot request acknowledged".into();
            }
            Job::History => {
                self.clear_history();
                self.load_champions(lcu);
                self.model.matches = matches(&lcu.get(g, HISTORY)?, &self.names)?;
            }
            Job::People => {
                self.model.people.clear();
                self.model.shared = None;
                let friends = friends(lcu, g);
                let payload = lcu.get(g, "/lol-match-history/v1/recently-played-summoners")?;
                let rows = if payload.is_array() {
                    &payload
                } else {
                    &payload["summoners"]
                };
                let mut people: Vec<_> = rows
                    .as_array()
                    .ok_or("No recently played summoners returned")?
                    .iter()
                    .map(person)
                    .filter(|p| !p.name.is_empty())
                    .collect();
                for p in &mut people {
                    p.friend = friends.iter().any(|f| same_person(f, p));
                }
                if people.is_empty() {
                    return Err("No recently played summoners returned".into());
                }
                people.sort_by_cached_key(|p| (!p.friend, p.name.to_lowercase()));
                self.model.people = people;
            }
            Job::Rank => {
                self.model.ranks.clear();
                self.model.ranks = rank_lines(&lcu.get(g, RANKED)?)?;
            }
            Job::Restrictions => {
                self.model.restrictions = RESTRICTIONS
                    .iter()
                    .map(|(label, path)| match lcu.get(g, path) {
                        Ok(v) => format!("{label}: {}", restriction(&v)),
                        Err(e) => format!("{label}: {e}"),
                    })
                    .collect();
            }
            Job::Mastery => {
                self.model.mastery.clear();
                self.model.mastery_loaded = false;
                self.load_champions(lcu);
                let v = lcu.get(g, MASTERY)?;
                let rows = if v.is_array() {
                    &v
                } else {
                    &v["championMasteryList"]
                };
                let mut rows: Vec<_> = rows
                    .as_array()
                    .ok_or("No mastery data returned")?
                    .iter()
                    .map(|v| {
                        (
                            champion(&v["championId"], &self.names),
                            number(&v["championLevel"]),
                            number(&v["championPoints"]),
                            number(&v["tokensEarned"]),
                        )
                    })
                    .collect();
                rows.sort_by_key(|v| std::cmp::Reverse(v.2));
                self.model.mastery = rows;
                self.model.mastery_loaded = true;
            }
            Job::Detail(id) => {
                let m = self
                    .model
                    .matches
                    .iter()
                    .find(|m| m.id == id)
                    .cloned()
                    .ok_or("Match no longer selected")?;
                self.model.detail = None;
                let rows = self.details(lcu, id, true)?.to_vec();
                self.model.detail = Some((m, rows));
            }
            Job::Shared(p) => {
                let mut rows = Vec::new();
                let mut failed = 0;
                for (i, m) in self.model.matches.clone().into_iter().enumerate() {
                    match self.details(lcu, m.id, false) {
                        Ok(players) => {
                            if let Some(found) = players.iter().find(|v| same_person(&p, &v.person))
                            {
                                rows.push((i + 1, m, found.clone()));
                            }
                        }
                        Err(_) => failed += 1,
                    }
                }
                self.model.shared = Some((p.name, rows, failed));
            }
            Job::Inspect(query) => {
                self.clear_inspection();
                let profile = if let Some(query) = query {
                    let query = query.trim();
                    if query.is_empty()
                        || query.len() > 128
                        || !query.bytes().all(|byte| {
                            !byte.is_ascii()
                                || byte.is_ascii_alphanumeric()
                                || matches!(byte, b' ' | b'.' | b'_' | b'-' | b'#' | b'\'')
                        })
                    {
                        return Err("Invalid Riot ID".into());
                    }
                    let Some((name, tag)) = query.rsplit_once('#') else {
                        let profile = lcu
                            .get(
                                g,
                                &format!("/lol-summoner/v1/summoners?name={}", encoded(query)),
                            )
                            .map_err(|err| format!("Name lookup failed: {err}. Try Name#TAG."))?;
                        return self.show_profile(&profile);
                    };
                    let (name, tag) = (name.trim(), tag.trim());
                    if name.is_empty() || tag.is_empty() {
                        return Err("Invalid Riot ID".into());
                    }
                    let response = lcu.get(
                        g,
                        &format!(
                            "/lol-summoner/v1/alias/lookup?gameName={}&tagLine={}",
                            encoded(name),
                            encoded(tag)
                        ),
                    )?;
                    let entry = if response.is_array() {
                        response.get(0).ok_or("Player not found")?
                    } else {
                        &response
                    };
                    let puuid = entry["puuid"]
                        .as_str()
                        .filter(|v| !v.is_empty())
                        .ok_or("Player not found")?;
                    if !entry["summonerId"].is_null()
                        && !string(&entry["gameName"]).is_empty()
                        && !string(&entry["tagLine"]).is_empty()
                    {
                        entry.clone()
                    } else {
                        lcu.get(
                            g,
                            &format!(
                                "/lol-summoner/v1/summoners-by-puuid-cached/{}",
                                encoded(puuid)
                            ),
                        )?
                    }
                } else {
                    lcu.get(g, "/lol-summoner/v1/current-summoner")?
                };
                self.show_profile(&profile)?;
            }
            Job::InspectRank => {
                let (p, ranks) = self
                    .model
                    .inspected
                    .as_mut()
                    .ok_or("Look up a player first")?;
                ranks.clear();
                if p.puuid.is_empty() {
                    return Err("This lookup returned no PUUID, cannot read ranked stats".into());
                }
                *ranks = rank_lines(&lcu.get(
                    g,
                    &format!("/lol-ranked/v1/ranked-stats/{}", encoded(&p.puuid)),
                )?)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_backup_confirmation_is_rejected_before_reading_files_or_contacting_client() {
        let mut lcu = Lcu::mocked([]);
        let mut service = Service::default();
        service.reset(3, true);
        service.model.player.puuid = "current".into();
        for (generation, player) in [(3, "other"), (2, "current"), (3, "")] {
            let import = crate::controls::Action::ImportSettings(generation, player.into());
            let err = service.run(&mut lcu, Job::Control(import)).unwrap_err();
            assert!(err.starts_with("Player changed"));
        }
        lcu.assert_mock_complete();
    }

    #[test]
    fn failed_rank_refresh_and_player_change_drop_only_obsolete_results() {
        use crate::lcu::MockRequest;
        use serde_json::json;
        let mut lcu = Lcu::mocked([
            MockRequest {
                method: reqwest::Method::GET,
                endpoint: RANKED,
                body: None,
                result: Err("Client request timed out".into()),
            },
            MockRequest {
                method: reqwest::Method::GET,
                endpoint: "/lol-summoner/v1/current-summoner",
                body: None,
                result: Ok(json!({"gameName":"New","puuid":"new"})),
            },
        ]);
        let mut service = Service::default();
        service.reset(1, true);
        service.model = crate::fixture();
        service.model.generation = 1;
        service.model.ranks.push("Old rank".into());
        service.model.mastery_loaded = true;
        service.model.mastery.push(("Ashe".into(), 2, 3, 4));
        service.model.restrictions.push("Old response".into());
        service.model.inspected_id = 42;
        service.model.inspected = Some((service.model.player.clone(), vec![]));
        assert!(service.run(&mut lcu, Job::Rank).is_err());
        assert!(service.model.ranks.is_empty());
        assert!(!service.model.matches.is_empty() && service.model.mastery_loaded);
        service.identify(&mut lcu).unwrap();
        assert_eq!(service.model.player.puuid, "new");
        assert!(service.model.matches.is_empty() && service.model.people.is_empty());
        assert!(service.model.mastery.is_empty() && !service.model.mastery_loaded);
        assert!(service.model.shared.is_none() && service.model.restrictions.is_empty());
        assert!(service.model.inspected.is_none() && service.model.inspected_id == 0);
        lcu.assert_mock_complete();
    }

    #[test]
    fn unsuccessful_info_lookup_clears_the_previous_social_target() {
        use crate::lcu::MockRequest;
        use serde_json::json;

        let mut lcu = Lcu::mocked([MockRequest {
            method: reqwest::Method::GET,
            endpoint: "/lol-summoner/v1/current-summoner",
            body: None,
            result: Ok(json!({"summonerId":42,"gameName":"Player","tagLine":"TR1"})),
        }]);
        let mut service = Service::default();
        service.reset(1, true);
        service.run(&mut lcu, Job::Inspect(None)).unwrap();
        assert_eq!(service.model.inspected_id, 42);
        assert_eq!(service.model.inspected_notice, "Lookup success.");
        assert!(service.run(&mut lcu, Job::InspectRank).is_err());
        assert!(
            service
                .run(&mut lcu, Job::InspectById(false, "invalid".into()))
                .is_err()
        );
        assert!(service.model.inspected.is_none());
        assert_eq!(service.model.inspected_id, 0);
        assert!(service.model.inspected_json.is_empty());
        assert!(service.run(&mut lcu, Job::Social(Social::Block)).is_err());
        lcu.assert_mock_complete();
    }

    #[test]
    fn riot_id_search_trims_both_parts_and_resolves_partial_aliases() {
        use crate::lcu::MockRequest;
        use serde_json::json;

        let steps = [
            (
                "/lol-summoner/v1/alias/lookup?gameName=Player&tagLine=TR1",
                json!([{"gameName":"Player","tagLine":"TR1","puuid":"player-uuid"}]),
            ),
            (
                "/lol-summoner/v1/summoners-by-puuid-cached/player-uuid",
                json!({"summonerId":"42","gameName":"Player","tagLine":"TR1","puuid":"player-uuid"}),
            ),
        ];
        let mut lcu = Lcu::mocked(steps.map(|(endpoint, response)| MockRequest {
            method: reqwest::Method::GET,
            endpoint,
            body: None,
            result: Ok(response),
        }));
        let mut service = Service::default();
        service.reset(1, true);
        service
            .run(&mut lcu, Job::Inspect(Some(" Player # TR1 ".into())))
            .unwrap();
        assert_eq!(service.model.inspected_id, 42);
        assert_eq!(
            service.model.inspected.as_ref().unwrap().0.name,
            "Player#TR1",
        );
        lcu.assert_mock_complete();
    }

    #[test]
    fn detail_keeps_both_queue_ranks_and_reuses_the_loaded_match() {
        use crate::lcu::MockRequest;
        use serde_json::json;

        let history = json!({"games":{"games":[
            {"gameId":1, "queueId":440, "gameDuration":1800, "participants":[{}]},
            {"gameId":2, "queueId":420, "gameDuration":0, "participants":[{}]},
        ]}});
        let participants = json!({"participants":[
            {"participantId":1, "teamId":100, "gameName":"Fallback", "puuid":"player",
             "stats":{"totalMinionsKilled":230,"neutralMinionsKilled":4}},
            {"participantId":2, "teamId":200},
        ], "participantIdentities":[{"participantId":1,"player":{}}]});
        let ranks = json!({"queueMap":{
            "RANKED_SOLO_5x5":{"tier":"GOLD","division":"IV"},
            "RANKED_FLEX_SR":{"tier":"SILVER","division":"III"},
        }});
        let get = |endpoint, result| MockRequest {
            method: reqwest::Method::GET,
            endpoint,
            body: None,
            result,
        };
        let mut lcu = Lcu::mocked([
            get(HISTORY, Ok(history)),
            get("/lol-match-history/v1/games/1", Ok(participants.clone())),
            get(FRIENDS, Ok(json!([{"summonerName":"fallback"}]))),
            get(
                "/lol-ranked/v1/ranked-stats/player",
                Err("Temporarily unavailable".into()),
            ),
            get(FRIENDS, Ok(json!([{"summonerName":"fallback"}]))),
            get("/lol-ranked/v1/ranked-stats/player", Ok(ranks)),
            get("/lol-match-history/v1/games/2", Ok(participants)),
            get(FRIENDS, Ok(json!([]))),
        ]);
        let mut stats = Service::default();
        stats.reset(lcu.generation, true);
        stats.names.insert(1, "Annie".into());
        stats.run(&mut lcu, Job::History).unwrap();

        stats.run(&mut lcu, Job::Detail(1)).unwrap();
        let (_, rows) = stats.model.detail.as_ref().unwrap();
        assert_eq!(rows[0].rank_labels(), ("-", "-"));
        assert_eq!(rows[1].person.name, "Hidden player");

        stats.run(&mut lcu, Job::Detail(1)).unwrap();
        stats.run(&mut lcu, Job::Detail(1)).unwrap();
        let (game, rows) = stats.model.detail.as_ref().unwrap();
        assert_eq!(rows[0].rank_labels(), ("Gold IV", "Silver III"));
        assert_eq!(rows[0].match_rank(game), "Silver III");
        assert!(rows[0].person.friend);
        assert_eq!(
            format!("{:.1}", game.cs_per_minute(rows[0].cs).unwrap()),
            "7.8"
        );

        stats.run(&mut lcu, Job::Detail(2)).unwrap();
        let (game, rows) = stats.model.detail.as_ref().unwrap();
        assert_eq!(rows[0].match_rank(game), "Gold IV");
        assert_eq!(rows[0].rank_labels(), ("Gold IV", "Silver III"));
        assert_eq!(game.cs_per_minute(rows[0].cs), None);
        stats
            .run(&mut lcu, Job::Shared(rows[0].person.clone()))
            .unwrap();
        assert_eq!(stats.model.shared.as_ref().unwrap().1.len(), 2);
        lcu.assert_mock_complete();
    }
    #[test]
    fn stats_labels_match_the_cpp_reference() {
        let v = serde_json::json!({"queues":[
            {"queueType":"RANKED_FLEX_SR","tier":"PLATINUM","division":"III","leaguePoints":75,"wins":93,"losses":91},
            {"queueType":"RANKED_TFT_DOUBLE_UP","tier":"","division":"NA","isProvisional":true}
        ]});
        assert_eq!(
            rank_lines(&v).unwrap(),
            [
                "Flex: Platinum III 75 LP  93W 91L  50%",
                "TFT Duo: Unranked  provisional"
            ]
        );
        assert_eq!(restriction(&serde_json::json!({"restrictions":[]})), "none");
        assert_eq!(
            restriction(&serde_json::json!({"warnings":[{},{}]})),
            "2 active"
        );
        assert_eq!(
            restriction(&serde_json::json!({"remainingGames":3})),
            "3 games remaining"
        );
    }
    #[test]
    fn identity_precedes_display_name() {
        let p = |name: &str, puuid: &str| Person {
            name: name.into(),
            puuid: puuid.into(),
            friend: false,
        };
        assert!(same_person(&p("new", "same"), &p("old", "same")));
        assert!(!same_person(&p("name", "one"), &p("name", "two")));
        assert!(same_person(&p("Name#A", ""), &p("name#a", "one")));
    }
    #[test]
    fn encodes_utf8_and_query_delimiters() {
        assert_eq!(encoded("\u{00D6}m\u{00FC}r&?#"), "%C3%96m%C3%BCr%26%3F%23");
    }
    #[test]
    fn aggregates_kda_and_sorts_by_games() {
        let matches = [
            Match {
                champion: "A".into(),
                won: true,
                kills: 5,
                ..Default::default()
            },
            Match {
                champion: "B".into(),
                won: true,
                kills: 2,
                ..Default::default()
            },
            Match {
                champion: "A".into(),
                deaths: 3,
                assists: 4,
                ..Default::default()
            },
        ];
        let s = summary(&matches);
        assert_eq!(
            (
                &*s[0].champion,
                s[0].games,
                s[0].wins,
                s[0].kills,
                s[0].deaths,
                s[0].assists
            ),
            ("A", 2, 1, 5, 3, 4)
        );
    }
}
