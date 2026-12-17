use crate::automation::Outcome;
use crate::lcu::Lcu;
#[cfg(test)]
use crate::lcu::Result;
use crate::postgame::Turn;
#[cfg(test)]
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, hash_map::RandomState};
use std::hash::BuildHasher;

#[derive(Default)]
pub struct Tracker {
    dispatched: crate::postgame::Attempts,
    game: u64,
    sent: HashSet<String>,
    recorded: HashSet<String>,
    observed: bool,
    champions: HashMap<u64, String>,
    honored: Vec<String>,
    completed: Option<u64>,
    receipt: Option<String>,
    closed: bool,
    blocked: Option<Outcome>,
    unsent: u8,
}

pub fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let digits = value.as_str()?;
        digits
            .bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| digits.parse().ok())?
    })
}

fn text<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row[key]
        .as_str()
        .filter(|text| !text.is_empty() && text.trim() == *text)
}

fn recorded(ballot: &Value) -> Option<HashSet<String>> {
    let mut recipients = HashSet::new();
    if let Some(history) = ballot.get("honoredPlayers") {
        for row in history.as_array()? {
            let id = match (row.get("recipientPuuid"), row.get("puuid")) {
                (Some(a), Some(b)) if a != b => return None,
                (Some(_), _) => text(row, "recipientPuuid")?,
                _ => text(row, "puuid")?,
            };
            recipients.insert(id.to_owned());
        }
    }
    Some(recipients)
}

fn available<'a>(ballot: &'a Value, sent: &HashSet<String>) -> Option<(u64, u64, Vec<&'a Value>)> {
    // A ballot can appear before its vote pool or player list is populated.
    // Missing data must not spend an invented vote or release Auto lobby.
    let budget = number(&ballot["votePool"]["votes"])?;
    let allies = ballot["eligibleAllies"].as_array()?;
    if allies.iter().any(|row| text(row, "puuid").is_none())
        || ballot.get("eligibleOpponents").is_some_and(|rows| {
            rows.as_array()
                .is_none_or(|rows| rows.iter().any(|row| text(row, "puuid").is_none()))
        })
    {
        return None;
    }
    let mut voted = recorded(ballot)?;
    voted.extend(sent.iter().cloned());
    let remaining = budget.saturating_sub(voted.len() as u64);
    let options = allies
        .iter()
        .filter(|row| text(row, "puuid").is_some_and(|puuid| !voted.contains(puuid)))
        .collect();
    Some((budget, remaining, options))
}

// Preserve the two local exit conventions. Neither an absent ID nor an
// empty player list for an active game identifies a closed ballot.
fn allows_exit(ballot: &Value, game: u64, phase: &str, automatic: bool) -> bool {
    if available(ballot, &HashSet::new()).is_none() {
        return false;
    }
    let empty = ballot["eligibleAllies"]
        .as_array()
        .is_some_and(Vec::is_empty);
    match number(&ballot["gameId"]) {
        Some(0) => {
            phase == "EndOfGame"
                && empty
                && ballot["eligibleOpponents"]
                    .as_array()
                    .is_none_or(Vec::is_empty)
        }
        Some(id) => {
            !automatic && id == game && ballot["votePool"]["votes"].as_u64() == Some(0) && !empty
        }
        None => false,
    }
}

impl Tracker {
    pub fn change_player(&mut self, player: &str) {
        *self = Self {
            dispatched: self.dispatched.switch(player),
            ..Default::default()
        };
    }

    pub fn completed_game(&self) -> Option<u64> {
        self.completed
    }

    #[cfg(test)]
    pub fn with_receipt(completed: Option<u64>) -> Self {
        Self {
            completed,
            ..Default::default()
        }
    }

    pub fn acknowledged(&self, game: u64) -> bool {
        self.completed == Some(game) && !self.observed
    }

    // Both readers can see the history change between polls. A remembered
    // recipient can veto an action, but cannot establish current completion.
    pub fn remember(&mut self, game: u64, ballot: &Value) -> bool {
        if number(&ballot["gameId"]) != Some(game) {
            return false;
        }
        self.select_game(game);
        let Some(recipients) = recorded(ballot) else {
            return false;
        };
        let consistent = self.recorded.is_subset(&recipients);
        self.recorded.extend(recipients);
        if !self.recorded.is_empty() {
            self.dispatched.record(game);
        }
        consistent
    }

    pub fn permits_exit(
        &mut self,
        game: u64,
        ballot: &Value,
        phase: &str,
        automatic: bool,
    ) -> bool {
        if number(&ballot["gameId"]) == Some(game) && !self.remember(game, ballot) {
            return false;
        }
        if self.observed && self.completed == Some(game) {
            self.completed = self.still_finished(game, ballot).then_some(game);
            if self.completed.is_some() {
                return true;
            }
        }
        allows_exit(ballot, game, phase, automatic)
    }

    fn still_finished(&self, game: u64, ballot: &Value) -> bool {
        self.game == game
            && number(&ballot["gameId"]) == Some(game)
            && ballot["eligibleAllies"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
            && available(ballot, &self.sent).is_some_and(|(budget, remaining, options)| {
                (!options.is_empty() && remaining == 0)
                    || (options.is_empty() && remaining < budget)
            })
    }

    pub fn reconnect(&mut self) {
        self.closed = true;
        self.observed |= self.completed.is_some();
        self.completed = None;
    }

    #[cfg(test)]
    pub fn vote(
        &mut self,
        client: &mut Lcu,
        generation: u64,
        preferred: &[(String, String)],
    ) -> Result<Option<String>> {
        let mut turn = Turn {
            client,
            generation,
            current: &|| true,
        };
        // The original ballot-level fixtures all use game 42. The worker
        // tests exercise the separate phase and session reads that supply it.
        Ok(self.poll(&mut turn, 42, preferred))
    }

    pub fn status(
        &mut self,
        turn: &mut Turn<'_>,
        game: u64,
        preferred: &[(String, String)],
    ) -> String {
        let message = self.poll(turn, game, preferred);
        if self.completed == Some(game) || self.blocked.is_some() {
            if self.receipt.is_none() {
                self.receipt = message;
            }
            return self
                .receipt
                .clone()
                .unwrap_or_else(|| "Honor request acknowledged".into());
        }
        message.unwrap_or_else(|| "Auto honor: waiting for ballot".into())
    }

    fn select_game(&mut self, game: u64) {
        if game != self.game {
            self.sent.clear();
            self.recorded.clear();
            self.observed = false;
            self.honored.clear();
            self.completed = None;
            self.receipt = None;
            self.blocked = self
                .dispatched
                .contains(game)
                .then_some(Outcome::NotSent("earlier activity for this game"));
            self.unsent = 0;
            self.game = game;
            self.closed = true;
        }
    }

    fn poll(
        &mut self,
        turn: &mut Turn<'_>,
        game: u64,
        preferred: &[(String, String)],
    ) -> Option<String> {
        self.select_game(game);
        let ballot = match turn.get("/lol-honor-v2/v1/ballot") {
            _ if self.blocked.is_some() => return self.blocked.map(stopped),
            Ok(ballot) => ballot,
            Err(error) => {
                return (!self.closed && self.completed != Some(game))
                    .then(|| format!("Auto honor: ballot unavailable ({error}); retrying"));
            }
        };
        let ballot_game = number(&ballot["gameId"]);
        if ballot_game == Some(0) {
            self.closed = true;
        }
        let consistent = self.remember(game, &ballot);
        // Observation alone can be contradicted. Do not start a new voting
        // sequence when an apparently finished ballot changes underneath us.
        if self.observed {
            self.completed = (consistent && self.still_finished(game, &ballot)).then_some(game);
            if self.completed.is_some() && self.sent.is_empty() {
                self.receipt = Some(observation(number(&ballot["votePool"]["votes"])?));
            }
            return None;
        }
        if game == 0 || ballot_game != Some(game) || self.completed == Some(game) {
            return None;
        }
        self.closed = false;
        if !consistent {
            return None;
        }
        let (budget, mut remaining, mut options) = available(&ballot, &self.sent)?;
        // An empty list can precede an eligible ally, even with a zero pool.
        if ballot["eligibleAllies"].as_array()?.is_empty()
            || (options.is_empty() && remaining == budget)
        {
            return None;
        }
        if remaining == 0 || options.is_empty() {
            self.observed = true;
            self.completed = Some(game);
            return self.sent.is_empty().then(|| observation(budget));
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
            let outcome = turn.post("/lol-honor-v2/v1/honor-player", Some(&body))?;
            if !matches!(outcome, Outcome::NotSent(_)) {
                self.dispatched.record(game);
            }
            if outcome != Outcome::Acknowledged {
                if matches!(outcome, Outcome::NotSent(_)) {
                    self.unsent += 1;
                }
                if !matches!(outcome, Outcome::NotSent(_)) || self.unsent >= 3 {
                    self.blocked = Some(outcome);
                }
                failure = Some(outcome);
                break;
            }
            self.unsent = 0;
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
            let description = if turn.valid() {
                self.describe(turn.client, turn.generation, row, puuid)
            } else {
                "teammate".into()
            };
            self.honored.push(format!("{description} [{source}]"));
        }
        if failure.is_none() {
            self.completed = Some(game);
        }
        let mut status = if let Some(outcome) = failure {
            if self.blocked.is_some() {
                stopped(outcome)
            } else {
                format!("Auto honor retrying: {}", outcome.message())
            }
        } else {
            String::new()
        };
        if !self.honored.is_empty() {
            if !status.is_empty() {
                status.push('\n');
            }
            status.push_str(&format!(
                "Honor requests acknowledged: {} of {budget}: {}",
                self.honored.len(),
                self.honored.join(", ")
            ));
            if !missing.is_empty() {
                status.push_str(&format!(" | not on the ballot: {}", missing.join(", ")));
            }
        }
        Some(status)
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

fn observation(budget: u64) -> String {
    if budget == 0 {
        "Auto honor: no honor votes available for this game".into()
    } else {
        "Auto honor: client already recorded honor for this game".into()
    }
}

pub fn stopped(outcome: Outcome) -> String {
    format!("Auto honor stopped: {}", outcome.message())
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
    fn malformed_vote_history_is_not_an_empty_list_of_prior_votes() {
        for history in [
            json!("bad"),
            json!([{}]),
            Value::Null,
            json!([{"recipientPuuid":"a","puuid":"b"}]),
            json!([{"puuid":"a "}]),
        ] {
            let mut client = Lcu::mocked([crate::lcu::MockRequest {
                method: Method::GET,
                endpoint: "/lol-honor-v2/v1/ballot",
                body: None,
                result: Ok(json!({"gameId":42,"votePool":{"votes":1},
                    "eligibleAllies":[{"puuid":"a"}],"honoredPlayers":history})),
            }]);
            let mut tracker = Tracker::default();
            assert_eq!(tracker.vote(&mut client, 1, &[]).unwrap(), None);
            assert_eq!(tracker.completed_game(), None);
            client.assert_mock_complete();
        }
    }

    #[test]
    fn a_disappearing_server_recipient_cannot_be_voted_for_again() {
        let get = |value| crate::lcu::MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result: Ok(value),
        };
        let mut client = Lcu::mocked([
            get(
                json!({"gameId":42,"votePool":{"votes":1},"eligibleAllies":[],
                "honoredPlayers":[{"recipientPuuid":"a"}]}),
            ),
            get(
                json!({"gameId":42,"votePool":{"votes":1},"eligibleAllies":[{"puuid":"a"}],"honoredPlayers":[]}),
            ),
            get(json!({"gameId":42,"votePool":{"votes":1},"eligibleAllies":[{"puuid":"a"}]})),
            get(
                json!({"gameId":42,"votePool":{"votes":2},"eligibleAllies":[],
                "honoredPlayers":[{"recipientPuuid":"b"}]}),
            ),
            get(
                json!({"gameId":42,"votePool":{"votes":2},"eligibleAllies":[{"puuid":"b"}],
                "honoredPlayers":[{"recipientPuuid":"a"}]}),
            ),
            get(
                json!({"gameId":42,"votePool":{"votes":2},"eligibleAllies":[{"puuid":"a"}],
                "honoredPlayers":[{"recipientPuuid":"a"},{"recipientPuuid":"b"}]}),
            ),
        ]);
        let mut tracker = Tracker::default();
        for _ in 0..5 {
            tracker.vote(&mut client, 1, &[]).unwrap();
            assert_eq!(tracker.completed_game(), None);
            tracker.reconnect();
        }
        tracker.vote(&mut client, 1, &[]).unwrap();
        assert_eq!(tracker.completed_game(), Some(42));
        assert_eq!(client.requests, 0);
        client.assert_mock_complete();
    }

    #[test]
    fn ambiguous_partial_batch_survives_empty_data_reset_and_repeated_ballot() {
        use crate::lcu::MockRequest;
        let ballot = json!({"gameId":42,"votePool":{"votes":2},
            "eligibleAllies":[{"puuid":"a","gameName":"A","tagLine":"TEST"},
                              {"puuid":"b"},{"puuid":"c"}]});
        let get = |value| MockRequest {
            method: Method::GET,
            endpoint: "/lol-honor-v2/v1/ballot",
            body: None,
            result: Ok(value),
        };
        let vote = |puuid, result| MockRequest {
            method: Method::POST,
            endpoint: "/lol-honor-v2/v1/honor-player",
            body: Some(json!({"honorType":"HEART","summonerId":0,"puuid":puuid,"gameId":42})),
            result,
        };
        for error in [
            "Client returned HTTP 500",
            "Client request timed out",
            "Client request failed",
        ] {
            let mut client = Lcu::mocked([
                get(ballot.clone()),
                vote("a", Ok(Value::Null)),
                vote("b", Err(error.into())),
                get(json!({"gameId":42,"eligibleAllies":[],"votePool":{"votes":2}})),
                get(json!({"gameId":0})),
                get(ballot.clone()),
            ]);
            let mut tracker = Tracker::default();
            let preferred = [("a".into(), "A".into()), ("b".into(), "B".into())];
            let status = tracker.vote(&mut client, 1, &preferred).unwrap().unwrap();
            for _ in 0..3 {
                tracker.vote(&mut client, 1, &preferred).unwrap();
                assert_eq!(tracker.completed_game(), None);
            }
            assert!(status.contains("outcome unknown"));
            client.assert_mock_complete();
        }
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
                "Honor requests acknowledged: 2 of 2: MID - Ahri - First#TR1 [pick], Nami - Second#EUW [random] | not on the ballot: Absent#TR1"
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
            post("b", 2, Err("Client connection changed".into())),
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
                .contains("Auto honor retrying: not sent")
        );
        assert_eq!(tracker.completed_game(), None);
        assert!(
            tracker
                .vote(&mut client, 1, &preferred)
                .unwrap()
                .unwrap()
                .contains("Honor requests acknowledged: 2 of 2")
        );
        assert_eq!(tracker.completed_game(), Some(42));
        assert_eq!(client.requests, 2);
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
