//! Fixed offline inputs for --capture-automation. No LCU or HTTP client.
use crate::{
    automation::{Client, Feedback, Monitor, Outcome, Publisher, Turn},
    champ_select, ready,
    stats::Model,
    ui::View,
};
use reqwest::Method;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Script {
    pub writes: Vec<(Method, String, Option<Value>)>,
    pub responses: std::collections::VecDeque<Outcome>,
    pub effects: usize,
    pub reads: usize,
    pub pickable: Option<Value>,
    pub conversation: Option<String>,
}

impl Script {
    pub fn with(responses: impl IntoIterator<Item = Outcome>) -> Self {
        Self {
            responses: responses.into_iter().collect(),
            ..Self::default()
        }
    }
}

impl Client for Script {
    fn write(&mut self, method: Method, path: &str, body: Option<&Value>) -> Option<Outcome> {
        self.writes.push((method, path.into(), body.cloned()));
        let outcome = self
            .responses
            .pop_front()
            .expect("unexpected fixture write");
        // In the lost-reply case the simulated server applied the operation first.
        if matches!(outcome, Outcome::Acknowledged | Outcome::Unknown(_)) {
            self.effects += 1;
        }
        Some(outcome)
    }
    fn conversation(&mut self) -> Option<String> {
        self.reads += 1;
        self.conversation.clone()
    }
    fn pickable(&mut self) -> Option<Value> {
        self.reads += 1;
        self.pickable.clone()
    }
}

pub fn session(game: u64, kind: &str, action: u64) -> Value {
    json!({"gameId":game,"localPlayerCellId":0,
        "actions":[[{"actorCellId":0,"id":action,"type":kind,"completed":false,
            "isInProgress":true,"championId":51}]],
        "timer":{"phase":"BAN_PICK","adjustedTimeLeftInPhase":2000}})
}

pub fn capture(case: &str, model: &mut Model, view: &mut View) -> Result<(), String> {
    let ready = match case {
        "ack" | "confirmed" | "reject" | "unknown" | "stale" => true,
        "instant" | "late" | "ban" | "chat" => false,
        _ => {
            return Err(
                "Expected ack, confirmed, reject, unknown, stale, instant, late, ban or chat"
                    .into(),
            );
        }
    };
    let mut publisher = Publisher::default();
    let mut monitor = Monitor::default();
    let mut check = ready::Check::default();
    let mut draft = champ_select::Automation::default();
    let mut now = Instant::now();
    let mut revision = 1;
    let mut delayed = None;
    if case == "stale" {
        let mut old = Script::with([Outcome::http(403)]);
        let mut feedback = Feedback::default();
        check.observe(
            Some("None"),
            &view.ready,
            || Duration::ZERO,
            &mut Turn::new(now, &mut old),
            &mut feedback,
        );
        delayed = publisher.changed(revision, feedback);
        revision += 1;
        check = ready::Check::default();
    }
    monitor.expect(revision);
    let response = match case {
        "ack" | "confirmed" | "stale" => Outcome::http(204),
        "unknown" | "chat" => Outcome::Unknown("timeout"),
        _ => Outcome::http(403),
    };
    let mut script = Script::with([response]);
    let ban = usize::from(case == "ban");
    let kind = if ban == 1 { "ban" } else { "pick" };
    let session = session(42, kind, 5);
    if ready {
        model.draft.phase = "ReadyCheck".into();
        view.ready.enabled = true;
    } else {
        model.draft.phase = "ChampSelect".into();
        model.draft.active = true;
        model.draft.game = Some(42);
        model.draft.champions = vec![(51, "Caitlyn".into())].into();
        model.draft.owned = Some(model.draft.champions.clone());
        model.draft.timer_phase = "Offline fixture".into();
        view.patch = crate::patch::State::Ready("16.22".into());
        if case == "chat" {
            view.ready.draft.message = "Fixture".into();
            script.conversation = Some("champ-select-fixture".into());
        } else {
            model.draft.turn = kind.into();
            model.draft.local_actions[ban] = Some(5);
            view.ready.draft.chosen[ban] = 51;
            view.ready.draft.late[ban] = case == "late";
            view.ready.draft.immediate[ban] = case != "late";
        }
    }
    let mut updates = 0;
    for sample in 0..16 {
        let mut feedback = Feedback::default();
        let mut turn = Turn::new(now, &mut script);
        if ready {
            let answer = if case == "confirmed" && sample >= 2 {
                "Accepted"
            } else {
                "None"
            };
            check.observe(
                Some(answer),
                &view.ready,
                || Duration::ZERO,
                &mut turn,
                &mut feedback,
            );
        } else {
            draft.tick(&session, &view.ready.draft, &mut turn, &mut feedback);
        }
        if let Some(update) = publisher.changed(revision, feedback) {
            if !monitor.receive(update) {
                return Err("Current update rejected".into());
            }
            updates += 1;
        }
        now += Duration::from_millis(250);
    }
    if case == "stale" {
        if monitor.receive(delayed.ok_or("Missing stale receipt")?) {
            return Err("Obsolete result accepted".into());
        }
        println!("Previous session rejection ignored after new acknowledgement");
    }
    let expected = if case == "confirmed" {
        Outcome::Confirmed
    } else {
        response
    };
    let lines = &monitor.feedback.lines;
    if script.writes.len() != 1
        || lines.len() != if case == "confirmed" { 2 } else { 1 }
        || lines[0].outcome != expected
        || (case == "confirmed"
            && (lines[0].label != "Ready check accepted"
                || lines[1].label != "Auto accept"
                || lines[1].outcome != response))
        || updates > 3
        || !monitor.feedback.visible(&model.draft)
    {
        return Err("Unexpected automation transition".into());
    }
    println!(
        "Offline {case}, 16 samples, 1 write, {} simulated effects, {updates} distinct snapshots, {}",
        script.effects,
        expected.message()
    );
    view.automation = monitor;
    Ok(())
}
