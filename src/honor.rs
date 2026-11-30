use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, hash_map::RandomState};
use std::hash::BuildHasher;

#[derive(Default)]
pub struct Tracker {
    game: u64,
    sent: HashSet<String>,
    champions: HashMap<u64, String>,
    honored: Vec<String>,
    completed: Option<u64>,
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn text<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row[key].as_str().filter(|text| !text.is_empty())
}

fn available<'a>(ballot: &'a Value, sent: &HashSet<String>) -> Option<(u64, u64, Vec<&'a Value>)> {
    // A ballot can appear before its vote pool or player list is populated.
    // Missing data must not spend an invented vote or release Auto lobby.
    let budget = number(&ballot["votePool"]["votes"])?;
    let allies = ballot["eligibleAllies"].as_array()?;
    if allies.iter().any(|row| text(row, "puuid").is_none()) {
        return None;
    }
    let mut voted = sent.clone();
    if let Some(rows) = ballot["honoredPlayers"].as_array() {
        voted.extend(rows.iter().filter_map(|row| {
            text(row, "recipientPuuid")
                .or_else(|| text(row, "puuid"))
                .map(str::to_owned)
        }));
    }
    let remaining = budget.saturating_sub(voted.len() as u64);
    let options = allies
        .iter()
        .filter(|row| text(row, "puuid").is_some_and(|puuid| !voted.contains(puuid)))
        .collect();
    Some((budget, remaining, options))
}

impl Tracker {
    pub fn completed_game(&self) -> Option<u64> {
        self.completed
    }

    pub fn vote(
        &mut self,
        client: &mut Lcu,
        generation: u64,
        preferred: &[(String, String)],
    ) -> Result<Option<String>> {
        let ballot = match client.get(generation, "/lol-honor-v2/v1/ballot") {
            Ok(ballot) => ballot,
            Err(error) => {
                return Ok((self.game != 0 && self.completed != Some(self.game))
                    .then(|| format!("Auto honor: ballot unavailable ({error}); retrying")));
            }
        };
        let Some(game) = number(&ballot["gameId"]).filter(|id| *id > 0) else {
            if number(&ballot["gameId"]) == Some(0) && self.completed != Some(self.game) {
                self.game = 0;
                self.sent.clear();
                self.honored.clear();
            }
            return Ok(None);
        };
        if game != self.game {
            self.sent.clear();
            self.honored.clear();
            self.completed = None;
            self.game = game;
        }
        if self.completed == Some(game) {
            return Ok(None);
        }
        let Some((budget, mut remaining, mut options)) = available(&ballot, &self.sent) else {
            return Ok(None);
        };
        // The client initially publishes an empty list even for a game that will
        // have eligible allies. Wait for names or recorded votes before closing it.
        if options.is_empty() && remaining == budget {
            return Ok(None);
        }
        if remaining == 0 {
            self.completed = Some(game);
            return Ok(self.honored.is_empty().then(|| {
                if budget == 0 {
                    "Auto honor: no honor votes available for this game".into()
                } else {
                    "Auto honor: client already recorded honor for this game".into()
                }
            }));
        }
        if options.is_empty() {
            self.completed = Some(game);
            return Ok(self
                .honored
                .is_empty()
                .then(|| "Auto honor: client already recorded honor for this game".into()));
        }
        let random = RandomState::new();
        options.sort_by_cached_key(|row| {
            let puuid = text(row, "puuid").unwrap_or_default();
            let order = preferred
                .iter()
                .position(|(id, _)| id == puuid)
                .unwrap_or(usize::MAX);
            (order, random.hash_one(puuid))
        });
        let missing: Vec<_> = preferred
            .iter()
            .filter(|(id, _)| {
                !self.sent.contains(id)
                    && !ballot["eligibleAllies"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|row| text(row, "puuid") == Some(id.as_str()))
                    && !ballot["honoredPlayers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|row| {
                            text(row, "recipientPuuid").or_else(|| text(row, "puuid"))
                                == Some(id.as_str())
                        })
            })
            .map(|(_, name)| name.as_str())
            .collect();
        let mut failure = None;
        let mut accepted = Vec::new();
        for row in options {
            if remaining == 0 {
                break;
            }
            let Some(puuid) = text(row, "puuid").filter(|puuid| !self.sent.contains(*puuid)) else {
                continue;
            };
            let summoner = number(&row["summonerId"]).unwrap_or(0);
            let body =
                json!({"honorType":"HEART","summonerId":summoner,"puuid":puuid,"gameId":game});
            if let Err(error) = client.request(
                generation,
                Method::POST,
                "/lol-honor-v2/v1/honor-player",
                Some(&body),
            ) {
                failure = Some(error);
                break;
            }
            self.sent.insert(puuid.to_owned());
            accepted.push((row, puuid));
            remaining -= 1;
        }
        for (row, puuid) in accepted {
            let source = if preferred.iter().any(|(id, _)| id == puuid) {
                "pick"
            } else {
                "random"
            };
            let description = self.describe(client, generation, row, puuid);
            self.honored.push(format!("{description} [{source}]"));
        }
        if failure.is_none() {
            self.completed = Some(game);
        }
        let status = if self.honored.is_empty() {
            failure.map(|error| format!("Auto honor failed: {error}"))
        } else {
            let mut status = format!(
                "Honored {} of {budget}: {}",
                self.honored.len(),
                self.honored.join(", ")
            );
            if !missing.is_empty() {
                status.push_str(&format!(" | not on the ballot: {}", missing.join(", ")));
            }
            if let Some(error) = failure {
                status.push_str(&format!(" (stopped: {error})"));
            }
            Some(status)
        };
        Ok(status)
    }

    fn describe(&mut self, client: &mut Lcu, generation: u64, row: &Value, puuid: &str) -> String {
        let mut name = crate::stats::person(row).name;
        if name.is_empty() {
            name = crate::game::resolve_name(client, generation, puuid).unwrap_or_default();
        }
        if name.is_empty() {
            name = "teammate".into();
        }
        let champion = if let Some(name) = text(row, "championName") {
            Some(name.to_owned())
        } else if let Some(id) = number(&row["championId"]).filter(|id| *id > 0) {
            if self.champions.is_empty()
                && let Ok(catalog) =
                    client.get(generation, "/lol-game-data/assets/v1/champion-summary.json")
                && let Some(rows) = catalog.as_array()
            {
                self.champions = rows
                    .iter()
                    .filter_map(|row| Some((number(&row["id"])?, text(row, "name")?.to_owned())))
                    .collect();
            }
            Some(
                self.champions
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("Champion #{id}")),
            )
        } else {
            None
        };
        let position = ["assignedPosition", "position"]
            .into_iter()
            .filter_map(|key| text(row, key))
            .find_map(|position| match position.to_ascii_uppercase().as_str() {
                "TOP" => Some("TOP"),
                "JUNGLE" => Some("JUNGLE"),
                "MID" | "MIDDLE" => Some("MID"),
                "BOT" | "BOTTOM" => Some("ADC"),
                "SUPPORT" | "UTILITY" => Some("SUPPORT"),
                _ => None,
            });
        position
            .into_iter()
            .chain(champion.as_deref())
            .chain(std::iter::once(name.as_str()))
            .collect::<Vec<_>>()
            .join(" - ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_server_and_local_votes_and_respects_the_ballot_budget() {
        let mut ballot = json!({
            "eligibleAllies": [{"puuid":"a"}, {"puuid":"b"}, {"puuid":"c"}],
            "honoredPlayers": [{"recipientPuuid":"a"}],
            "votePool": {"votes":3}
        });
        let sent = HashSet::from(["b".to_owned()]);
        let (_, remaining, options) = available(&ballot, &sent).unwrap();
        assert_eq!(remaining, 1);
        assert_eq!(options.len(), 1);
        assert_eq!(options[0]["puuid"], "c");
        ballot["votePool"]["votes"] = json!(2);
        assert_eq!(available(&ballot, &sent).unwrap().1, 0);
    }

    #[test]
    fn feedback_resolves_champion_ids_and_keeps_every_successful_vote() {
        use crate::lcu::MockRequest;
        let ballot = json!({
            "gameId":42,
            "eligibleAllies":[
                {"puuid":"a","summonerId":1,"gameName":"First","tagLine":"TR1","championId":103,"assignedPosition":"MIDDLE"},
                {"puuid":"b","summonerId":2,"gameName":"Second","tagLine":"EUW","championName":"Nami","position":"UNSELECTED"}
            ],
            "votePool":{"votes":2}
        });
        let get = |endpoint, value| MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result: Ok(value),
        };
        let post = |puuid, summoner| MockRequest {
            method: Method::POST,
            endpoint: "/lol-honor-v2/v1/honor-player",
            body: Some(
                json!({"honorType":"HEART","summonerId":summoner,"puuid":puuid,"gameId":42}),
            ),
            result: Ok(Value::Null),
        };
        let mut lcu = Lcu::mocked([
            get("/lol-honor-v2/v1/ballot", ballot.clone()),
            post("a", 1),
            post("b", 2),
            get(
                "/lol-game-data/assets/v1/champion-summary.json",
                json!([{"id":103,"name":"Ahri"}]),
            ),
            get("/lol-honor-v2/v1/ballot", ballot),
        ]);
        let mut tracker = Tracker::default();
        let preferred = vec![
            ("missing".into(), "Absent#TR1".into()),
            ("a".into(), "First#TR1".into()),
        ];
        assert_eq!(
            tracker.vote(&mut lcu, 1, &preferred).unwrap().as_deref(),
            Some(
                "Honored 2 of 2: MID - Ahri - First#TR1 [pick], Nami - Second#EUW [random] | not on the ballot: Absent#TR1"
            )
        );
        assert!(tracker.vote(&mut lcu, 1, &preferred).unwrap().is_none());
        assert_eq!(tracker.completed_game(), Some(42));
        lcu.assert_mock_complete();
    }

    #[test]
    fn zero_vote_ballot_is_terminal_without_sending_an_artificial_vote() {
        let get = || crate::lcu::MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result: Ok(
                json!({"gameId":42,"eligibleAllies":[{"puuid":"a"}],"votePool":{"votes":0}}),
            ),
        };
        let mut client = Lcu::mocked([get(), get()]);
        let mut tracker = Tracker::default();
        assert_eq!(
            tracker.vote(&mut client, 1, &[]).unwrap().as_deref(),
            Some("Auto honor: no honor votes available for this game")
        );
        assert_eq!(tracker.completed_game(), Some(42));
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
        client.assert_mock_complete();
    }

    #[test]
    fn reports_preexisting_server_honor_once_without_claiming_a_local_submission() {
        for budget in [1, 3] {
            let get = || crate::lcu::MockRequest {
                method: Method::GET,
                endpoint: "/lol-honor-v2/v1/ballot",
                body: None,
                result: Ok(json!({
                    "gameId":42,"eligibleAllies":[{"puuid":"a"}],
                    "honoredPlayers":[{"recipientPuuid":"a"}],"votePool":{"votes":budget}
                })),
            };
            let mut client = Lcu::mocked([get(), get()]);
            let mut tracker = Tracker::default();
            assert_eq!(
                tracker.vote(&mut client, 1, &[]).unwrap().as_deref(),
                Some("Auto honor: client already recorded honor for this game")
            );
            assert_eq!(tracker.completed_game(), Some(42));
            assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
            client.assert_mock_complete();
        }
    }

    #[test]
    fn incomplete_ballot_neither_sends_a_vote_nor_releases_auto_lobby() {
        use crate::lcu::MockRequest;
        let incomplete = [
            json!({"gameId":42}),
            json!({"gameId":42,"eligibleAllies":[]}),
            json!({"gameId":42,"votePool":{"votes":1}}),
            json!({"gameId":42,"eligibleAllies":[{}],"votePool":{"votes":1}}),
        ];
        let mut steps: Vec<_> = incomplete
            .into_iter()
            .map(|ballot| MockRequest {
                method: Method::GET,
                endpoint: "/lol-honor-v2/v1/ballot",
                body: None,
                result: Ok(ballot),
            })
            .collect();
        steps.extend([
            MockRequest {
                method: Method::GET,
                endpoint: "/lol-honor-v2/v1/ballot",
                body: None,
                result: Ok(json!({
                    "gameId":42,
                    "eligibleAllies":[{"puuid":"a","summonerId":1,"gameName":"First","tagLine":"TR1","championName":"Ahri"}],
                    "votePool":{"votes":1}
                })),
            },
            MockRequest {
                method: Method::POST,
                endpoint: "/lol-honor-v2/v1/honor-player",
                body: Some(json!({"honorType":"HEART","summonerId":1,"puuid":"a","gameId":42})),
                result: Ok(Value::Null),
            },
        ]);
        let mut client = Lcu::mocked(steps);
        let mut tracker = Tracker::default();
        for _ in 0..4 {
            assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
            assert_eq!(tracker.completed_game(), None);
        }
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_some());
        assert_eq!(tracker.completed_game(), Some(42));
        client.assert_mock_complete();
    }

    #[test]
    fn partial_failure_keeps_honor_open_and_retries_only_the_unsent_target() {
        use crate::lcu::MockRequest;
        let ballot = json!({
            "gameId":42,
            "eligibleAllies":[
                {"puuid":"a","summonerId":1,"gameName":"First","tagLine":"TR1","championName":"Ahri"},
                {"puuid":"b","summonerId":2,"gameName":"Second","tagLine":"TR1","championName":"Nami"}
            ],
            "votePool":{"votes":2}
        });
        let get = || MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result: Ok(ballot.clone()),
        };
        let post = |puuid, summoner, result| MockRequest {
            method: Method::POST,
            endpoint: "/lol-honor-v2/v1/honor-player",
            body: Some(
                json!({"honorType":"HEART","summonerId":summoner,"puuid":puuid,"gameId":42}),
            ),
            result,
        };
        let mut client = Lcu::mocked([
            get(),
            post("a", 1, Ok(Value::Null)),
            post("b", 2, Err("Client returned HTTP 500".into())),
            get(),
            post("b", 2, Ok(Value::Null)),
        ]);
        let mut tracker = Tracker::default();
        let preferred = [("a".into(), "First#TR1".into())];
        assert!(
            tracker
                .vote(&mut client, 1, &preferred)
                .unwrap()
                .unwrap()
                .contains("stopped: Client returned HTTP 500")
        );
        assert_eq!(tracker.completed_game(), None);
        assert!(
            tracker
                .vote(&mut client, 1, &preferred)
                .unwrap()
                .unwrap()
                .contains("Honored 2 of 2")
        );
        assert_eq!(tracker.completed_game(), Some(42));
        client.assert_mock_complete();
    }

    #[test]
    fn ballot_read_failure_reports_pending_honor_without_releasing_auto_lobby() {
        use crate::lcu::MockRequest;
        let get = |result| MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result,
        };
        let mut client = Lcu::mocked([
            get(Err("Client returned HTTP 404".into())),
            get(Ok(json!({"gameId":42}))),
            get(Err("Client returned HTTP 500".into())),
            get(Ok(
                json!({"gameId":42,"eligibleAllies":[{"puuid":"a"}],"votePool":{"votes":0}}),
            )),
            get(Err("Client returned HTTP 404".into())),
        ]);
        let mut tracker = Tracker::default();
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
        assert_eq!(
            tracker.vote(&mut client, 1, &[]).unwrap().as_deref(),
            Some("Auto honor: ballot unavailable (Client returned HTTP 500); retrying")
        );
        assert_eq!(tracker.completed_game(), None);
        assert_eq!(
            tracker.vote(&mut client, 1, &[]).unwrap().as_deref(),
            Some("Auto honor: no honor votes available for this game")
        );
        assert_eq!(tracker.completed_game(), Some(42));
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
        client.assert_mock_complete();
    }

    #[test]
    fn client_ballot_reset_discards_pending_game_error_context() {
        use crate::lcu::MockRequest;
        let get = |result| MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result,
        };
        let mut client = Lcu::mocked([
            get(Ok(json!({"gameId":42}))),
            get(Ok(json!({"gameId":0}))),
            get(Err("Client returned HTTP 404".into())),
        ]);
        let mut tracker = Tracker::default();
        for _ in 0..3 {
            assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
            assert_eq!(tracker.completed_game(), None);
        }
        client.assert_mock_complete();
    }

    #[test]
    fn initially_empty_player_list_does_not_complete_honor_before_allies_arrive() {
        use crate::lcu::MockRequest;
        let get = |ballot| MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result: Ok(ballot),
        };
        let mut client = Lcu::mocked([
            get(json!({
                "gameId":42,"eligibleAllies":[],"eligibleOpponents":[],
                "honoredPlayers":[],"votePool":{"votes":0}
            })),
            get(json!({
                "gameId":42,"eligibleAllies":[],"eligibleOpponents":[],
                "honoredPlayers":[],"votePool":{"votes":1}
            })),
            get(json!({
                "gameId":42,
                "eligibleAllies":[{"puuid":"a","summonerId":1,"gameName":"First","tagLine":"TR1","championName":"Ahri"}],
                "eligibleOpponents":[],"honoredPlayers":[],"votePool":{"votes":1}
            })),
            MockRequest {
                method: Method::POST,
                endpoint: "/lol-honor-v2/v1/honor-player",
                body: Some(json!({"honorType":"HEART","summonerId":1,"puuid":"a","gameId":42})),
                result: Ok(Value::Null),
            },
        ]);
        let mut tracker = Tracker::default();
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
        assert_eq!(tracker.completed_game(), None);
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_none());
        assert_eq!(tracker.completed_game(), None);
        assert!(tracker.vote(&mut client, 1, &[]).unwrap().is_some());
        assert_eq!(tracker.completed_game(), Some(42));
        client.assert_mock_complete();
    }
}
