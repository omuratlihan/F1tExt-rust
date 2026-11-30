use crate::lcu::Lcu;
use reqwest::Method;
use serde_json::Value;
use std::time::{Duration, Instant};

const SESSION: &str = "/lol-gameflow/v1/session";
const COMPLETION: &str = "/lol-honor-v2/v1/vote-completion";
const BALLOT: &str = "/lol-honor-v2/v1/ballot";
const SKIP: &str = "/lol-pre-end-of-game/v1/skip-pre-end-of-game";
const PLAY_AGAIN: &str = "/lol-lobby/v2/play-again";

pub enum Update {
    MatchEnded { generation: u64, game_id: u64 },
    Notice { generation: u64, message: String },
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
    #[default]
    Honor,
    Skip,
    Return,
    Verify,
    Done,
    Stopped,
}

#[derive(Default)]
pub struct Tracker {
    generation: u64,
    game: u64,
    ended: bool,
    reported: bool,
    return_sent: bool,
    enabled: bool,
    phase: String,
    stage: Stage,
    attempts: u8,
    deadline: Option<Instant>,
    next: Option<Instant>,
    notice: String,
}

fn id(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|id| *id > 0)
}

fn postgame(phase: &str) -> bool {
    matches!(phase, "WaitingForStats" | "PreEndOfGame" | "EndOfGame")
}

impl Tracker {
    pub fn configure(&mut self, config: &crate::ready::Config) {
        if !config.auto_lobby {
            self.enabled = false;
            self.deadline = None;
            self.attempts = 0;
            if self.stage != Stage::Done {
                self.stage = if self.return_sent {
                    Stage::Verify
                } else {
                    Stage::Honor
                };
            }
        }
    }

    pub fn tick(
        &mut self,
        client: &mut Lcu,
        config: &crate::ready::Config,
        phase: Option<&str>,
        completed_honor: Option<u64>,
        now: Instant,
        mut update: impl FnMut(Update),
    ) {
        if self.generation != client.generation {
            *self = Self {
                generation: client.generation,
                ..Self::default()
            };
        }
        let Some(phase) = phase else { return };
        let changed = self.phase != phase;
        self.phase = phase.to_owned();
        if changed {
            self.next = None;
        }
        if self.game != 0 && !self.ended && matches!(phase, "Lobby" | "None") {
            let returned = match client.get(client.generation, SESSION) {
                Ok(session) => session["phase"]
                    .as_str()
                    .is_some_and(|phase| matches!(phase, "Lobby" | "None")),
                Err(error) => error == "Client returned HTTP 404",
            };
            if returned {
                self.ended = true;
                if phase == "Lobby" || !config.auto_lobby {
                    self.stage = Stage::Done;
                }
                self.report_match(config, &mut update);
            }
            return;
        }
        if phase == "ChampSelect" {
            self.game = 0;
            self.ended = false;
            self.reported = false;
            self.stage = Stage::Honor;
            self.deadline = None;
            return;
        }
        if self.ended && matches!(phase, "Lobby" | "Matchmaking" | "ReadyCheck") {
            if config.auto_lobby && self.enabled && self.stage != Stage::Done {
                self.notify(config, "Returned to lobby".into(), &mut update);
            }
            self.stage = Stage::Done;
        }
        if self.ended {
            self.report_match(config, &mut update);
        }
        if !config.auto_lobby {
            self.enabled = false;
        }
        let active = matches!(phase, "GameStart" | "InProgress" | "Reconnect");
        if (!postgame(phase) && !(phase == "None" && self.ended)) && !active {
            return;
        }
        if active && self.game != 0 && !self.ended && !changed {
            return;
        }
        if !postgame(phase) && !active && matches!(self.stage, Stage::Done | Stage::Stopped) {
            return;
        }
        if self.stage == Stage::Stopped && self.enabled && !changed {
            return;
        }
        if self.next.is_some_and(|due| now < due) {
            return;
        }
        self.next = Some(now + Duration::from_secs(1));
        let session = match client.get(client.generation, SESSION) {
            Ok(session) => session,
            Err(error) if error == "Client returned HTTP 404" && phase == "None" && self.ended => {
                serde_json::json!({"phase":"None"})
            }
            Err(_) => return,
        };
        let Some(current_phase) = session["phase"].as_str() else {
            return;
        };
        let current_game = id(&session["gameData"]["gameId"]);
        if active {
            if let Some(game) = current_game {
                if game != self.game || self.ended {
                    self.set_game(game);
                }
            }
            return;
        }
        if current_phase == "None" && self.ended {
            // Dismissing stats leaves gameflow and invalidates play-again. Never try to
            // recover by creating a new lobby or issuing another return from the home screen.
            if self.enabled && !self.return_sent && self.stage != Stage::Stopped {
                self.stage = Stage::Stopped;
                self.notify(
                    config,
                    "Auto lobby stopped: post-game closed before returning to the lobby".into(),
                    &mut update,
                );
            } else if self.enabled
                && self.return_sent
                && self.deadline.is_some_and(|deadline| now >= deadline)
                && self.stage != Stage::Stopped
            {
                self.stage = Stage::Stopped;
                self.notify(
                    config,
                    "Auto lobby stopped: Play Again was accepted but the lobby did not appear"
                        .into(),
                    &mut update,
                );
            }
            return;
        }
        if !postgame(current_phase) {
            return;
        }
        if let Some(game) = current_game {
            if game != self.game {
                self.set_game(game);
            }
        } else if postgame(current_phase) {
            // A closed gameflow DTO can lag the honor ballot. The ballot still identifies the game.
            if let Ok(ballot) = client.get(client.generation, BALLOT)
                && let Some(game) = id(&ballot["gameId"])
            {
                if self.game != 0 && self.game != game {
                    return;
                }
                if self.game == 0 {
                    self.set_game(game);
                }
            }
        }
        if self.game == 0 {
            return;
        }
        self.ended = true;
        self.report_match(config, &mut update);
        if !config.auto_lobby {
            self.enabled = false;
            return;
        }
        if self.stage == Stage::Done {
            return;
        }
        if !self.enabled {
            self.enabled = true;
            self.stage = if self.return_sent {
                Stage::Verify
            } else {
                Stage::Honor
            };
            self.attempts = 0;
            self.deadline = self.return_sent.then_some(now + Duration::from_secs(120));
        }
        if self.stage == Stage::Stopped {
            return;
        }
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.stage = Stage::Stopped;
            self.notify(
                config,
                "Auto lobby stopped; the client did not finish the post-game transition".into(),
                &mut update,
            );
            return;
        }
        if self.stage == Stage::Honor {
            if !self.honor_complete(client, current_phase, config.honor, completed_honor) {
                self.notify(config, "Auto lobby: waiting for honor".into(), &mut update);
                return;
            }
            self.stage = if current_phase == "EndOfGame" {
                Stage::Return
            } else {
                Stage::Skip
            };
            self.attempts = 0;
            self.deadline = Some(now + Duration::from_secs(120));
            self.next = None;
            return;
        }
        // Every mutation follows a fresh session read. A different game or an active new lobby stops it.
        if current_game.is_some_and(|game| game != self.game) {
            return;
        }
        match self.stage {
            Stage::Skip if matches!(current_phase, "PreEndOfGame" | "WaitingForStats") => {
                self.advance(
                    client,
                    config,
                    SKIP,
                    Stage::Return,
                    "Skipping post-game sequence",
                    &mut update,
                );
            }
            Stage::Skip if current_phase == "EndOfGame" => {
                self.stage = Stage::Return;
                self.attempts = 0;
            }
            Stage::Return if current_phase == "EndOfGame" => {
                // Play Again must run while the finished game's party context still exists.
                // dismiss-stats is the Home action, not a prerequisite for this operation.
                self.advance(
                    client,
                    config,
                    PLAY_AGAIN,
                    Stage::Verify,
                    "Returning to lobby",
                    &mut update,
                );
            }
            _ => {}
        }
    }

    fn set_game(&mut self, game: u64) {
        self.game = game;
        self.ended = false;
        self.reported = false;
        self.return_sent = false;
        self.enabled = false;
        self.stage = Stage::Honor;
        self.attempts = 0;
        self.deadline = None;
        self.notice.clear();
    }

    fn honor_complete(
        &self,
        client: &mut Lcu,
        phase: &str,
        auto_honor: bool,
        completed: Option<u64>,
    ) -> bool {
        if completed == Some(self.game) {
            return true;
        }
        if !auto_honor
            && let Ok(completion) = client.get(client.generation, COMPLETION)
            && id(&completion["gameId"]) == Some(self.game)
        {
            return true;
        }
        let Ok(ballot) = client.get(client.generation, BALLOT) else {
            return false;
        };
        if id(&ballot["gameId"]) == Some(self.game) {
            // The honor worker runs first. Only its acknowledged votes can finish
            // an active auto-honor ballot; completion metadata alone cannot skip it.
            if auto_honor {
                return false;
            }
            let votes = ballot["votePool"]["votes"].as_u64();
            let allies = ballot["eligibleAllies"].as_array();
            let opponents = ballot["eligibleOpponents"].as_array();
            return votes == Some(0)
                || (allies.is_some_and(|rows| rows.is_empty())
                    && opponents.is_some_and(|rows| rows.is_empty()));
        }
        // EndOfGame plus a closed ballot is also the normal result of a manually skipped honor screen.
        matches!(phase, "EndOfGame" | "None") && id(&ballot["gameId"]).is_none()
    }

    fn advance(
        &mut self,
        client: &mut Lcu,
        config: &crate::ready::Config,
        path: &str,
        next: Stage,
        status: &str,
        update: &mut impl FnMut(Update),
    ) {
        self.attempts += 1;
        match client.request(client.generation, Method::POST, path, None) {
            Ok(_) => {
                if path == PLAY_AGAIN {
                    self.return_sent = true;
                }
                self.stage = next;
                self.attempts = 0;
                self.next = None;
                self.notify(config, status.into(), update);
            }
            Err(error) => {
                if self.attempts >= 3 {
                    self.stage = Stage::Stopped;
                }
                self.notify(
                    config,
                    format!(
                        "Auto lobby {} while {}: {error}",
                        if self.stage == Stage::Stopped {
                            "stopped"
                        } else {
                            "retrying"
                        },
                        if path == PLAY_AGAIN {
                            "returning to lobby"
                        } else {
                            "skipping post-game sequence"
                        }
                    ),
                    update,
                );
            }
        }
    }

    fn notify(
        &mut self,
        config: &crate::ready::Config,
        message: String,
        update: &mut impl FnMut(Update),
    ) {
        if self.notice != message {
            self.notice.clone_from(&message);
            update(Update::Notice {
                generation: config.session_generation,
                message,
            });
        }
    }

    fn report_match(&mut self, config: &crate::ready::Config, update: &mut impl FnMut(Update)) {
        if config.report_review && !self.reported {
            self.reported = true;
            update(Update::MatchEnded {
                generation: config.session_generation,
                game_id: self.game,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lcu::{MockRequest, Result};
    use serde_json::json;

    fn get(endpoint: &'static str, result: Result<Value>) -> MockRequest {
        MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result,
        }
    }

    fn post(endpoint: &'static str, result: Result<Value>) -> MockRequest {
        MockRequest {
            method: Method::POST,
            endpoint,
            body: None,
            result,
        }
    }

    fn session(game: u64, phase: &str) -> Value {
        json!({"phase":phase,"gameData":{"gameId":game}})
    }

    fn config() -> crate::ready::Config {
        crate::ready::Config {
            auto_lobby: true,
            report_review: true,
            session_generation: 99,
            ..Default::default()
        }
    }

    #[test]
    fn incomplete_ballot_and_failed_honor_block_return_until_the_retry_is_acknowledged() {
        let empty = json!({"gameId":42,"votePool":{"votes":1},
            "eligibleAllies":[],"eligibleOpponents":[]});
        let ballot = json!({"gameId":42,"votePool":{"votes":1},"eligibleOpponents":[],
            "eligibleAllies":[{"puuid":"ally","summonerId":7,"gameName":"Ally",
                "tagLine":"TEST","championName":"Nami"}]});
        let vote = |result| MockRequest {
            method: Method::POST,
            endpoint: "/lol-honor-v2/v1/honor-player",
            body: Some(json!({"honorType":"HEART","summonerId":7,"puuid":"ally","gameId":42})),
            result,
        };
        let mut client = Lcu::mocked([
            get(BALLOT, Ok(empty.clone())),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(BALLOT, Ok(empty)),
            get(BALLOT, Ok(ballot.clone())),
            vote(Err("Client returned HTTP 500".into())),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(BALLOT, Ok(ballot.clone())),
            get(BALLOT, Ok(ballot)),
            vote(Ok(Value::Null)),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            post(SKIP, Ok(Value::Null)),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
        ]);
        let mut tracker = Tracker::default();
        let mut honor = crate::honor::Tracker::default();
        let mut config = config();
        config.honor = true;
        let start = Instant::now();
        for index in 0..3 {
            let status = honor.vote(&mut client, 1, &[]).unwrap();
            if index == 1 {
                assert!(status.unwrap().contains("Auto honor failed"));
            }
            assert_eq!(honor.completed_game(), (index == 2).then_some(42));
            tracker.tick(
                &mut client,
                &config,
                Some("PreEndOfGame"),
                honor.completed_game(),
                start + Duration::from_secs(index),
                |_| {},
            );
        }
        tracker.tick(
            &mut client,
            &config,
            Some("PreEndOfGame"),
            honor.completed_game(),
            start + Duration::from_secs(3),
            |_| {},
        );
        tracker.tick(
            &mut client,
            &config,
            Some("EndOfGame"),
            honor.completed_game(),
            start + Duration::from_secs(4),
            |_| {},
        );
        client.assert_mock_complete();
    }

    #[test]
    fn an_accepted_return_that_never_reaches_lobby_times_out_without_another_post() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
            get(SESSION, Err("Client returned HTTP 404".into())),
            get(SESSION, Err("Client returned HTTP 404".into())),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut notices = Vec::new();
        for (seconds, phase) in [
            (0, "EndOfGame"),
            (1, "EndOfGame"),
            (2, "None"),
            (125, "None"),
            (126, "None"),
        ] {
            tracker.tick(
                &mut client,
                &config(),
                Some(phase),
                Some(42),
                start + Duration::from_secs(seconds),
                |event| {
                    if let Update::Notice { message, .. } = event {
                        notices.push(message);
                    }
                },
            );
        }
        assert_eq!(
            notices.last().unwrap(),
            "Auto lobby stopped: Play Again was accepted but the lobby did not appear"
        );
        client.assert_mock_complete();
    }

    #[test]
    fn closed_honor_ballot_at_end_of_game_allows_return_without_an_honor_target() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(
                BALLOT,
                Ok(json!({"gameId":0,"votePool":{"votes":1},"eligibleAllies":[]})),
            ),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
        ]);
        let mut tracker = Tracker::default();
        let mut config = config();
        config.honor = true;
        let start = Instant::now();
        for seconds in 0..2 {
            tracker.tick(
                &mut client,
                &config,
                Some("EndOfGame"),
                None,
                start + Duration::from_secs(seconds),
                |_| {},
            );
        }
        client.assert_mock_complete();
    }

    #[test]
    fn waits_for_manual_honor_then_returns_once_without_dismissing_stats() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(COMPLETION, Ok(json!({"gameId":41,"fullTeamVote":true}))),
            get(
                BALLOT,
                Ok(json!({"gameId":42,"eligibleAllies":[{"puuid":"a"}],"votePool":{"votes":1}})),
            ),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(COMPLETION, Ok(json!({"gameId":42,"fullTeamVote":false}))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(json!({}))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Err("Client returned HTTP 404".into())),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut ended = Vec::new();
        let mut notices = Vec::new();
        let mut update = |event| match event {
            Update::MatchEnded {
                generation,
                game_id,
            } => ended.push((generation, game_id)),
            Update::Notice { message, .. } => notices.push(message),
        };
        for (index, phase) in [
            "PreEndOfGame",
            "EndOfGame",
            "EndOfGame",
            "EndOfGame",
            "None",
            "Lobby",
            "None",
        ]
        .into_iter()
        .enumerate()
        {
            tracker.tick(
                &mut client,
                &config(),
                Some(phase),
                None,
                start + Duration::from_secs(index as u64),
                &mut update,
            );
        }
        assert_eq!(ended, [(99, 42)]);
        assert_eq!(notices.first().unwrap(), "Auto lobby: waiting for honor");
        assert_eq!(notices.last().unwrap(), "Returned to lobby");
        client.assert_mock_complete();
    }

    #[test]
    fn acknowledged_auto_honor_skips_sequence_then_waits_for_end_of_game_to_play_again() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            post(SKIP, Ok(Value::Null)),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut config = config();
        config.honor = true;
        for (index, phase) in ["PreEndOfGame", "PreEndOfGame", "PreEndOfGame", "EndOfGame"]
            .into_iter()
            .enumerate()
        {
            tracker.tick(
                &mut client,
                &config,
                Some(phase),
                Some(42),
                start + Duration::from_secs(index as u64),
                |_| {},
            );
        }
        client.assert_mock_complete();
    }

    #[test]
    fn active_auto_honor_ballot_waits_for_acknowledged_votes_instead_of_completion_metadata() {
        for votes in [0, 1] {
            // No completion read is allowed while auto-honor owns an active ballot.
            let ballot = json!({"gameId":42,"eligibleAllies":[{"puuid":"a"}],
                "eligibleOpponents":[],"votePool":{"votes":votes}});
            let mut client = Lcu::mocked([
                get(SESSION, Ok(session(42, "PreEndOfGame"))),
                get(BALLOT, Ok(ballot.clone())),
                get(SESSION, Ok(session(42, "EndOfGame"))),
                get(BALLOT, Ok(ballot)),
                get(SESSION, Ok(session(42, "EndOfGame"))),
                get(SESSION, Ok(session(42, "EndOfGame"))),
                post(PLAY_AGAIN, Ok(Value::Null)),
            ]);
            let mut tracker = Tracker::default();
            let mut config = config();
            config.honor = true;
            let start = Instant::now();
            for (index, (phase, completed)) in [
                ("PreEndOfGame", Some(41)),
                ("EndOfGame", None),
                ("EndOfGame", Some(42)),
                ("EndOfGame", Some(42)),
            ]
            .into_iter()
            .enumerate()
            {
                tracker.tick(
                    &mut client,
                    &config,
                    Some(phase),
                    completed,
                    start + Duration::from_secs(index as u64),
                    |_| {},
                );
            }
            client.assert_mock_complete();
        }
    }

    #[test]
    fn detects_ended_game_without_auto_lobby_and_keeps_the_exact_identity() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "InProgress"))),
            get(SESSION, Ok(session(42, "WaitingForStats"))),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut config = config();
        config.auto_lobby = false;
        config.report_review = false;
        tracker.tick(
            &mut client,
            &config,
            Some("InProgress"),
            None,
            start,
            |_| {},
        );
        tracker.tick(
            &mut client,
            &config,
            Some("WaitingForStats"),
            None,
            start + Duration::from_secs(1),
            |_| {},
        );
        config.report_review = true;
        let mut ended = Vec::new();
        tracker.tick(
            &mut client,
            &config,
            Some("Lobby"),
            None,
            start + Duration::from_secs(2),
            |event| {
                if let Update::MatchEnded {
                    generation,
                    game_id,
                } = event
                {
                    ended.push((generation, game_id));
                }
            },
        );
        tracker.tick(
            &mut client,
            &config,
            Some("None"),
            None,
            start + Duration::from_secs(3),
            |_| panic!("duplicate event"),
        );
        assert_eq!(ended, [(99, 42)]);
        client.assert_mock_complete();
    }

    #[test]
    fn stale_completion_and_a_changed_session_never_skip_a_new_honor_ballot() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(99, "EndOfGame"))),
            get(COMPLETION, Ok(json!({"gameId":42,"fullTeamVote":true}))),
            get(
                BALLOT,
                Ok(json!({"gameId":99,"eligibleAllies":[{"puuid":"other"}],
                    "eligibleOpponents":[],"votePool":{"votes":1}})),
            ),
            get(SESSION, Ok(session(100, "ChampSelect"))),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        for index in 0..2 {
            tracker.tick(
                &mut client,
                &config(),
                Some("EndOfGame"),
                Some(42),
                start + Duration::from_secs(index),
                |_| {},
            );
        }
        client.assert_mock_complete();
    }

    #[test]
    fn errors_retry_but_an_acknowledged_return_is_never_sent_twice() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Err("Client request timed out".into())),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Err("Client returned HTTP 404".into())),
            get(SESSION, Err("Client returned HTTP 404".into())),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        for (index, phase) in [
            "EndOfGame",
            "EndOfGame",
            "EndOfGame",
            "EndOfGame",
            "None",
            "None",
        ]
        .into_iter()
        .enumerate()
        {
            tracker.tick(
                &mut client,
                &config(),
                Some(phase),
                Some(42),
                start + Duration::from_secs(index as u64),
                |_| {},
            );
        }
        client.assert_mock_complete();
    }

    #[test]
    fn three_http_500_errors_stop_and_name_the_action_while_idle_startup_sends_nothing() {
        let mut steps = vec![get(SESSION, Ok(session(42, "EndOfGame")))];
        for _ in 0..3 {
            steps.push(get(SESSION, Ok(session(42, "EndOfGame"))));
            steps.push(post(PLAY_AGAIN, Err("Client returned HTTP 500".into())));
        }
        let mut client = Lcu::mocked(steps);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        tracker.tick(&mut client, &config(), Some("None"), None, start, |_| {
            panic!("unexpected idle event")
        });
        let mut notices = Vec::new();
        for index in 0..5 {
            tracker.tick(
                &mut client,
                &config(),
                Some("EndOfGame"),
                Some(42),
                start + Duration::from_secs(index),
                |event| {
                    if let Update::Notice { message, .. } = event {
                        notices.push(message);
                    }
                },
            );
        }
        assert!(
            notices.iter().any(|text| text
                == "Auto lobby retrying while returning to lobby: Client returned HTTP 500")
        );
        assert_eq!(
            notices.last().unwrap(),
            "Auto lobby stopped while returning to lobby: Client returned HTTP 500"
        );
        client.assert_mock_complete();
    }

    #[test]
    fn failed_sequence_skip_is_capped_and_never_attempts_play_again_early() {
        let mut steps = vec![get(SESSION, Ok(session(42, "PreEndOfGame")))];
        for _ in 0..3 {
            steps.push(get(SESSION, Ok(session(42, "PreEndOfGame"))));
            steps.push(post(SKIP, Err("Client returned HTTP 500".into())));
        }
        let mut client = Lcu::mocked(steps);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut notices = Vec::new();
        for seconds in 0..6 {
            tracker.tick(
                &mut client,
                &config(),
                Some("PreEndOfGame"),
                Some(42),
                start + Duration::from_secs(seconds),
                |event| {
                    if let Update::Notice { message, .. } = event {
                        notices.push(message);
                    }
                },
            );
        }
        assert_eq!(
            notices.last().unwrap(),
            "Auto lobby stopped while skipping post-game sequence: Client returned HTTP 500"
        );
        client.assert_mock_complete();
    }

    #[test]
    fn home_transition_stops_return_calls_instead_of_recreating_the_party() {
        for fresh_none in [
            Ok(session(0, "None")),
            Err("Client returned HTTP 404".into()),
        ] {
            let mut client = Lcu::mocked([
                get(SESSION, Ok(session(42, "EndOfGame"))),
                get(SESSION, fresh_none),
            ]);
            let mut tracker = Tracker::default();
            let start = Instant::now();
            let mut notices = Vec::new();
            for (index, phase) in ["EndOfGame", "None", "None", "None"]
                .into_iter()
                .enumerate()
            {
                tracker.tick(
                    &mut client,
                    &config(),
                    Some(phase),
                    Some(42),
                    start + Duration::from_secs(index as u64),
                    |event| {
                        if let Update::Notice { message, .. } = event {
                            notices.push(message);
                        }
                    },
                );
            }
            assert_eq!(
                notices.last().unwrap(),
                "Auto lobby stopped: post-game closed before returning to the lobby"
            );
            client.assert_mock_complete();
        }
    }

    #[test]
    fn missed_postgame_phases_still_report_the_tracked_game_after_returning() {
        for phase in ["Lobby", "None"] {
            let returned = if phase == "None" {
                Err("Client returned HTTP 404".into())
            } else {
                Ok(session(0, "Lobby"))
            };
            let mut client = Lcu::mocked([
                get(SESSION, Ok(session(42, "InProgress"))),
                get(SESSION, returned),
            ]);
            let mut tracker = Tracker::default();
            let mut config = config();
            config.auto_lobby = false;
            let start = Instant::now();
            let mut ended = Vec::new();
            let mut update = |event| {
                if let Update::MatchEnded {
                    generation,
                    game_id,
                } = event
                {
                    ended.push((generation, game_id));
                }
            };
            for (index, observed) in ["InProgress", phase, phase].into_iter().enumerate() {
                tracker.tick(
                    &mut client,
                    &config,
                    Some(observed),
                    None,
                    start + Duration::from_secs(index as u64),
                    &mut update,
                );
            }
            assert_eq!(ended, [(99, 42)]);
            client.assert_mock_complete();
        }
    }

    #[test]
    fn manual_honor_can_take_longer_than_the_transition_timeout() {
        let ballot = json!({"gameId":42,"eligibleAllies":[{"puuid":"a"}],"votePool":{"votes":1}});
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(COMPLETION, Ok(json!({"gameId":0}))),
            get(BALLOT, Ok(ballot.clone())),
            get(SESSION, Ok(session(42, "PreEndOfGame"))),
            get(COMPLETION, Ok(json!({"gameId":0}))),
            get(BALLOT, Ok(ballot)),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(COMPLETION, Ok(json!({"gameId":42}))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut notices = Vec::new();
        for (seconds, phase) in [
            (0, "PreEndOfGame"),
            (180, "PreEndOfGame"),
            (181, "EndOfGame"),
            (182, "EndOfGame"),
        ] {
            tracker.tick(
                &mut client,
                &config(),
                Some(phase),
                None,
                start + Duration::from_secs(seconds),
                |event| {
                    if let Update::Notice { message, .. } = event {
                        notices.push(message);
                    }
                },
            );
        }
        assert_eq!(notices.last().unwrap(), "Returning to lobby");
        assert!(!notices.iter().any(|notice| notice.contains("stopped")));
        client.assert_mock_complete();
    }

    #[test]
    fn toggle_rearms_rejected_actions_but_preserves_an_acknowledged_return() {
        let mut steps = vec![get(SESSION, Ok(session(42, "EndOfGame")))];
        for _ in 0..3 {
            steps.push(get(SESSION, Ok(session(42, "EndOfGame"))));
            steps.push(post(PLAY_AGAIN, Err("Client returned HTTP 500".into())));
        }
        steps.extend([
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Ok(Value::Null)),
            get(SESSION, Ok(session(42, "EndOfGame"))),
        ]);
        let mut client = Lcu::mocked(steps);
        let mut tracker = Tracker::default();
        let mut config = config();
        let start = Instant::now();
        let mut ended = 0;
        let mut update = |event| {
            if let Update::MatchEnded { .. } = event {
                ended += 1;
            }
        };
        for seconds in 0..4 {
            tracker.tick(
                &mut client,
                &config,
                Some("EndOfGame"),
                Some(42),
                start + Duration::from_secs(seconds),
                &mut update,
            );
        }
        config.auto_lobby = false;
        config.report_review = false;
        tracker.configure(&config);
        config.auto_lobby = true;
        config.report_review = true;
        tracker.configure(&config);
        for seconds in 4..6 {
            tracker.tick(
                &mut client,
                &config,
                Some("EndOfGame"),
                Some(42),
                start + Duration::from_secs(seconds),
                &mut update,
            );
        }
        config.auto_lobby = false;
        tracker.configure(&config);
        config.auto_lobby = true;
        tracker.configure(&config);
        tracker.tick(
            &mut client,
            &config,
            Some("EndOfGame"),
            Some(42),
            start + Duration::from_secs(6),
            &mut update,
        );
        tracker.tick(
            &mut client,
            &config,
            Some("Lobby"),
            Some(42),
            start + Duration::from_secs(7),
            &mut update,
        );
        assert_eq!(ended, 1);
        client.assert_mock_complete();
    }
}
