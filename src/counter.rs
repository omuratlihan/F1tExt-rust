pub mod fixture;
mod identifiers;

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
    slug: &'static str,
    // Unique within the view session, including A -> B -> A and manual retry.
    // Public matchup data can still be shared across attempts.
    pub attempt: u64,
}

impl Request {
    pub fn new(
        generation: u64,
        game: Option<u64>,
        enemy: u64,
        // Keep the existing caller contract, but never interpret a UI label as identity.
        _display_label: &str,
        role: Role,
        patch: &str,
    ) -> Result<Self, &'static str> {
        let version = crate::patch::prefix(patch).ok_or("Invalid Counter patch")?;
        if enemy == 0 {
            return Err("Missing champion ID");
        }
        let slug = identifiers::slug(enemy).ok_or("Unsupported champion ID")?;
        Ok(Self {
            generation,
            game,
            enemy,
            role,
            patch: version,
            slug,
            attempt: 0,
        })
    }

    fn key(&self) -> Key {
        Key {
            enemy: self.enemy,
            slug: self.slug,
            role: self.role,
            patch: self.patch.clone(),
        }
    }

    pub fn source_url(&self) -> String {
        let mut url = reqwest::Url::parse("https://lolalytics.com").expect("fixed HTTPS origin");
        url.path_segments_mut()
            .expect("hierarchical URL")
            .extend(["lol", self.slug, "counters", ""]);
        url.query_pairs_mut()
            .append_pair("lane", self.role.lane())
            .append_pair("vslane", self.role.lane())
            .append_pair("tier", "all")
            .append_pair("patch", &self.patch);
        url.into()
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
    slug: &'static str,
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
        self.load_with(request, Self::fetch)
    }

    fn load_with(
        &mut self,
        request: &Request,
        fetch: impl FnOnce(&mut Self, &Request) -> Result<Vec<u8>, String>,
    ) -> Result<Results, String> {
        self.cache
            .retain(|_, entry| entry.loaded.elapsed() < CACHE_LIFETIME);
        let key = request.key();
        if let Some(cached) = self.cache.get(&key) {
            let mut results = cached.results.clone();
            results.request = request.clone();
            return Ok(results);
        }
        let bytes = fetch(self, request)?;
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

    fn fetch(&mut self, request: &Request) -> Result<Vec<u8>, String> {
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
        Ok(bytes)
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
    let mut contexts = pool
        .iter()
        .filter(|value| value.get("vsLane").is_some() && value.get("page").is_some());
    let nav = contexts
        .next()
        .ok_or("Counter statistics context missing")?;
    let field = |key: &str| resolve(pool, &nav[key]).as_str().unwrap_or_default();
    if contexts.next().is_some()
        || resolve(pool, &nav["cid"]).as_u64() != Some(request.enemy)
        || (nav.get("champion").is_some() && field("champion") != request.slug)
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
        let Some(champion) = resolve(pool, &entry["cid"])
            .as_u64()
            .filter(|&id| identifiers::slug(id).is_some())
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

    #[test]
    fn localized_labels_cannot_choose_the_provider_path() {
        // Riot Data Dragon 16.24.1 en_US, fr_FR, ko_KR. Last two are
        // synthetic colliding labels, as distinct from observed translations.
        for (enemy, label, slug) in [
            (11, "Maître Yi", "masteryi"),
            (11, "Master Yi", "masteryi"),
            (22, "애쉬", "ashe"),
            (22, "Ashe", "ashe"),
            (22, "#22", "ashe"),
            (20, "Nunu & Willump", "nunu"),
            (62, "오공", "wukong"),
            (888, "Renata Glasc", "renata"),
            (145, "Kai'Sa", "kaisa"),
            (22, "A'she", "ashe"),
            (51, "Ashe", "caitlyn"),
        ] {
            let request = Request::new(1, Some(42), enemy, label, Role::Bottom, "16.24.1").unwrap();
            assert_eq!(
                request.source_url(),
                format!(
                    "https://lolalytics.com/lol/{slug}/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.24"
                ),
                "{enemy} {label}"
            );
        }
    }

    fn page() -> String {
        page_with(|_| {})
    }

    fn page_with(change: impl FnOnce(&mut Vec<Value>)) -> String {
        let mut body = json!({"objs":[
                {"cid":22,"page":"1","mode":"2","lane":"3","vsLane":"3","tier":"4","region":"4","patch":"5"},
                "counters", "ranked", "bottom", "all", "16.22",
                {"cid":51,"vsWr":46.0,"d2":-2.0,"n":10000},
                {"cid":222,"vsWr":30.0,"d2":-10.0,"n":201},
                {"cid":110,"vsWr":54.0,"d2":3.0,"n":20000},
                {"cid":202,"vsWr":44.0,"d2":-5.0,"n":100},
                {"cid":21,"vsWr":48.0,"d2":-1.0,"n":5000}
        ]});
        change(body["objs"].as_array_mut().unwrap());
        format!("<script type=\"qwik/json\">{body}</script>")
    }

    #[test]
    fn untrusted_labels_and_invalid_ids_cannot_override_the_counter_origin_or_query() {
        for name in [
            "",
            "..",
            "/lol/vi",
            "A?x=1#",
            "https://example.org",
            "Ａshe",
            "x\0\n",
        ] {
            let build = |id| Request::new(5, None, id, name, Role::Middle, "16.24.2.123456");
            let url = build(22).unwrap().source_url();
            assert_eq!(
                url,
                "https://lolalytics.com/lol/ashe/counters/?lane=middle&vslane=middle&tier=all&patch=16.24"
            );
            assert_eq!(build(0).unwrap_err(), "Missing champion ID");
            for id in [9999, u64::MAX] {
                assert_eq!(build(id).unwrap_err(), "Unsupported champion ID");
            }
        }
        for patch in ["16.24#frag", "16.24?a", "16.24/..", "16.24\n", "16.２４"] {
            assert!(Request::new(5, None, 22, "Ashe", Role::Middle, patch).is_err());
        }
    }

    #[test]
    fn public_cache_shares_locales_and_rebinds_attempts_but_keeps_matchups_distinct() {
        let mut service = Service::default();
        let mut sent = Vec::new();
        for (attempt, enemy, label, role, patch) in [
            (1, 22, "Ashe", Role::Bottom, "16.22.1"),
            (2, 22, "애쉬", Role::Bottom, "16.22.2"),
            (3, 11, "Ashe", Role::Bottom, "16.22"),
            (4, 22, "Ashe", Role::Bottom, "16.23"),
            (5, 22, "Ashe", Role::Top, "16.23"),
        ] {
            let mut r =
                Request::new(attempt, Some(50 + attempt), enemy, label, role, patch).unwrap();
            r.attempt = attempt;
            let result = service
                .load_with(&r, |_, req| {
                    sent.push(req.source_url());
                    Ok(page_with(|p| {
                        p[0]["cid"] = json!(enemy);
                        p[3] = json!(role.lane());
                        p[5] = json!(req.patch);
                    })
                    .into_bytes())
                })
                .unwrap();
            assert_eq!(result.request, r);
            assert_eq!(result.source_url, r.source_url());
            assert!(!result.rows.is_empty());
        }
        assert_eq!(
            sent,
            [
                "https://lolalytics.com/lol/ashe/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.22",
                "https://lolalytics.com/lol/masteryi/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.22",
                "https://lolalytics.com/lol/ashe/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.23",
                "https://lolalytics.com/lol/ashe/counters/?lane=top&vslane=top&tier=all&patch=16.23",
            ]
        );
        assert!(service.http.is_none());
    }

    #[test]
    fn provider_context_must_agree_and_recommendations_require_known_integer_ids() {
        let mut service = Service::default();
        let r = request();
        for invalid in [
            page_with(|p| p[0]["cid"] = json!(51)),
            page_with(|p| p[0]["champion"] = json!("caitlyn")),
            page_with(|p| p[0]["champion"] = json!("../ashe")),
            page_with(|p| p[0]["vsLane"] = json!("2")),
            page_with(|p| p[0]["tier"] = json!("2")),
            page_with(|p| p.push(p[0].clone())),
        ] {
            assert!(
                service
                    .load_with(&r, |_, _| Ok(invalid.into_bytes()))
                    .unwrap_err()
                    .contains("different champion")
            );
            assert!(service.cache.is_empty());
        }
        // Exercise one-level base-36 references as used by Qwik.
        let data = page_with(|p| {
            p.extend([json!(22), json!("ashe"), json!(51)]);
            p[0]["cid"] = json!("b");
            p[0]["champion"] = json!("c");
            p[0]["champName"] = json!("애쉬");
            p[6]["cid"] = json!("d");
            p[7]["cid"] = json!(9001);
            p[10]["cid"] = json!(21.5);
        });
        let result = parse(&data, &r).unwrap();
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0].champion, 51);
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
