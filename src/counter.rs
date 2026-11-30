use crate::champ_select::Panel;
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    time::{Duration, Instant},
};

const MAX_RESPONSE: u64 = 3 * 1024 * 1024;
const MIN_GAMES: u64 = 200;
const CACHE_LIFETIME: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Top,
    Jungle,
    Middle,
    Bottom,
    Support,
}

impl Role {
    pub const ALL: [Self; 5] = [
        Self::Top,
        Self::Jungle,
        Self::Middle,
        Self::Bottom,
        Self::Support,
    ];

    pub fn from_position(position: &str) -> Option<Self> {
        match position.to_ascii_uppercase().as_str() {
            "TOP" => Some(Self::Top),
            "JUNGLE" => Some(Self::Jungle),
            "MID" | "MIDDLE" => Some(Self::Middle),
            "ADC" | "BOT" | "BOTTOM" => Some(Self::Bottom),
            "UTILITY" | "SUPPORT" => Some(Self::Support),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Jungle => "Jungle",
            Self::Middle => "Mid",
            Self::Bottom => "ADC",
            Self::Support => "Support",
        }
    }

    fn lane(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Jungle => "jungle",
            Self::Middle => "middle",
            Self::Bottom => "bottom",
            Self::Support => "support",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub generation: u64,
    pub game: Option<u64>,
    pub enemy: u64,
    pub role: Role,
    pub patch: String,
    slug: String,
}

impl Request {
    pub fn new(
        generation: u64,
        game: Option<u64>,
        enemy: u64,
        enemy_name: &str,
        role: Role,
        patch: &str,
    ) -> Result<Self, String> {
        let version: Vec<_> = patch.split('.').take(2).collect();
        if enemy == 0
            || version.len() != 2
            || version
                .iter()
                .any(|part| part.is_empty() || part.parse::<u16>().is_err())
        {
            return Err("Counter needs a champion and the current patch".into());
        }
        let slug = match enemy {
            20 => "nunu".into(),
            62 => "wukong".into(),
            888 => "renata".into(),
            _ => enemy_name
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .flat_map(char::to_lowercase)
                .collect::<String>(),
        };
        if slug.is_empty() {
            return Err("Counter champion name unavailable".into());
        }
        Ok(Self {
            generation,
            game,
            enemy,
            role,
            patch: version.join("."),
            slug,
        })
    }

    fn key(&self) -> Key {
        Key {
            enemy: self.enemy,
            role: self.role,
            patch: self.patch.clone(),
        }
    }

    pub fn source_url(&self) -> String {
        format!(
            "https://lolalytics.com/lol/{}/counters/?lane={}&vslane={}&tier=all&patch={}",
            self.slug,
            self.role.lane(),
            self.role.lane(),
            self.patch,
        )
    }
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub champion: u64,
    pub win_rate: f64,
    pub advantage: f64,
    pub games: u64,
}

impl Suggestion {
    fn score(&self) -> f64 {
        // Smaller samples contribute less than equally strong, well-observed matchups.
        self.advantage * self.games as f64 / (self.games as f64 + 1000.)
    }
}

#[derive(Clone, Debug)]
pub struct Results {
    pub request: Request,
    pub source_url: String,
    pub tier: &'static str,
    pub rows: Vec<Suggestion>,
}

impl Results {
    pub fn recommendations<'a>(&'a self, panel: &Panel) -> Vec<&'a Suggestion> {
        if !panel.active
            || panel.game != self.request.game
            || !panel
                .enemies
                .iter()
                .any(|(id, _)| *id == self.request.enemy)
        {
            return Vec::new();
        }
        self.rows
            .iter()
            .filter(|row| {
                !panel.unavailable.contains(&row.champion)
                    && match &panel.pickable {
                        Some(ids) => ids.contains(&row.champion),
                        None => panel
                            .owned
                            .as_ref()
                            .is_some_and(|rows| rows.iter().any(|(id, _)| *id == row.champion)),
                    }
            })
            .take(3)
            .collect()
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    enemy: u64,
    role: Role,
    patch: String,
}

struct Cached {
    loaded: Instant,
    results: Results,
}

#[derive(Default)]
pub struct Service {
    http: Option<Client>,
    cache: HashMap<Key, Cached>,
}

impl Service {
    pub fn load(&mut self, request: &Request) -> Result<Results, String> {
        self.cache
            .retain(|_, entry| entry.loaded.elapsed() < CACHE_LIFETIME);
        let key = request.key();
        if let Some(cached) = self.cache.get(&key) {
            let mut results = cached.results.clone();
            results.request = request.clone();
            return Ok(results);
        }
        if self.http.is_none() {
            self.http = Some(
                Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(3))
                    .timeout(Duration::from_secs(8))
                    .user_agent("F1tExtR/0.1 (counter statistics)")
                    .build()
                    .map_err(|_| "Could not initialize counter statistics connection")?,
            );
        }
        let response = self
            .http
            .as_ref()
            .expect("HTTP client initialized above")
            .get(request.source_url())
            .send()
            .map_err(|error| {
                if error.is_timeout() {
                    "Counter statistics request timed out".to_owned()
                } else {
                    "Could not reach counter statistics provider".to_owned()
                }
            })?;
        if !response.status().is_success() {
            return Err(format!(
                "Counter statistics provider returned HTTP {}",
                response.status()
            ));
        }
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Could not read counter statistics")?;
        if bytes.len() as u64 > MAX_RESPONSE {
            return Err("Counter statistics response is too large".into());
        }
        let html =
            std::str::from_utf8(&bytes).map_err(|_| "Invalid counter statistics encoding")?;
        let results = parse(html, request)?;
        if self.cache.len() >= 32 {
            self.cache.clear();
        }
        self.cache.insert(
            key,
            Cached {
                loaded: Instant::now(),
                results: results.clone(),
            },
        );
        Ok(results)
    }
}

fn resolve<'a>(pool: &'a [Value], value: &'a Value) -> &'a Value {
    let Some(reference) = value.as_str().filter(|reference| {
        !reference.is_empty()
            && reference
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
    }) else {
        return value;
    };
    usize::from_str_radix(reference, 36)
        .ok()
        .and_then(|offset| pool.get(offset))
        .unwrap_or(value)
}

fn numeric(pool: &[Value], value: &Value) -> Option<f64> {
    let resolved = resolve(pool, value);
    resolved.as_f64().filter(|number| number.is_finite())
}

fn parse(html: &str, request: &Request) -> Result<Results, String> {
    let start = html
        .find("type=\"qwik/json\"")
        .ok_or("Counter statistics format changed")?;
    let body = &html[start..];
    let body = &body[body.find('>').ok_or("Invalid counter statistics data")? + 1..];
    let body = &body[..body
        .find("</script>")
        .ok_or("Invalid counter statistics data")?];
    let root: Value = serde_json::from_str(body).map_err(|_| "Invalid counter statistics JSON")?;
    let pool = root["objs"]
        .as_array()
        .ok_or("Counter statistics object pool missing")?;
    let nav = pool
        .iter()
        .find(|value| value.get("vsLane").is_some() && value.get("page").is_some())
        .ok_or("Counter statistics context missing")?;
    let field = |key: &str| resolve(pool, &nav[key]).as_str().unwrap_or_default();
    if numeric(pool, &nav["cid"]) != Some(request.enemy as f64)
        || field("page") != "counters"
        || field("mode") != "ranked"
        || field("lane") != request.role.lane()
        || field("vsLane") != request.role.lane()
        || field("tier") != "all"
        || field("region") != "all"
        || field("patch") != request.patch
    {
        return Err(
            "Counter provider returned a different champion, role, patch or rank filter".into(),
        );
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let mut found = false;
    for entry in pool
        .iter()
        .filter(|entry| entry.get("vsWr").is_some() && entry.get("d2").is_some())
    {
        found = true;
        let Some(champion) = numeric(pool, &entry["cid"])
            .filter(|number| *number > 0. && number.fract() == 0. && *number < 100_000.)
            .map(|number| number as u64)
        else {
            continue;
        };
        let Some(games) = numeric(pool, &entry["n"])
            .filter(|number| *number >= MIN_GAMES as f64 && number.fract() == 0. && *number < 1e10)
            .map(|number| number as u64)
        else {
            continue;
        };
        let Some(enemy_rate) =
            numeric(pool, &entry["vsWr"]).filter(|rate| (0. ..=100.).contains(rate))
        else {
            continue;
        };
        let Some(enemy_advantage) =
            numeric(pool, &entry["d2"]).filter(|delta| (-100. ..0.).contains(delta))
        else {
            continue;
        };
        if champion != request.enemy && seen.insert(champion) {
            // The page describes the selected enemy's performance against each candidate.
            rows.push(Suggestion {
                champion,
                win_rate: 100. - enemy_rate,
                advantage: -enemy_advantage,
                games,
            });
        }
    }
    if !found {
        return Err("No matchup data returned for this champion and role".into());
    }
    rows.sort_by(|left, right| {
        right
            .score()
            .total_cmp(&left.score())
            .then_with(|| right.games.cmp(&left.games))
            .then_with(|| left.champion.cmp(&right.champion))
    });
    Ok(Results {
        request: request.clone(),
        source_url: request.source_url(),
        tier: "All ranks",
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request() -> Request {
        Request::new(1, Some(42), 22, "Ashe", Role::Bottom, "16.22.1").unwrap()
    }

    fn page() -> String {
        format!(
            "<script type=\"qwik/json\">{}</script>",
            json!({"objs":[
                {"cid":22,"page":"1","mode":"2","lane":"3","vsLane":"3","tier":"4","region":"4","patch":"5"},
                "counters", "ranked", "bottom", "all", "16.22",
                {"cid":51,"vsWr":46.0,"d2":-2.0,"n":10000},
                {"cid":222,"vsWr":30.0,"d2":-10.0,"n":201},
                {"cid":110,"vsWr":54.0,"d2":3.0,"n":20000},
                {"cid":202,"vsWr":44.0,"d2":-5.0,"n":100},
                {"cid":21,"vsWr":48.0,"d2":-1.0,"n":5000}
            ]})
        )
    }

    #[test]
    fn normalizes_counter_direction_and_downweights_small_samples() {
        let results = parse(&page(), &request()).unwrap();
        assert_eq!(
            results
                .rows
                .iter()
                .map(|row| row.champion)
                .collect::<Vec<_>>(),
            [51, 222, 21]
        );
        assert_eq!(results.rows[0].win_rate, 54.0);
        assert_eq!(results.rows[0].advantage, 2.0);
        let mut wrong_patch = request();
        wrong_patch.patch = "16.21".into();
        assert!(parse(&page(), &wrong_patch).is_err());
    }

    #[test]
    fn suggestions_follow_current_pickability_and_draft_identity() {
        let results = parse(&page(), &request()).unwrap();
        let mut panel = Panel {
            active: true,
            game: Some(42),
            enemies: vec![(22, "Ashe".into())],
            pickable: Some(vec![51, 21].into()),
            unavailable: vec![51],
            ..Panel::default()
        };
        assert_eq!(
            results
                .recommendations(&panel)
                .iter()
                .map(|row| row.champion)
                .collect::<Vec<_>>(),
            [21]
        );
        panel.game = Some(43);
        assert!(results.recommendations(&panel).is_empty());
        panel.game = Some(42);
        panel.enemies.clear();
        assert!(results.recommendations(&panel).is_empty());
    }

    #[test]
    fn cached_public_matchups_are_rebound_to_the_requesting_session() {
        let original = request();
        let results = parse(&page(), &original).unwrap();
        let mut service = Service::default();
        service.cache.insert(
            original.key(),
            Cached {
                loaded: Instant::now(),
                results,
            },
        );
        let mut next = original;
        next.generation = 2;
        next.game = Some(99);
        let cached = service.load(&next).unwrap();
        assert_eq!(cached.request, next);
        assert!(service.http.is_none());
    }

    #[test]
    fn invalid_provider_references_do_not_panic_or_become_statistics() {
        assert!(
            parse(
                "<script type=\"qwik/json\">{\"objs\":[]}</script>",
                &request()
            )
            .is_err()
        );
        assert_eq!(
            resolve(&[], &json!("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")),
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
        );
        assert_eq!(
            Request::new(1, Some(1), 20, "Nunu & Willump", Role::Jungle, "16.22")
                .unwrap()
                .slug,
            "nunu"
        );
        assert!(Request::new(1, Some(1), 22, "Ashe", Role::Bottom, "16/22").is_err());
    }
}
