use crate::automation::Outcome;
use crate::honor;
use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::Value;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const SESSION: &str = "/lol-gameflow/v1/session";
const COMPLETION: &str = "/lol-honor-v2/v1/vote-completion";
const BALLOT: &str = "/lol-honor-v2/v1/ballot";
const SKIP: &str = "/lol-pre-end-of-game/v1/skip-pre-end-of-game";
const PLAY_AGAIN: &str = "/lol-lobby/v2/play-again";

pub fn stopped(play_again: bool, outcome: Outcome) -> String {
    let action = if play_again { "Play Again" } else { "Skip" };
    format!("Auto lobby stopped: {action} {}", outcome.message())
}

// A previous player or game can reappear after a connection switch. Keep a
// bounded veto only. Old completion, display text and credentials never travel
// with it. Honor and lobby keep separate sets of attempted games.
#[derive(Default)]
pub struct Attempts {
    player: String,
    recent: VecDeque<(String, u64)>,
}

impl Attempts {
    pub fn switch(&mut self, player: &str) -> Self {
        Self {
            player: player.into(),
            recent: std::mem::take(&mut self.recent),
        }
    }

    pub fn contains(&self, game: u64) -> bool {
        self.recent
            .iter()
            .any(|(player, id)| *id == game && *player == self.player)
    }

    pub fn record(&mut self, game: u64) {
        if !self.contains(game) {
            self.recent.push_front((self.player.clone(), game));
            self.recent.truncate(16);
        }
    }
}

// The worker's generation is independent of the stats generation in Config.
// Never adopt a replacement connection halfway through this sequence.
pub struct Turn<'a> {
    pub client: &'a mut Lcu,
    pub generation: u64,
    pub current: &'a dyn Fn() -> bool,
}

impl Turn<'_> {
    pub fn valid(&self) -> bool {
        self.client.generation == self.generation && (self.current)()
    }

    pub fn get(&mut self, path: &str) -> Result<Value> {
        if self.valid() {
            let response = self.client.get(self.generation, path);
            if self.valid() {
                return response;
            }
        }
        Err("Client connection changed".into())
    }

    pub fn post(&mut self, path: &str, body: Option<&Value>) -> Option<Outcome> {
        self.client
            .automate(self.generation, Method::POST, path, body, self.current)
    }

    fn honor_game(&mut self, phase: &str) -> Option<u64> {
        let session = self.get(SESSION).ok()?;
        (session["phase"] == phase).then(|| id(&session["gameData"]["gameId"]))?
    }
}

#[derive(Default)]
pub struct Worker {
    honor: crate::honor::Tracker,
    lobby: Tracker,
    next_honor: Option<Instant>,
    last_status: String,
    last_notice: String,
    refresh_status: bool,
    generation: u64,
}

impl Worker {
    pub fn change_player(&mut self, player: &str) {
        self.honor.change_player(player);
        self.lobby = Tracker {
            dispatched: self.lobby.dispatched.switch(player),
            ..Default::default()
        };
        self.last_status.clear();
        self.last_notice.clear();
        self.next_honor = None;
    }

    pub fn reconnect(&mut self) {
        self.honor.reconnect();
        self.lobby.reconnect();
        self.last_status.clear();
        self.last_notice.clear();
    }

    pub fn configure(&mut self, config: &crate::ready::Config) {
        // A revision can invalidate a queued UI result while a POST is in
        // flight. Publish the receipt after checking the new revision.
        if !config.honor {
            self.last_status.clear();
        }
        self.refresh_status = true;
        self.last_notice.clear();
        self.lobby.configure(config);
    }

    pub fn tick(
        &mut self,
        turn: &mut Turn<'_>,
        config: &crate::ready::Config,
        phase: Option<&str>,
        now: Instant,
        mut status: impl FnMut(String),
        mut update: impl FnMut(Update),
    ) {
        if self.generation != turn.generation {
            self.reconnect();
            self.generation = turn.generation;
        }
        if matches!(phase, Some("InProgress" | "ChampSelect")) {
            self.last_status.clear();
        }
        if matches!(phase, Some("None" | "Lobby" | "Matchmaking" | "ReadyCheck"))
            && !self.last_status.is_empty()
            && self.honor.completed_game().is_none()
            && turn.valid()
        {
            self.last_status.clear();
            status(String::new());
        }
        if config.honor
            && let Some(phase @ ("PreEndOfGame" | "EndOfGame")) = phase
            && self.next_honor.is_none_or(|due| now >= due)
        {
            self.next_honor = Some(now + Duration::from_secs(2));
            let message = match turn.honor_game(phase) {
                Some(game) => self.honor.status(turn, game, &config.preferred),
                None => "Auto honor: waiting for game details".into(),
            };
            if turn.valid() && (self.refresh_status || self.last_status != message) {
                self.refresh_status = false;
                self.last_status.clone_from(&message);
                status(message);
            }
        }
        if (config.auto_lobby || config.report_review) && turn.valid() {
            self.lobby
                .observe(turn, config, phase, &mut self.honor, now, |event| {
                    // Report scheduling belongs to the session. An unrelated
                    // settings change during a later POST must not lose it.
                    if matches!(event, Update::MatchEnded { .. }) {
                        update(event);
                    }
                });
            if turn.valid()
                && config.auto_lobby
                && !self.lobby.notice.is_empty()
                && self.last_notice != self.lobby.notice
            {
                self.last_notice.clone_from(&self.lobby.notice);
                update(Update::Notice {
                    generation: config.session_generation,
                    message: self.last_notice.clone(),
                });
            }
        }
    }
}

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
    dispatched: Attempts,
    generation: u64,
    game: u64,
    tracked: bool,
    ended: bool,
    reported: bool,
    skip_sent: bool,
    return_sent: bool,
    blocked: Option<String>,
    enabled: bool,
    phase: String,
    stage: Stage,
    attempts: u8,
    deadline: Option<Instant>,
    next: Option<Instant>,
    notice: String,
}

fn id(value: &Value) -> Option<u64> {
    honor::number(value).filter(|id| *id > 0)
}

fn postgame(phase: &str) -> bool {
    matches!(phase, "WaitingForStats" | "PreEndOfGame" | "EndOfGame")
}

impl Tracker {
    pub fn reconnect(&mut self) {
        // Keep only duplicate guards for the same player's last game. A fresh
        // session and Honor decision are required before any further action.
        *self = Self {
            dispatched: std::mem::take(&mut self.dispatched),
            game: self.game,
            skip_sent: self.skip_sent,
            return_sent: self.return_sent,
            blocked: self.blocked.take(),
            ..Self::default()
        };
    }

    pub fn configure(&mut self, config: &crate::ready::Config) {
        if !config.auto_lobby {
            self.notice.clear();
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

    #[cfg(test)]
    fn tick(
        &mut self,
        client: &mut Lcu,
        config: &crate::ready::Config,
        phase: Option<&str>,
        completed_honor: Option<u64>,
        now: Instant,
        update: impl FnMut(Update),
    ) {
        let mut turn = Turn {
            generation: client.generation,
            client,
            current: &|| true,
        };
        self.observe(
            &mut turn,
            config,
            phase,
            &mut honor::Tracker::with_receipt(completed_honor),
            now,
            update,
        );
    }

    pub fn observe(
        &mut self,
        turn: &mut Turn<'_>,
        config: &crate::ready::Config,
        phase: Option<&str>,
        honor: &mut honor::Tracker,
        now: Instant,
        mut update: impl FnMut(Update),
    ) {
        if !turn.valid() {
            return;
        }
        if self.generation != turn.generation {
            self.reconnect();
            self.generation = turn.generation;
        }
        let Some(phase) = phase else { return };
        let changed = self.phase != phase;
        self.phase = phase.to_owned();
        if changed {
            self.next = None;
        }
        if self.tracked && !self.ended && matches!(phase, "Lobby" | "None") {
            let returned = match turn.get(SESSION) {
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
            self.reconnect();
            return;
        }
        if self.ended && matches!(phase, "Lobby" | "Matchmaking" | "ReadyCheck") {
            if config.auto_lobby && self.enabled && self.stage != Stage::Done {
                let message = if phase == "Lobby" {
                    "Returned to lobby".into()
                } else {
                    format!("Auto lobby: client phase {phase}")
                };
                self.notify(config, message, &mut update);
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
        if active && self.tracked && !self.ended && !changed {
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
        let session = match turn.get(SESSION) {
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
            if phase == current_phase
                && let Some(game) = current_game
            {
                if game != self.game {
                    self.set_game(game);
                }
                self.tracked = true;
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
        if !postgame(current_phase) || current_phase != phase {
            return;
        }
        if let Some(game) = current_game {
            if game != self.game {
                self.set_game(game);
            }
        } else {
            // A closed gameflow DTO can lag the honor ballot. The ballot still identifies the game.
            let Ok(ballot) = turn.get(BALLOT) else {
                return;
            };
            let Some(game) = id(&ballot["gameId"]) else {
                return;
            };
            if self.game != 0 && self.game != game {
                return;
            }
            if self.game == 0 {
                self.set_game(game);
            }
            honor.remember(game, &ballot);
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
        if let Some(message) = self.blocked.clone() {
            self.enabled = true;
            self.stage = Stage::Stopped;
            self.notify(config, message, &mut update);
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
        // A provisional closure may reopen between scheduling and dispatch.
        let dispatch = matches!(
            (self.stage, current_phase),
            (Stage::Skip, "WaitingForStats" | "PreEndOfGame") | (Stage::Return, "EndOfGame")
        );
        if dispatch && current_game != Some(self.game) {
            return;
        }
        if (self.stage == Stage::Honor || dispatch)
            && !self.honor_complete(turn, current_phase, config.honor, honor)
        {
            self.stage = Stage::Honor;
            self.deadline = None;
            self.notify(config, "Auto lobby: waiting for honor".into(), &mut update);
            return;
        }
        if self.stage == Stage::Honor {
            self.stage = if self.skip_sent || current_phase == "EndOfGame" {
                Stage::Return
            } else {
                Stage::Skip
            };
            self.attempts = 0;
            self.deadline = Some(now + Duration::from_secs(120));
            self.next = None;
            return;
        }
        match self.stage {
            Stage::Skip if matches!(current_phase, "PreEndOfGame" | "WaitingForStats") => {
                self.advance(
                    turn,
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
                    turn,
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
        self.tracked = true;
        self.ended = false;
        self.reported = false;
        self.skip_sent = false;
        self.return_sent = false;
        self.blocked = self
            .dispatched
            .contains(game)
            .then(|| "Auto lobby stopped: earlier request for this game".into());
        self.enabled = false;
        self.stage = Stage::Honor;
        self.attempts = 0;
        self.deadline = None;
        self.notice.clear();
    }

    fn honor_complete(
        &self,
        turn: &mut Turn<'_>,
        phase: &str,
        auto_honor: bool,
        honor: &mut honor::Tracker,
    ) -> bool {
        if honor.acknowledged(self.game) {
            return true;
        }
        if !auto_honor
            && let Ok(completion) = turn.get(COMPLETION)
            && id(&completion["gameId"]) == Some(self.game)
            && completion.get("fullTeamVote").is_none_or(Value::is_boolean)
        {
            return true;
        }
        let Ok(ballot) = turn.get(BALLOT) else {
            return false;
        };
        honor.permits_exit(self.game, &ballot, phase, auto_honor)
    }

    fn advance(
        &mut self,
        turn: &mut Turn<'_>,
        config: &crate::ready::Config,
        path: &str,
        next: Stage,
        status: &str,
        update: &mut impl FnMut(Update),
    ) {
        let Some(outcome) = turn.post(path, None) else {
            return;
        };
        if !matches!(outcome, Outcome::NotSent(_)) {
            self.dispatched.record(self.game);
        }
        match outcome {
            Outcome::Acknowledged => {
                if path == PLAY_AGAIN {
                    self.return_sent = true;
                } else {
                    self.skip_sent = true;
                }
                self.stage = next;
                self.attempts = 0;
                self.next = None;
                self.notify(config, status.into(), update);
            }
            Outcome::NotSent(_) => {
                self.attempts += 1;
                if self.attempts >= 3 {
                    self.stage = Stage::Stopped;
                }
                self.notify(
                    config,
                    format!(
                        "Auto lobby {} while {}: {}",
                        if self.stage == Stage::Stopped {
                            "stopped"
                        } else {
                            "retrying"
                        },
                        if path == PLAY_AGAIN {
                            "returning to lobby"
                        } else {
                            "skipping post-game sequence"
                        },
                        outcome.message()
                    ),
                    update,
                );
            }
            _ => {
                let message = stopped(path == PLAY_AGAIN, outcome);
                self.blocked = Some(message.clone());
                self.stage = Stage::Stopped;
                self.notify(config, message, update);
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

    // Run the same combined scheduler used after the ready worker's phase GET.
    fn sample(
        worker: &mut Worker,
        client: &mut Lcu,
        config: &crate::ready::Config,
        phase: &str,
        now: Instant,
        current: &dyn Fn() -> bool,
    ) -> Vec<String> {
        let mut messages = Vec::new();
        let mut notices = Vec::new();
        worker.tick(
            &mut Turn {
                generation: client.generation,
                client,
                current,
            },
            config,
            Some(phase),
            now,
            |status| messages.push(status),
            |event| {
                if let Update::Notice { message, .. } = event {
                    notices.push(message);
                }
            },
        );
        messages.extend(notices);
        messages
    }

    const VOTE: &str = "/lol-honor-v2/v1/honor-player";

    fn ballot(game: u64) -> MockRequest {
        get(
            BALLOT,
            Ok(json!({"gameId":game,"votePool":{"votes":1},
            "eligibleAllies":[{"puuid":"a","summonerId":7,"gameName":"A","tagLine":"TEST"}]})),
        )
    }

    fn vote(game: u64, result: Result<Value>) -> MockRequest {
        MockRequest {
            method: Method::POST,
            endpoint: VOTE,
            body: Some(json!({"honorType":"HEART","summonerId":7,"puuid":"a","gameId":game})),
            result,
        }
    }

    #[test]
    fn worker_preserves_the_loading_sequence_then_votes_and_returns_once() {
        let session = || get(SESSION, Ok(session(42, "EndOfGame")));
        let empty = || {
            get(
                BALLOT,
                Ok(json!({"gameId":42,"eligibleAllies":[],
            "eligibleOpponents":[],"votePool":{"votes":0}})),
            )
        };
        let mut client = Lcu::mocked([
            session(),
            empty(),
            session(),
            empty(),
            session(),
            empty(),
            session(),
            ballot(42),
            vote(42, Ok(Value::Null)),
            session(),
            session(),
            post(PLAY_AGAIN, Ok(Value::Null)),
        ]);
        let mut worker = Worker::default();
        let mut config = crate::ready::Config::default();
        let now = Instant::now();
        assert!(
            sample(&mut worker, &mut client, &config, "EndOfGame", now, &|| {
                true
            })
            .is_empty()
        );
        config.honor = true;
        config.auto_lobby = true;
        for seconds in 0..4 {
            let messages = sample(
                &mut worker,
                &mut client,
                &config,
                "EndOfGame",
                now + Duration::from_secs(seconds),
                &|| true,
            );
            match seconds {
                0 => assert_eq!(
                    messages,
                    [
                        "Auto honor: waiting for ballot",
                        "Auto lobby: waiting for honor"
                    ]
                ),
                1 => assert!(messages.is_empty()),
                2 => assert!(messages[0].starts_with("Honor requests acknowledged: 1 of 1")),
                _ => assert_eq!(messages, ["Returning to lobby"]),
            }
            assert_eq!(client.requests, seconds.saturating_sub(1));
        }
        assert_eq!(
            sample(
                &mut worker,
                &mut client,
                &config,
                "Lobby",
                now + Duration::from_secs(4),
                &|| true
            ),
            ["Returned to lobby"]
        );
        client.assert_mock_complete();
    }

    #[test]
    fn obsolete_ballot_between_votes_and_shutdown_before_return_cancel_remaining_dispatches() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let session = || get(SESSION, Ok(session(42, "EndOfGame")));
        for boundary in [BALLOT, VOTE, SESSION] {
            let valid = Arc::new(AtomicBool::new(true));
            let config = crate::ready::Config {
                honor: boundary != SESSION,
                auto_lobby: boundary == SESSION,
                preferred: vec![("a".into(), "A".into())],
                ..Default::default()
            };
            let mut worker = Worker::default();
            let now = Instant::now();
            let mut steps = vec![session()];
            if boundary == SESSION {
                let mut prepare =
                    Lcu::mocked([session(), get(COMPLETION, Ok(json!({"gameId":42})))]);
                sample(
                    &mut worker,
                    &mut prepare,
                    &config,
                    "EndOfGame",
                    now,
                    &|| true,
                );
                prepare.assert_mock_complete();
            } else {
                steps.push(get(
                    BALLOT,
                    Ok(json!({"gameId":42, "votePool":{"votes":2},
                    "eligibleAllies":[{"puuid":"a","summonerId":7},{"puuid":"b","summonerId":8}]})),
                ));
                if boundary == VOTE {
                    steps.push(vote(42, Ok(Value::Null)));
                }
            }
            let mut client = Lcu::mocked(steps);
            let signal = valid.clone();
            client.after_mock = Some(Box::new(move |path| {
                if path == boundary {
                    signal.store(false, Ordering::Release);
                }
            }));
            assert!(
                sample(
                    &mut worker,
                    &mut client,
                    &config,
                    "EndOfGame",
                    now + Duration::from_secs(1),
                    &|| valid.load(Ordering::Acquire)
                )
                .is_empty()
            );
            assert_eq!(worker.honor.completed_game(), None);
            assert_eq!(client.requests, u64::from(boundary == VOTE));
            client.assert_mock_complete();
        }
    }

    #[test]
    fn honor_only_scopes_lost_replies_to_player_and_game_across_reconnects() {
        let mut worker = Worker::default();
        let config = crate::ready::Config {
            honor: true,
            ..Default::default()
        };
        let now = Instant::now();
        let mut sends = 0;
        for (i, (player, game, ballot_id, send)) in [
            ("first", 42, 42, true),
            ("", 42, 42, false),
            ("second", 42, 42, true),
            ("first", 42, 42, false),
            ("", 43, 42, false),
            ("", 43, 43, true),
            ("", 42, 42, false),
        ]
        .into_iter()
        .enumerate()
        {
            if !player.is_empty() {
                worker.change_player(player);
            }
            let mut steps = vec![
                get(SESSION, Ok(session(game, "EndOfGame"))),
                ballot(ballot_id),
            ];
            if send {
                steps.push(vote(
                    game,
                    if i == 0 {
                        Err("Client request timed out".into())
                    } else {
                        Ok(Value::Null)
                    },
                ));
            }
            let mut client = Lcu::mocked(steps);
            client.generation = i as u64 + 1;
            let messages = sample(
                &mut worker,
                &mut client,
                &config,
                "EndOfGame",
                now + Duration::from_secs(i as u64 * 2),
                &|| true,
            );
            if i < 2 {
                assert_eq!(messages, ["Auto honor stopped: outcome unknown (timeout)"]);
            } else if send {
                assert!(messages[0].starts_with("Honor requests acknowledged"));
            }
            assert_eq!(
                worker.honor.completed_game(),
                (send && i != 0).then_some(game)
            );
            sends += client.requests;
            client.assert_mock_complete();
        }
        assert_eq!(sends, 3);
    }

    #[test]
    fn rechecks_manual_completion_and_closed_ballots_before_dispatch() {
        let session = || get(SESSION, Ok(session(42, "EndOfGame")));
        let closed = || {
            get(
                BALLOT,
                Ok(json!({"gameId":0,"votePool":{"votes":1},"eligibleAllies":[]})),
            )
        };
        let mut client = Lcu::mocked([
            session(),
            get(COMPLETION, Ok(json!({"gameId":42}))),
            session(),
            get(COMPLETION, Ok(json!({"gameId":42,"fullTeamVote":"bad"}))),
            ballot(42),
            session(),
            get(COMPLETION, Ok(json!({"gameId":42}))),
            session(),
            get(COMPLETION, Ok(json!({"gameId":"+42"}))),
            ballot(42),
            session(),
            get(COMPLETION, Ok(json!({"gameId":42}))),
            session(),
            ballot(42),
            session(),
            closed(),
            session(),
            ballot(42),
            session(),
            closed(),
            session(),
            get(BALLOT, Err("Client request failed".into())),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut config = config();
        for index in 0..10 {
            config.honor = index >= 5;
            tracker.tick(
                &mut client,
                &config,
                Some("EndOfGame"),
                None,
                start + Duration::from_secs(index),
                |_| {},
            );
            assert_eq!(tracker.stage == Stage::Honor, index % 2 == 1);
        }
        assert_eq!(client.requests, 0);
        client.assert_mock_complete();
    }

    #[test]
    fn ambiguous_or_rejected_skip_and_return_survive_toggles_and_reconnect() {
        for (phase, path) in [("PreEndOfGame", SKIP), ("EndOfGame", PLAY_AGAIN)] {
            for error in [
                "Client returned HTTP 403",
                "Client returned HTTP 500",
                "Client request timed out",
            ] {
                let read = || get(SESSION, Ok(session(42, phase)));
                let mut client = Lcu::mocked([
                    read(),
                    read(),
                    post(path, Err(error.into())),
                    read(),
                    read(),
                ]);
                let mut tracker = Tracker::default();
                let start = Instant::now();
                let mut config = config();
                for i in 0..5 {
                    if i == 2 {
                        config.auto_lobby = false;
                        tracker.configure(&config);
                        config.auto_lobby = true;
                        tracker.configure(&config);
                    }
                    if i == 3 {
                        client.generation += 1;
                    }
                    tracker.tick(
                        &mut client,
                        &config,
                        Some(phase),
                        Some(42),
                        start + Duration::from_secs(i),
                        |_| {},
                    );
                }
                assert!(tracker.stage == Stage::Stopped);
                assert_eq!(client.requests, 1);
                client.assert_mock_complete();
            }
        }
    }

    #[test]
    fn honor_only_remembers_new_recipients_after_an_observed_zero_and_game_switch() {
        let session = |game| get(SESSION, Ok(session(game, "EndOfGame")));
        let mut client = Lcu::mocked([
            session(42),
            get(
                BALLOT,
                Ok(json!({"gameId":42,"votePool":{"votes":0},"eligibleAllies":[{"puuid":"a"}]})),
            ),
            session(42),
            get(
                BALLOT,
                Ok(
                    json!({"gameId":42,"votePool":{"votes":1},"eligibleAllies":[{"puuid":"a"}],
                "honoredPlayers":[{"recipientPuuid":"a"}]}),
                ),
            ),
            session(43),
            get(
                BALLOT,
                Ok(json!({"gameId":43,"votePool":{"votes":1},"eligibleAllies":[]})),
            ),
            session(42),
            ballot(42),
        ]);
        let mut worker = Worker::default();
        let config = crate::ready::Config {
            honor: true,
            ..Default::default()
        };
        let now = Instant::now();
        for i in 0..4 {
            let messages = sample(
                &mut worker,
                &mut client,
                &config,
                "EndOfGame",
                now + Duration::from_secs(2 * i),
                &|| true,
            );
            if i == 1 {
                assert!(messages[0].contains("client already recorded"));
            }
            if i == 3 {
                assert!(messages[0].contains("earlier activity"));
            }
        }
        assert_eq!(client.requests, 0);
        client.assert_mock_complete();
    }

    #[test]
    fn recipient_seen_only_by_the_lobby_read_vetoes_a_later_vote() {
        let session = || get(SESSION, Ok(session(42, "EndOfGame")));
        let mut client = Lcu::mocked([
            session(),
            get(
                BALLOT,
                Ok(json!({"gameId":42,"votePool":{"votes":0},"eligibleAllies":[]})),
            ),
            session(),
            get(
                BALLOT,
                Ok(
                    json!({"gameId":42,"votePool":{"votes":1},"eligibleAllies":[],
                "honoredPlayers":[{"recipientPuuid":"a"}]}),
                ),
            ),
            session(),
            ballot(42),
            session(),
            ballot(42),
        ]);
        let mut worker = Worker::default();
        let config = crate::ready::Config {
            honor: true,
            auto_lobby: true,
            ..Default::default()
        };
        let now = Instant::now();
        for seconds in [0, 2] {
            sample(
                &mut worker,
                &mut client,
                &config,
                "EndOfGame",
                now + Duration::from_secs(seconds),
                &|| true,
            );
            assert!(worker.lobby.stage == Stage::Honor);
        }
        assert_eq!(client.requests, 0);
        client.assert_mock_complete();
    }

    #[test]
    fn conflicting_same_game_read_withdraws_zero_vote_permission_without_starting_a_new_batch() {
        let session = || get(SESSION, Ok(session(42, "EndOfGame")));
        let zero = || {
            get(
                BALLOT,
                Ok(json!({"gameId":42,"votePool":{"votes":0},"eligibleAllies":[{"puuid":"a"}]})),
            )
        };
        let mut client = Lcu::mocked([
            session(),
            zero(),
            session(),
            zero(),
            session(),
            ballot(42),
            session(),
            ballot(42),
            session(),
            ballot(42),
        ]);
        let mut worker = Worker::default();
        let config = crate::ready::Config {
            honor: true,
            auto_lobby: true,
            ..Default::default()
        };
        let now = Instant::now();
        for seconds in 0..3 {
            sample(
                &mut worker,
                &mut client,
                &config,
                "EndOfGame",
                now + Duration::from_secs(seconds),
                &|| true,
            );
            assert_eq!(worker.lobby.stage == Stage::Honor, seconds != 0);
        }
        assert_eq!(worker.honor.completed_game(), None);
        assert_eq!(client.requests, 0);
        client.assert_mock_complete();
    }

    #[test]
    fn revision_during_return_republishes_unknown_result_without_replaying_or_losing_review() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let session = || get(SESSION, Ok(session(42, "EndOfGame")));
        let completed = || get(COMPLETION, Ok(json!({"gameId":42})));
        let mut client = Lcu::mocked([
            session(),
            completed(),
            session(),
            completed(),
            post(PLAY_AGAIN, Err("Client request timed out".into())),
        ]);
        let valid = Arc::new(AtomicBool::new(true));
        let signal = valid.clone();
        client.after_mock = Some(Box::new(move |path| {
            if path == PLAY_AGAIN {
                signal.store(false, Ordering::Release);
            }
        }));
        let mut worker = Worker::default();
        let mut config = config();
        config.report_review = false;
        let now = Instant::now();
        let mut notices = Vec::new();
        let mut matches = Vec::new();
        for i in 0..4 {
            if i == 1 {
                config.report_review = true;
            }
            if i == 2 {
                valid.store(true, Ordering::Release);
                worker.configure(&config);
            }
            worker.tick(
                &mut Turn {
                    client: &mut client,
                    generation: 1,
                    current: &|| valid.load(Ordering::Acquire),
                },
                &config,
                Some("EndOfGame"),
                now + Duration::from_secs(i),
                |_| unreachable!(),
                |event| match event {
                    Update::MatchEnded { game_id, .. } => matches.push(game_id),
                    Update::Notice { message, .. } => notices.push((i, message)),
                },
            );
        }
        assert_eq!(matches, [42]);
        assert_eq!(
            notices,
            [(
                2,
                "Auto lobby stopped: Play Again outcome unknown (timeout)".into()
            )]
        );
        assert_eq!(client.requests, 1);
        client.assert_mock_complete();
    }

    #[test]
    fn manual_loading_ballot_waits_through_repeated_zero_and_then_populated_reads() {
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut notices = Vec::new();
        for (index, (votes, allies)) in [
            (0, json!([])),
            (0, json!([])),
            (1, json!([])),
            (1, json!([{"puuid":"a"}])),
        ]
        .into_iter()
        .enumerate()
        {
            let mut client = Lcu::mocked([
                get(SESSION, Ok(session(42, "EndOfGame"))),
                get(COMPLETION, Ok(json!({"gameId":0}))),
                get(
                    BALLOT,
                    Ok(json!({"gameId":42,"votePool":{"votes":votes},
                    "eligibleAllies":allies,"eligibleOpponents":[]})),
                ),
            ]);
            tracker.tick(
                &mut client,
                &config(),
                Some("EndOfGame"),
                None,
                start + Duration::from_secs(index as u64),
                |event| {
                    if let Update::Notice { message, .. } = event {
                        notices.push(message);
                    }
                },
            );
            assert!(tracker.stage == Stage::Honor);
            client.assert_mock_complete();
        }
        assert_eq!(notices, ["Auto lobby: waiting for honor"]);
    }

    #[test]
    fn incomplete_responses_cannot_substitute_for_an_explicit_closed_ballot() {
        for honor in [true, false] {
            for response in [
                Ok(Value::Null),
                Ok(json!({})),
                Ok(json!({"gameId":"bad"})),
                Ok(json!({"gameId":-1})),
                Ok(json!({"gameId":"+0","votePool":{"votes":1},"eligibleAllies":[]})),
                Ok(json!({"gameId":42,"votePool":{"votes":"0"},"eligibleAllies":[{"puuid":"a"}]})),
                Ok(json!({"gameId":42,"votePool":{"votes":0}})),
                Ok(json!({"gameId":42,"eligibleAllies":[],"eligibleOpponents":[]})),
                Err("Invalid client response".into()),
            ] {
                let mut steps = vec![get(SESSION, Ok(session(42, "EndOfGame")))];
                if !honor {
                    steps.push(get(COMPLETION, Err("Client request timed out".into())));
                }
                steps.push(get(BALLOT, response));
                let mut client = Lcu::mocked(steps);
                let mut tracker = Tracker::default();
                let mut config = config();
                config.honor = honor;
                tracker.tick(
                    &mut client,
                    &config,
                    Some("EndOfGame"),
                    None,
                    Instant::now(),
                    |_| {},
                );
                assert!(tracker.stage == Stage::Honor);
                client.assert_mock_complete();
            }
        }
    }

    #[test]
    fn missing_game_or_conflicting_phase_cannot_authorize_a_queued_return() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Ok(json!({"phase":"EndOfGame"}))),
            get(BALLOT, Err("Client request failed".into())),
            get(SESSION, Ok(session(42, "EndOfGame"))),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        for (i, phase) in ["EndOfGame", "EndOfGame", "None"].into_iter().enumerate() {
            tracker.tick(
                &mut client,
                &config(),
                Some(phase),
                Some(42),
                start + Duration::from_secs(i as u64),
                |_| {},
            );
        }
        client.assert_mock_complete();
    }

    #[test]
    fn lost_play_again_response_never_replays_the_request() {
        let mut client = Lcu::mocked([
            get(SESSION, Ok(session(42, "EndOfGame"))),
            get(SESSION, Ok(session(42, "EndOfGame"))),
            post(PLAY_AGAIN, Err("Client request timed out".into())),
        ]);
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut notices = Vec::new();
        for i in 0..4 {
            tracker.tick(
                &mut client,
                &config(),
                Some("EndOfGame"),
                Some(42),
                start + Duration::from_secs(i),
                |event| {
                    if let Update::Notice { message, .. } = event {
                        notices.push(message);
                    }
                },
            );
        }
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains("outcome unknown"));
        client.assert_mock_complete();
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
            vote(Err("Client connection changed".into())),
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
                assert!(status.unwrap().contains("Auto honor retrying: not sent"));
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
            get(
                BALLOT,
                Ok(json!({"gameId":0,"votePool":{"votes":1},"eligibleAllies":[]})),
            ),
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
            get(COMPLETION, Ok(json!({"gameId":42,"fullTeamVote":false}))),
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
            post(PLAY_AGAIN, Err("Client connection changed".into())),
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
        assert_eq!(client.requests, 1);
        client.assert_mock_complete();
    }

    #[test]
    fn three_http_500_errors_stop_and_name_the_action_while_idle_startup_sends_nothing() {
        // Three independent games. Never manufacture the second and third
        // errors by repeating an ambiguous mutation in the first game.
        let mut client = Lcu::mocked((42..45).flat_map(|game| {
            [
                get(SESSION, Ok(session(game, "InProgress"))),
                get(SESSION, Ok(session(game, "EndOfGame"))),
                get(SESSION, Ok(session(game, "EndOfGame"))),
                post(PLAY_AGAIN, Err("Client returned HTTP 500".into())),
            ]
        }));
        let mut tracker = Tracker::default();
        let start = Instant::now();
        tracker.tick(&mut client, &config(), Some("None"), None, start, |_| {
            panic!("unexpected idle event")
        });
        let mut notices = Vec::new();
        for game in 42..45 {
            for (index, phase) in ["InProgress", "EndOfGame", "EndOfGame", "EndOfGame"]
                .into_iter()
                .enumerate()
            {
                tracker.tick(
                    &mut client,
                    &config(),
                    Some(phase),
                    Some(game),
                    start + Duration::from_secs((game - 42) * 4 + index as u64),
                    |event| {
                        if let Update::Notice { message, .. } = event {
                            notices.push(message);
                        }
                    },
                );
            }
        }
        assert_eq!(client.requests, 3);
        assert_eq!(
            notices,
            ["Auto lobby stopped: Play Again outcome unknown (HTTP 500)"; 3]
        );
        client.assert_mock_complete();
    }

    #[test]
    fn failed_sequence_skip_is_capped_and_never_attempts_play_again_early() {
        let mut steps = vec![get(SESSION, Ok(session(42, "PreEndOfGame")))];
        for _ in 0..3 {
            steps.push(get(SESSION, Ok(session(42, "PreEndOfGame"))));
            steps.push(post(SKIP, Err("Client connection changed".into())));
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
            "Auto lobby stopped while skipping post-game sequence: not sent (client unavailable or changed)"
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
            get(COMPLETION, Ok(json!({"gameId":42}))),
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
            steps.push(post(PLAY_AGAIN, Err("Client connection changed".into())));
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
