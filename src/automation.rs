//! A single automation worker owns attempts. Only bounded, non-sensitive
//! observations cross the UI boundary.
use crate::lcu::Lcu;
use reqwest::Method;
use serde_json::Value;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Waiting,
    NotSent(&'static str),
    Acknowledged,
    Confirmed,
    Rejected(u16),
    Unknown(&'static str),
    HttpUnknown(u16),
}

impl Outcome {
    pub fn http(code: u16) -> Self {
        match code {
            200..=299 => Self::Acknowledged,
            401 | 403 => Self::Rejected(code),
            _ => Self::HttpUnknown(code),
        }
    }

    pub fn message(self) -> String {
        match self {
            Self::Waiting => "waiting".into(),
            Self::NotSent(reason) => format!("not sent ({reason})"),
            Self::Acknowledged => "request acknowledged".into(),
            Self::Confirmed => "confirmed by client".into(),
            Self::Rejected(code) => format!("access rejected (HTTP {code})"),
            Self::Unknown(reason) => format!("outcome unknown ({reason})"),
            Self::HttpUnknown(code) => format!("outcome unknown (HTTP {code})"),
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub enum Scope {
    #[default]
    General,
    Ready,
    Draft(Option<u64>),
}

#[derive(Clone, PartialEq)]
pub struct Line {
    pub label: String,
    pub action: Option<(usize, u64)>,
    pub champion: Option<(u64, bool)>,
    pub outcome: Outcome,
}

impl Line {
    pub fn text(&self, champions: &[(u64, String)]) -> String {
        let mut label = self.label.clone();
        if let Some((id, from_box)) = self.champion {
            let name = champions
                .iter()
                .find(|(champ, _)| *champ == id)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| format!("#{id}"));
            let source = if from_box { "box" } else { "client hover" };
            label = format!("{label} {name} (from {source})");
        }
        format!("{label} - {}", self.outcome.message())
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Feedback {
    pub scope: Scope,
    pub lines: Vec<Line>,
    pub problem: Option<&'static str>,
}

impl Feedback {
    pub fn visible(&self, panel: &crate::champ_select::Panel) -> bool {
        match self.scope {
            Scope::General => true,
            Scope::Ready => panel.phase == "ReadyCheck",
            Scope::Draft(game) => {
                panel.phase == "ChampSelect" && game == panel.game.filter(|id| *id > 0)
            }
        }
    }

    pub fn show(&mut self, label: impl Into<String>, outcome: Outcome) {
        if self.lines.len() < 24 {
            self.lines.push(Line {
                label: label.into(),
                action: None,
                champion: None,
                outcome,
            });
        }
    }
}

pub struct Update {
    pub revision: u64,
    pub sequence: u64,
    pub feedback: Feedback,
}

#[derive(Default)]
pub struct Publisher {
    sequence: u64,
    last: Option<(u64, Feedback)>,
}

impl Publisher {
    pub fn changed(&mut self, revision: u64, feedback: Feedback) -> Option<Update> {
        if self
            .last
            .as_ref()
            .is_some_and(|(r, old)| *r == revision && *old == feedback)
        {
            return None;
        }
        self.sequence += 1;
        self.last = Some((revision, feedback.clone()));
        Some(Update {
            revision,
            sequence: self.sequence,
            feedback,
        })
    }
}

#[derive(Default)]
pub struct Monitor {
    revision: u64,
    sequence: u64,
    pub feedback: Feedback,
    pub stopped: bool,
}

impl Monitor {
    pub fn expect(&mut self, revision: u64) {
        self.revision = revision;
        self.feedback = Feedback::default();
    }

    pub fn receive(&mut self, update: Update) -> bool {
        if self.stopped || update.revision != self.revision || update.sequence <= self.sequence {
            return false;
        }
        self.sequence = update.sequence;
        self.feedback = update.feedback;
        true
    }
}

// Only one mutating request or blocking preflight per observed draft.
// The next decision must use a fresh session snapshot.
pub trait Client {
    fn write(&mut self, method: Method, path: &str, body: Option<&Value>) -> Option<Outcome>;
    fn pickable(&mut self) -> Option<Value>;
    fn conversation(&mut self) -> Option<String>;
}

pub struct Live<'a> {
    pub lcu: &'a mut Lcu,
    pub riot: &'a mut Option<Lcu>,
    pub generation: u64,
    pub current: &'a dyn Fn() -> bool,
}

impl Client for Live<'_> {
    fn write(&mut self, method: Method, path: &str, body: Option<&Value>) -> Option<Outcome> {
        self.lcu
            .automate(self.generation, method, path, body, self.current)
    }

    fn pickable(&mut self) -> Option<Value> {
        if !(self.current)() {
            return None;
        }
        self.lcu
            .get(
                self.generation,
                "/lol-champ-select/v1/pickable-champion-ids",
            )
            .ok()
    }

    fn conversation(&mut self) -> Option<String> {
        if !(self.current)() {
            return None;
        }
        if self.riot.is_none() {
            *self.riot = Some(Lcu::riot().ok()?);
        }
        let client = self.riot.as_mut()?;
        if !client.refresh().ok()? || !(self.current)() {
            return None;
        }
        let users = client
            .get(client.generation, "/chat/v5/participants")
            .ok()?;
        conversation_id(&users).map(str::to_owned)
    }
}

fn conversation_id(users: &Value) -> Option<&str> {
    let mut rooms = users["participants"]
        .as_array()?
        .iter()
        .filter_map(|user| user["cid"].as_str())
        .filter(|id| id.contains("champ-select"));
    let first = rooms.next()?;
    rooms.all(|id| id == first).then_some(first)
}

pub struct Turn<'a> {
    pub now: Instant,
    pub client: &'a mut dyn Client,
    pub used: bool,
}

impl<'a> Turn<'a> {
    pub fn new(now: Instant, client: &'a mut dyn Client) -> Self {
        Self {
            now,
            client,
            used: false,
        }
    }

    pub fn write(&mut self, method: Method, path: &str, body: Option<&Value>) -> Option<Outcome> {
        if self.used {
            return None;
        }
        self.used = true;
        self.client.write(method, path, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::Outcome::*;
    use crate::automation_fixture::{Script, session};
    use crate::champ_select::{Automation, Config, RANDOM_PICK};
    use crate::ready;
    use serde_json::json;
    use std::time::Duration;

    fn poll(
        draft: &mut Automation,
        script: &mut Script,
        session: &Value,
        config: &Config,
        now: Instant,
    ) -> Feedback {
        let mut result = Feedback::default();
        draft.tick(session, config, &mut Turn::new(now, script), &mut result);
        result
    }

    #[test]
    fn pending_accept_once_per_check_across_missing_samples_and_lost_replies() {
        let mut check = ready::Check::default();
        let config = ready::Config {
            enabled: true,
            session_generation: 7,
            ..Default::default()
        };
        let mut script = Script::with([Unknown("timeout"), Outcome::http(403), Outcome::http(204)]);
        let start = Instant::now();
        let mut sample = |n, answer| {
            let mut feedback = Feedback::default();
            check.observe(
                answer,
                &config,
                || Duration::from_millis(200),
                &mut Turn::new(start + Duration::from_millis(n), &mut script),
                &mut feedback,
            );
            feedback
        };
        assert_eq!(sample(0, Some("None")).lines[0].outcome, Waiting);
        assert_eq!(sample(199, Some("None")).lines[0].outcome, Waiting);
        assert_eq!(
            sample(200, Some("None")).lines[0].outcome,
            Unknown("timeout")
        );
        assert!(sample(500, None).problem.is_some());
        for n in 1..=10 {
            assert_eq!(
                sample(n * 1000, Some("None")).lines[0].outcome,
                Unknown("timeout")
            );
        }
        assert_eq!(sample(11000, Some("Accepted")).lines[0].outcome, Confirmed);
        assert_eq!(sample(11500, None).lines[0].outcome, Confirmed);
        // A new pending check can follow an answered one without an observed phase change.
        sample(12000, Some("None"));
        sample(12200, Some("None"));
        assert_eq!(sample(13000, Some("None")).lines[0].outcome, Rejected(403));
        assert!(sample(14000, Some("Declined")).lines.is_empty());
        sample(15000, Some("None"));
        sample(15200, Some("None"));
        assert_eq!(sample(16000, Some("None")).lines[0].outcome, Acknowledged);
        assert_eq!(script.effects, 2);
        assert_eq!(
            script.writes,
            vec![
                (
                    Method::POST,
                    "/lol-matchmaking/v1/ready-check/accept".into(),
                    None
                );
                3
            ]
        );
        assert_eq!(Outcome::http(401), Rejected(401));
        assert_eq!(Outcome::http(500), HttpUnknown(500));
    }

    #[test]
    fn immediate_and_late_failures_are_visible_without_replay_and_new_actions_can_run() {
        for (index, kind) in [(0, "pick"), (1, "ban")] {
            for late in [false, true] {
                let mut config = Config {
                    chosen: [22, 22],
                    ..Default::default()
                };
                config.immediate[index] = true;
                config.late[index] = late;
                let mut draft = Automation::default();
                let mut script = Script::with([Rejected(403), Unknown("timeout"), Acknowledged]);
                let mut state = session(1, kind, 0);
                let mut now = Instant::now();
                if late {
                    state["timer"]["isInfinite"] = json!(true);
                    poll(&mut draft, &mut script, &state, &config, now);
                    assert!(script.writes.is_empty());
                    state["timer"] = json!({"adjustedTimeLeftInPhase":5000});
                    poll(&mut draft, &mut script, &state, &config, now);
                    assert!(script.writes.is_empty());
                    now += Duration::from_secs(2);
                }
                let first = poll(&mut draft, &mut script, &state, &config, now);
                assert_eq!(first.lines[0].outcome, Rejected(403));
                assert_eq!(script.writes.len(), 1);
                let mut publisher = Publisher::default();
                for i in 0..12 {
                    now += Duration::from_secs(1);
                    let feedback = poll(&mut draft, &mut script, &state, &config, now);
                    assert_eq!(feedback.lines[0].outcome, Rejected(403));
                    assert_eq!(publisher.changed(7, feedback).is_some(), i == 0);
                }
                assert_eq!(script.writes.len(), 1);
                let mut next = session(1, kind, 1);
                let feedback = poll(&mut draft, &mut script, &next, &config, now);
                assert_eq!(feedback.lines[0].outcome, Unknown("timeout"));
                now += Duration::from_secs(1);
                assert_eq!(
                    poll(&mut draft, &mut script, &next, &config, now).lines[0].outcome,
                    Unknown("timeout")
                );
                next["actions"][0][0]["completed"] = json!(true);
                next["actions"][0][0]["championId"] = json!(25);
                assert!(
                    poll(&mut draft, &mut script, &next, &config, now)
                        .lines
                        .is_empty()
                );
                next["actions"][0][0]["championId"] = json!(51);
                assert_eq!(
                    poll(&mut draft, &mut script, &next, &config, now).lines[0].outcome,
                    Confirmed
                );
                let game = session(2, kind, 0);
                poll(&mut draft, &mut script, &game, &config, now);
                assert_eq!(
                    poll(&mut draft, &mut script, &game, &config, now).lines[0].outcome,
                    Acknowledged
                );
                assert_eq!(script.writes.len(), 3);
            }
        }
    }

    #[test]
    fn lost_chat_reply_consumes_only_its_ordinal_even_when_settings_and_game_id_change() {
        let mut config = Config {
            message: "Fixture".into(),
            message_count: 2,
            message_interval: 1000,
            side_notification: true,
            ..Default::default()
        };
        let mut script = Script::with([
            Unknown("transport error"),
            Unknown("timeout"),
            Acknowledged,
            Acknowledged,
        ]);
        script.conversation = Some("champ-select-fixture".into());
        let mut draft = Automation::default();
        let start = Instant::now();
        let mut state = json!({"localPlayerCellId":0,"myTeam":[{"cellId":0,"team":100}]});
        let mut step = |ms, script: &mut Script, state: &Value, config: &Config| {
            poll(
                &mut draft,
                script,
                state,
                config,
                start + Duration::from_millis(ms),
            )
        };
        step(0, &mut script, &state, &config);
        step(250, &mut script, &state, &config);
        let first = step(500, &mut script, &state, &config);
        assert_eq!(first.lines[1].outcome, Unknown("timeout"));
        assert_eq!(script.effects, 2);
        state["gameId"] = json!(42);
        step(750, &mut script, &state, &Config::default());
        let feedback = step(1000, &mut script, &state, &config);
        assert_eq!(feedback.lines[0].outcome, Unknown("transport error"));
        assert_eq!(feedback.lines[1].outcome, Unknown("timeout"));
        state["gameId"] = json!(0);
        assert!(step(1500, &mut script, &state, &config).problem.is_some());
        assert_eq!(script.writes.len(), 2);
        state["gameId"] = json!(42);
        step(1500, &mut script, &state, &config);
        config.message = "Edited fixture".into();
        for ms in [2000, 5000, 8000] {
            let feedback = step(ms, &mut script, &state, &config);
            assert_eq!(feedback.lines[1].outcome, Unknown("timeout"));
            assert_eq!(feedback.lines[2].outcome, Acknowledged);
            assert_eq!(script.writes.len(), 3);
        }
        assert_eq!(script.writes[0].2.as_ref().unwrap()["type"], "celebration");
        assert_eq!(script.writes[1], script.writes[2]);
        assert_eq!(script.writes[1].0, Method::POST);
        assert_eq!(
            script.writes[1].1,
            "/lol-chat/v1/conversations/champ-select-fixture/messages"
        );
        assert_eq!(
            script.writes[1].2,
            Some(json!({"type":"chat","body":"Fixture"}))
        );
        script.conversation = Some("champ-select-next".into());
        state["gameId"] = json!(43);
        config.side_notification = false;
        step(9000, &mut script, &state, &config);
        step(9250, &mut script, &state, &config);
        assert_eq!(script.writes.len(), 4);
        assert!(script.writes[3].1.ends_with("champ-select-next/messages"));
    }

    #[test]
    fn independent_swap_receipts_survive_timeouts_and_transient_slot_loss() {
        let mut draft = Automation::default();
        let mut script = Script::with([Unknown("timeout"), Rejected(401)]);
        let config = Config {
            swap_mode: 2,
            swap_delay: 500,
            ..Default::default()
        };
        let start = Instant::now();
        let state = json!({"gameId":1,"localPlayerCellId":0,"positionSwaps":[{"state":"RECEIVED","id":0}],
            "pickOrderSwaps":[{"state":"RECEIVED","id":0}]});
        for ms in [0, 499, 500, 750, 1250] {
            poll(
                &mut draft,
                &mut script,
                &state,
                &config,
                start + Duration::from_millis(ms),
            );
            assert_eq!(
                script.writes.len(),
                usize::from(ms >= 500) + usize::from(ms >= 1250)
            );
        }
        poll(
            &mut draft,
            &mut script,
            &json!({"gameId":1,"localPlayerCellId":0}),
            &config,
            start + Duration::from_secs(2),
        );
        for ms in [2500, 3500, 4500] {
            let feedback = poll(
                &mut draft,
                &mut script,
                &state,
                &config,
                start + Duration::from_millis(ms),
            );
            assert_eq!(feedback.lines[0].outcome, Unknown("timeout"));
            assert_eq!(feedback.lines[1].outcome, Rejected(401));
        }
        assert_eq!(script.writes.len(), 2);
        assert!(script.writes[0].1.ends_with("position-swaps/0/accept"));
        assert!(script.writes[1].1.ends_with("pick-order-swaps/0/accept"));
    }

    #[test]
    fn reenable_restarts_swap_delay_but_cannot_replay_an_unknown_slot() {
        let mut draft = Automation::default();
        let mut script = Script::with([Unknown("timeout")]);
        let config = Config {
            swap_mode: 1,
            swap_delay: 500,
            ..Default::default()
        };
        let start = Instant::now();
        let state = json!({"gameId":1,"localPlayerCellId":0,
            "positionSwaps":[{"state":"RECEIVED"},{"state":"RECEIVED","id":5}]});
        poll(&mut draft, &mut script, &state, &config, start);
        draft.configure(&config, &Config::default(), start);
        let later = start + Duration::from_secs(5);
        draft.configure(&Config::default(), &config, later);
        poll(&mut draft, &mut script, &state, &config, later);
        assert!(script.writes.is_empty());
        let result = poll(
            &mut draft,
            &mut script,
            &state,
            &config,
            later + Duration::from_millis(500),
        );
        assert_eq!(result.lines[1].outcome, Unknown("timeout"));
        let no_slot = json!({"gameId":1,"localPlayerCellId":0});
        assert!(
            poll(
                &mut draft,
                &mut script,
                &no_slot,
                &config,
                later + Duration::from_secs(1)
            )
            .lines
            .is_empty()
        );
        let switched = Config {
            swap_mode: 2,
            ..config
        };
        let receipt = poll(
            &mut draft,
            &mut script,
            &state,
            &switched,
            later + Duration::from_secs(2),
        );
        assert!(receipt.lines[1].label.contains("decline"));
        assert_eq!(script.writes.len(), 1);
    }

    #[test]
    fn retired_rooms_and_uncertain_drafts_cannot_receive_a_later_message() {
        let rooms = json!({"participants":[{"cid":"champ-select-old"},{"cid":"champ-select-new"}]});
        assert!(conversation_id(&rooms).is_none());
        let mut draft = Automation::default();
        let mut script = Script::with([Unknown("timeout"), Acknowledged]);
        script.conversation = Some("champ-select-old".into());
        let config = Config {
            message: "Fixture".into(),
            ..Default::default()
        };
        let start = Instant::now();
        let run = |ms, game, script: &mut Script, draft: &mut Automation| {
            poll(
                draft,
                script,
                &json!({"gameId":game,"localPlayerCellId":0}),
                &config,
                start + Duration::from_millis(ms),
            )
        };
        run(0, 1, &mut script, &mut draft);
        assert!(run(500, 0, &mut script, &mut draft).problem.is_some());
        assert!(script.writes.is_empty());
        run(750, 1, &mut script, &mut draft);
        draft.leave();
        run(1000, 1, &mut script, &mut draft);
        draft.reset_session();
        run(1250, 2, &mut script, &mut draft);
        run(2000, 2, &mut script, &mut draft);
        assert_eq!(script.writes.len(), 1);
        script.conversation = Some("champ-select-new".into());
        run(2750, 2, &mut script, &mut draft);
        run(3000, 2, &mut script, &mut draft);
        assert_eq!(script.writes.len(), 2);
        assert!(script.writes[1].1.ends_with("champ-select-new/messages"));
    }

    #[test]
    fn phase_bounce_before_game_assignment_cannot_repeat_a_lost_pick() {
        let mut draft = Automation::default();
        let mut script = Script::with([Unknown("timeout"), Acknowledged]);
        let config = Config {
            chosen: [51, 0],
            immediate: [true, false],
            ..Default::default()
        };
        let start = Instant::now();
        for (n, game) in [0, 0, 42, 42, 43].into_iter().enumerate() {
            if n == 3 {
                draft.reconnect()
            }
            let result = poll(
                &mut draft,
                &mut script,
                &session(game, "pick", 0),
                &config,
                start + Duration::from_secs(n as u64),
            );
            if n < 3 {
                assert_eq!(result.lines[0].outcome, Unknown("timeout"));
                assert_eq!(script.writes.len(), 1);
                draft.leave();
            } else if n == 3 {
                assert!(matches!(result.lines[0].outcome, NotSent(_)));
                assert_eq!(script.writes.len(), 1);
            } else {
                assert_eq!(result.lines[0].outcome, Acknowledged);
                assert_eq!(script.writes.len(), 2);
            }
        }
    }

    #[test]
    fn chat_recheck_on_reenable_applies_the_delay_once_and_keeps_the_first_receipt() {
        let mut draft = Automation::default();
        let mut script = Script::with([Unknown("timeout"), Acknowledged]);
        script.conversation = Some("champ-select-fixture".into());
        let config = Config {
            message: "Fixture".into(),
            message_count: 2,
            ..Default::default()
        };
        let state = session(42, "pick", 4);
        let t = Instant::now();
        poll(&mut draft, &mut script, &state, &config, t);
        poll(
            &mut draft,
            &mut script,
            &state,
            &config,
            t + Duration::from_millis(250),
        );
        draft.configure(&config, &Config::default(), t + Duration::from_secs(1));
        let edited = Config {
            message: "Second".into(),
            message_delay: 10000,
            ..config
        };
        let restart = t + Duration::from_secs(2);
        draft.configure(&Config::default(), &edited, restart);
        poll(&mut draft, &mut script, &state, &edited, restart);
        assert_eq!(script.reads, 2);
        poll(
            &mut draft,
            &mut script,
            &state,
            &edited,
            restart + Duration::from_millis(9999),
        );
        assert_eq!(script.writes.len(), 1);
        let result = poll(
            &mut draft,
            &mut script,
            &state,
            &edited,
            restart + Duration::from_secs(10),
        );
        assert_eq!(script.writes.len(), 2);
        assert_eq!(script.writes[1].2.as_ref().unwrap()["body"], "Second");
        assert_eq!(result.lines[0].outcome, Unknown("timeout"));
        assert_eq!(result.lines[1].outcome, Acknowledged);
    }

    #[test]
    fn read_retries_are_bounded_and_an_obsolete_random_pick_cannot_be_dispatched() {
        let mut draft = Automation::default();
        let mut script = Script::default();
        let config = Config {
            immediate: [true, false],
            chosen: [RANDOM_PICK, 0],
            ..Default::default()
        };
        let start = Instant::now();
        let mut state = session(1, "pick", 5);
        state["actions"][0][0]["championId"] = json!(0);
        for ms in [0, 599, 600, 1199, 1200, 1800, 5000] {
            poll(
                &mut draft,
                &mut script,
                &state,
                &config,
                start + Duration::from_millis(ms),
            );
        }
        assert_eq!(script.reads, 3);
        script.pickable = Some(json!([12]));
        state["actions"][0][0]["id"] = json!(6);
        poll(
            &mut draft,
            &mut script,
            &state,
            &config,
            start + Duration::from_secs(6),
        );
        assert_eq!(script.reads, 4);
        state["actions"][0][0]["isInProgress"] = json!(false);
        poll(
            &mut draft,
            &mut script,
            &state,
            &config,
            start + Duration::from_secs(7),
        );
        assert!(script.writes.is_empty());
        let chat = Config {
            message: "Fixture".into(),
            ..Default::default()
        };
        let mut script = Script::default();
        for tick in 0..60 {
            let feedback = poll(
                &mut draft,
                &mut script,
                &state,
                &chat,
                start + Duration::from_millis(8000 + tick * 250),
            );
            if tick > 40 {
                assert!(matches!(feedback.lines[0].outcome, NotSent(_)))
            }
        }
        assert_eq!(script.reads, 14);
        assert!(script.writes.is_empty());
    }

    #[test]
    fn late_success_and_failure_cannot_replace_a_newer_snapshot_or_session() {
        let mut monitor = Monitor::default();
        let mut publisher = Publisher::default();
        let mut next = |revision, status| {
            let mut feedback = Feedback {
                scope: Scope::Draft(Some(4)),
                ..Default::default()
            };
            feedback.show("Auto ban", status);
            publisher.changed(revision, feedback).unwrap()
        };
        monitor.expect(4);
        let success = next(4, Acknowledged);
        let error = next(4, Rejected(403));
        monitor.expect(5);
        let older = next(5, Rejected(401));
        assert!(monitor.receive(next(5, Confirmed)));
        for delayed in [success, error, older] {
            assert!(!monitor.receive(delayed));
        }
        assert_eq!(monitor.feedback.lines[0].outcome, Confirmed);
        let mut panel = crate::champ_select::Panel {
            phase: "ChampSelect".into(),
            game: Some(4),
            ..Default::default()
        };
        assert!(monitor.feedback.visible(&panel));
        panel.game = Some(5);
        assert!(!monitor.feedback.visible(&panel));
    }
}
