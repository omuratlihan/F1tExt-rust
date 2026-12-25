use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};

const REQUESTS: &str = "/lol-chat/v2/friend-requests";
const FRIENDS: &str = "/lol-chat/v1/friends";
const GROUPS: &str = "/lol-chat/v1/friend-groups";
const EVENTS: &str = "/lol-event-hub/v1/events";

pub const LOOT: [(&str, &str); 10] = [
    ("Champion shards", "CHAMPION_RENTAL"),
    ("Champion permanents", "CHAMPION"),
    ("Skin shards", "CHAMPION_SKIN_RENTAL"),
    ("Skin permanents", "CHAMPION_SKIN"),
    ("Eternals", "STATSTONE_SHARD"),
    ("Ward shards", "WARD_SKIN_RENTAL"),
    ("Ward permanents", "WARD_SKIN"),
    ("Emotes", "EMOTE"),
    ("Icons", "SUMMONER_ICON"),
    ("Companions", "COMPANION"),
];

pub enum Action {
    FriendRequests(bool),
    LoadGroups,
    RemoveGroup(u64, String),
    ClaimEvents,
    Disenchant(usize),
    Refund(String),
    RiotId(String, String),
}

fn load_groups(lcu: &mut Lcu, generation: u64) -> Result<Vec<(u64, String)>> {
    let payload = lcu.get(generation, GROUPS)?;
    let mut groups: Vec<_> = rows(&payload)?
        .iter()
        .filter_map(|row| Some((id(&row["id"])?.parse().ok()?, row["name"].as_str()?.into())))
        .collect();
    groups.sort_by_key(|(id, _)| *id);
    Ok(groups)
}

fn route(base: &str, segments: &[&str]) -> Result<String> {
    let mut url = reqwest::Url::parse(&format!("https://localhost{base}"))
        .map_err(|_| "Invalid local route")?;
    url.path_segments_mut()
        .map_err(|_| "Invalid local route")?
        .extend(segments.iter().copied());
    Ok(url.path().into())
}

fn rows(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "Invalid list returned by client".into())
}

fn report(succeeded: u64, total: u64, error: Option<String>, label: &str) -> String {
    let summary = format!("{label}: {succeeded}/{total}");
    if let Some(error) = error {
        format!("{summary} ({error})")
    } else {
        summary
    }
}

fn id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|id| id.to_string()))
}

pub fn run(
    lcu: &mut Lcu,
    generation: u64,
    groups: &mut Vec<(u64, String)>,
    details: &mut String,
    action: Action,
) -> Result<String> {
    if !matches!(action, Action::LoadGroups) {
        details.clear();
    }
    match action {
        Action::LoadGroups => {
            groups.clear();
            *groups = load_groups(lcu, generation)?;
            Ok(String::new())
        }
        Action::FriendRequests(_) | Action::RemoveGroup(..) => {
            let (path, filter, key, method, body, label) = match action {
                Action::FriendRequests(true) => (
                    REQUESTS,
                    None,
                    "puuid",
                    Method::PUT,
                    Some(json!({"direction":"both"})),
                    "Accept friend requests acknowledged",
                ),
                Action::FriendRequests(false) => (
                    REQUESTS,
                    None,
                    "puuid",
                    Method::DELETE,
                    None,
                    "Delete friend requests acknowledged",
                ),
                Action::RemoveGroup(group, name) => {
                    // A refresh or reused group ID must not redirect a
                    // destructive action to a different folder.
                    groups.clear();
                    *groups = load_groups(lcu, generation)?;
                    let mut matches = groups.iter().filter(|(id, _)| *id == group);
                    if !matches.next().is_some_and(|(_, current)| *current == name)
                        || matches.next().is_some()
                    {
                        return Err(
                            "Friend folder changed. Select it again before removing friends."
                                .into(),
                        );
                    }
                    (
                        FRIENDS,
                        Some(group),
                        "pid",
                        Method::DELETE,
                        None,
                        "Friend removal requests acknowledged",
                    )
                }
                _ => unreachable!(),
            };
            let payload = lcu.get(generation, path)?;
            let targets: std::collections::BTreeSet<_> = rows(&payload)?
                .iter()
                .filter(|row| {
                    filter.is_none_or(|group| {
                        id(&row["groupId"]).and_then(|id| id.parse().ok()) == Some(group)
                    })
                })
                .filter_map(|row| id(&row[key]))
                .collect();
            let mut succeeded = 0;
            let mut last_error = None;
            for target in &targets {
                match lcu.request(
                    generation,
                    method.clone(),
                    &route(path, &[target])?,
                    body.as_ref(),
                ) {
                    Ok(_) => succeeded += 1,
                    Err(error) => {
                        let changed = error == "Client connection changed";
                        last_error = Some(error);
                        if changed {
                            break;
                        }
                    }
                }
            }
            Ok(report(succeeded, targets.len() as u64, last_error, label))
        }
        Action::ClaimEvents => {
            let payload = lcu.get(generation, EVENTS)?;
            let list = rows(if payload.is_array() {
                &payload
            } else {
                &payload["events"]
            })?;
            if list.is_empty() {
                return Ok("No active events".into());
            }
            let mut claimed = 0;
            let mut skipped = 0;
            let mut unknown_fields = None;
            let mut last_error = None;
            for event in list {
                let event_id = id(event).or_else(|| {
                    ["id", "eventId", "name", "eventName", "seriesId", "trackId"]
                        .into_iter()
                        .find_map(|key| id(&event[key]))
                });
                if let Some(event_id) = event_id {
                    let path = route(EVENTS, &[&event_id, "reward-track", "claim-all"])?;
                    match lcu.request(generation, Method::POST, &path, None) {
                        Ok(_) => claimed += 1,
                        Err(error) => {
                            use std::fmt::Write;
                            let _ = writeln!(details, "{event_id}: {error}");
                            last_error = Some(error);
                        }
                    }
                } else {
                    skipped += 1;
                    if unknown_fields.is_none() {
                        unknown_fields = event.as_object().map(|event| {
                            event
                                .keys()
                                .map(String::as_str)
                                .collect::<Vec<_>>()
                                .join(", ")
                        });
                    }
                }
            }
            let mut message = report(
                claimed,
                list.len() as u64,
                last_error,
                "Reward claim requests acknowledged",
            );
            if skipped > 0 {
                use std::fmt::Write;
                let _ = write!(message, " | {skipped} without a usable ID");
                if let Some(fields) = unknown_fields {
                    let _ = writeln!(details, "Fields present on an event: {fields}");
                }
            }
            if let Ok(missions) = lcu.get(generation, "/lol-missions/v1/missions")
                && let Ok(list) = rows(if missions.is_array() {
                    &missions
                } else {
                    &missions["missions"]
                })
            {
                let open = list
                    .iter()
                    .filter(|mission| {
                        matches!(
                            mission["status"].as_str(),
                            Some("AVAILABLE" | "IN_PROGRESS")
                        )
                    })
                    .count();
                message.push_str(&format!(" | {open} open missions"));
            }
            Ok(message)
        }
        Action::Disenchant(kind) => {
            let (label, prefix) = LOOT[kind];
            let payload = lcu.get(generation, "/lol-loot/v1/player-loot-map")?;
            let map = payload.as_object().ok_or("Loot unavailable")?;
            let mut succeeded = 0;
            let mut total = 0;
            let mut last_error = None;
            for (name, item) in map {
                let matches = name
                    .strip_prefix(prefix)
                    .and_then(|tail| tail.strip_prefix('_'))
                    .is_some_and(|tail| {
                        !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit())
                    });
                if !matches {
                    continue;
                }
                let count = item["count"].as_i64().unwrap_or(1).max(0) as u64;
                let Some(recipe_type) = item["type"]
                    .as_str()
                    .filter(|value| !value.is_empty() && count > 0)
                else {
                    continue;
                };
                let suffix = if prefix == "STATSTONE_SHARD" {
                    "DISENCHANT"
                } else {
                    "disenchant"
                };
                let recipe = format!("{recipe_type}_{suffix}");
                let path = route("/lol-loot/v1/recipes", &[&recipe, "craft"])?;
                total += count;
                match lcu.request(
                    generation,
                    Method::POST,
                    &format!("{path}?repeat={count}"),
                    Some(&json!([name])),
                ) {
                    Ok(_) => succeeded += count,
                    Err(error) => last_error = Some(error),
                }
            }
            Ok(report(
                succeeded,
                total,
                last_error,
                &format!("Disenchant requests acknowledged for {label}"),
            ))
        }
        Action::Refund(player) => refund(lcu, generation, &player, details),
        Action::RiotId(name, tag) => {
            let (name, tag) = (name.trim(), tag.trim());
            if name.is_empty() || tag.is_empty() || name.contains('#') || tag.contains('#') {
                return Err("Enter the game name and tag separately".into());
            }
            let response = lcu.request(
                generation,
                Method::POST,
                "/lol-summoner/v1/save-alias",
                Some(&json!({"gameName":name,"tagLine":tag})),
            )?;
            if !response.is_null() {
                *details = serde_json::to_string_pretty(&response).unwrap_or_default();
            }
            Ok(format!("Riot ID change accepted: {name}#{tag}"))
        }
    }
}

fn store_url(address: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(address).map_err(|_| "Invalid store URL")?;
    let allowed = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url
            .host_str()
            .is_some_and(|host| host.ends_with(".lol.sgp.pvp.net"));
    if !allowed {
        return Err("Store host is outside the Riot League store domain".into());
    }
    Ok(url)
}

#[derive(Debug, PartialEq, Eq)]
struct PurchaseOwner {
    account: u64,
    summoner: u64,
}

fn numeric_id(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|id| *id > 0)
}

impl PurchaseOwner {
    fn read(lcu: &mut Lcu, generation: u64, player: &str) -> Result<Self> {
        let session = lcu.get(generation, "/lol-login/v1/session")?;
        if player.trim().is_empty() || session["puuid"].as_str() != Some(player) {
            return Err("Player changed or unavailable. Refund cancelled.".into());
        }
        Ok(Self {
            account: numeric_id(&session["accountId"]).ok_or("Login account unavailable")?,
            summoner: numeric_id(&session["summonerId"]).ok_or("Summoner unavailable")?,
        })
    }

    fn verify(&self, current: &Self, history: &Value) -> Result<()> {
        if self != current || numeric_id(&history["player"]["accountId"]) != Some(self.account) {
            return Err("Purchase account changed or unavailable. Refund cancelled.".into());
        }
        Ok(())
    }
}

fn refund(lcu: &mut Lcu, generation: u64, player: &str, details: &mut String) -> Result<String> {
    let owner = PurchaseOwner::read(lcu, generation, player)?;
    let store = lcu.get(generation, "/lol-store/v1/getStoreUrl")?;
    let mut url = store_url(store.as_str().ok_or("Store URL unavailable")?)?;
    let token = lcu.get(generation, "/lol-rso-auth/v1/authorization/access-token")?;
    let token = token["token"]
        .as_str()
        .filter(|token| !token.is_empty())
        .ok_or("Store token unavailable")?;
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|_| "Could not initialize store request")?;
    let base = url.path().trim_end_matches('/').to_owned();
    url.set_path(&format!("{base}/storefront/v3/history/purchase"));
    let history = client
        .get(url.clone())
        .bearer_auth(token)
        .send()
        .map_err(|_| "Could not read purchase history")?
        .error_for_status()
        .map_err(|_| "Store rejected the purchase history request")?
        .json::<Value>()
        .map_err(|_| "Invalid purchase history")?;
    let transaction = &history["transactions"][0];
    let transaction_id = id(&transaction["transactionId"]).ok_or("No purchase available")?;
    let inventory_type = transaction["inventoryType"]
        .as_str()
        .filter(|ty| !ty.is_empty())
        .ok_or("Purchase type unavailable")?;
    owner.verify(&PurchaseOwner::read(lcu, generation, player)?, &history)?;
    url.set_path(&format!("{base}/storefront/v3/refund"));
    let response = client
        .post(url)
        .bearer_auth(token)
        .json(&json!({
            "accountId": owner.account, "transactionId": transaction_id,
            "inventoryType": inventory_type,
            "language": "en_US"
        }))
        .send()
        .map_err(
            |_| "Refund outcome unknown. Check purchase history before requesting another refund.",
        )?;
    if !response.status().is_success() {
        let outcome = crate::automation::Outcome::http(response.status().as_u16());
        return Err(format!(
            "Refund {}. Check purchase history.",
            outcome.message()
        ));
    }
    if let Ok(response) = response.json::<Value>()
        && !response.is_null()
    {
        *details = serde_json::to_string_pretty(&response).unwrap_or_default();
    }
    Ok("Store accepted the refund request".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refund_requires_matching_player_and_store_account_not_summoner_id() {
        use crate::lcu::MockRequest;
        let login = |session| MockRequest {
            method: Method::GET,
            endpoint: "/lol-login/v1/session",
            body: None,
            result: Ok(session),
        };
        let current = json!({"puuid":"fixture","accountId":"31","summonerId":48});
        for (player, session) in [
            ("", current.clone()),
            ("other", current.clone()),
            ("fixture", json!({"puuid":"fixture","summonerId":48})),
            (
                "fixture",
                json!({"puuid":"fixture","accountId":"0","summonerId":48}),
            ),
        ] {
            let mut lcu = Lcu::mocked([login(session)]);
            assert!(refund(&mut lcu, 1, player, &mut String::new()).is_err());
            lcu.assert_mock_complete();
        }
        let mut lcu = Lcu::mocked([login(current)]);
        let owner = PurchaseOwner::read(&mut lcu, 1, "fixture").unwrap();
        let history = json!({"player":{"accountId":31}});
        assert!(owner.verify(&owner, &history).is_ok());
        for mismatch in [json!(48), json!("different"), Value::Null, json!(0)] {
            assert!(
                owner
                    .verify(&owner, &json!({"player":{"accountId":mismatch}}))
                    .is_err()
            );
        }
        for changed in [
            PurchaseOwner {
                account: 32,
                summoner: 48,
            },
            PurchaseOwner {
                account: 31,
                summoner: 49,
            },
        ] {
            assert!(owner.verify(&changed, &history).is_err());
        }
        lcu.assert_mock_complete();
    }

    #[test]
    fn folder_removal_requires_the_confirmed_name_and_unique_id() {
        use crate::lcu::MockRequest;
        for list in [
            json!([]),
            json!([{"id":7,"name":"Changed"}]),
            json!([{"id":7,"name":"Chosen"},{"id":7,"name":"Changed"}]),
        ] {
            let mut lcu = Lcu::mocked([MockRequest {
                method: Method::GET,
                endpoint: GROUPS,
                body: None,
                result: Ok(list),
            }]);
            let mut groups = vec![(7, "Chosen".into())];
            let error = run(
                &mut lcu,
                1,
                &mut groups,
                &mut String::new(),
                Action::RemoveGroup(7, "Chosen".into()),
            )
            .unwrap_err();
            assert!(error.contains("folder changed"));
            lcu.assert_mock_complete();
        }
    }

    #[test]
    fn event_claim_reports_unknown_ids_failed_tracks_and_open_missions() {
        use crate::lcu::MockRequest;

        let mut lcu = Lcu::mocked([
            MockRequest {
                method: Method::GET,
                endpoint: EVENTS,
                body: None,
                result: Ok(json!({"events":[{"eventId":"valid"},{"season":12}]})),
            },
            MockRequest {
                method: Method::POST,
                endpoint: "/lol-event-hub/v1/events/valid/reward-track/claim-all",
                body: None,
                result: Err("Client returned HTTP 409".into()),
            },
            MockRequest {
                method: Method::GET,
                endpoint: "/lol-missions/v1/missions",
                body: None,
                result: Ok(json!([{"status":"AVAILABLE"},{"status":"COMPLETE"}])),
            },
        ]);
        let generation = lcu.generation;
        let mut details = String::new();
        let notice = run(
            &mut lcu,
            generation,
            &mut Vec::new(),
            &mut details,
            Action::ClaimEvents,
        )
        .unwrap();
        assert!(notice.contains("0/2"));
        assert!(notice.contains("1 without a usable ID"));
        assert!(notice.contains("1 open missions"));
        assert!(details.contains("valid: Client returned HTTP 409"));
        assert!(details.contains("Fields present on an event: season"));
        lcu.assert_mock_complete();
    }

    #[test]
    fn store_credentials_can_only_go_to_https_league_store_hosts() {
        assert!(store_url("https://tr-red.lol.sgp.pvp.net").is_ok());
        for invalid in [
            "http://tr-red.lol.sgp.pvp.net",
            "https://tr-red.lol.sgp.pvp.net.example.org",
            "https://tr-red.lol.sgp.pvp.net@localhost",
            "https://tr-red.lol.sgp.pvp.net:1443",
        ] {
            assert!(store_url(invalid).is_err());
        }
    }
}
