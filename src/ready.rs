use crate::automation::{Feedback, Live, Outcome, Publisher, Scope, Turn, Update};
use crate::lcu::Lcu;
use reqwest::Method;
use std::{
    hash::{BuildHasher, RandomState},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub delay_ms: i32,
    pub honor: bool,
    pub auto_lobby: bool,
    pub report_review: bool,
    #[serde(skip)]
    pub session_generation: u64,
    #[serde(skip)]
    pub preferred: Vec<(String, String)>,
    pub draft: crate::champ_select::Config,
}

impl Config {
    pub fn saved(&self) -> Self {
        let mut config = self.clone();
        config.preferred.clear();
        config.session_generation = 0;
        config.draft.bench = None;
        config
    }

    pub fn clear_session(&mut self) {
        self.preferred.clear();
        self.session_generation = 0;
        self.draft.bench = None;
    }
}

#[derive(Default)]
struct Gate {
    due: Option<Instant>,
    generation: u64,
}
impl Gate {
    fn tick(
        &mut self,
        generation: u64,
        pending: bool,
        now: Instant,
        base: Duration,
        delay: impl FnOnce() -> Duration,
    ) -> bool {
        if self.generation != generation {
            self.due = None;
            self.generation = generation;
        }
        if !pending {
            self.due = None;
            return false;
        }
        let due = self.due.get_or_insert_with(|| now + delay());
        if now < *due {
            return false;
        }
        // Every decision follows the client's current response. A new pending check
        // does not depend on seeing the brief transition back to matchmaking.
        self.due = Some(now + base.max(Duration::from_millis(250)));
        true
    }
}

fn reaction_delay(base_ms: i32) -> Duration {
    let random = RandomState::new();
    let unit = |index| ((random.hash_one(index) >> 11) as f64 + 1.) / ((1u64 << 53) as f64 + 1.);
    let normal =
        |index| (-2. * unit(index).ln()).sqrt() * (std::f64::consts::TAU * unit(index + 1)).cos();
    let reaction = (280. + 95. * normal(0u8)).round().clamp(110., 750.);
    let base = f64::from(base_ms.clamp(0, 10000));
    let bound = (base * 0.45).floor();
    let jitter = (normal(2u8) * (base * 0.15).max(90.))
        .round()
        .clamp(-bound, bound);
    Duration::from_millis((base + jitter + reaction) as u64)
}

#[derive(Default)]
pub struct Check {
    gate: Gate,
    receipt: Option<Outcome>,
    answered: bool,
}

impl Check {
    fn reconnect(&mut self) {
        // No server check ID is available. Keep a dispatch guard for the
        // same player until an answer or a different phase is observed.
        let attempted = !self.answered && self.receipt.is_some();
        *self = Self::default();
        if attempted {
            self.receipt = Some(Outcome::NotSent("already attempted before reconnect"));
        }
    }

    pub fn observe(
        &mut self,
        response: Option<&str>,
        config: &Config,
        delay: impl FnOnce() -> Duration,
        turn: &mut Turn,
        feedback: &mut Feedback,
    ) {
        feedback.scope = Scope::Ready;
        match response {
            Some("None") => {
                if self.answered {
                    *self = Self::default();
                }
                if self.receipt.is_none() {
                    if self.gate.tick(
                        config.session_generation,
                        true,
                        turn.now,
                        Duration::from_millis(config.delay_ms.clamp(0, 10000) as u64),
                        delay,
                    ) {
                        self.receipt = turn.write(
                            Method::POST,
                            "/lol-matchmaking/v1/ready-check/accept",
                            None,
                        );
                    } else {
                        feedback.show("Auto accept", Outcome::Waiting);
                    }
                }
            }
            Some("Accepted" | "Declined") => {
                self.answered = true;
                if response == Some("Declined") {
                    self.receipt = None;
                }
            }
            _ => {
                feedback.problem = Some("Latest ready-check update unavailable.");
            }
        }
        if let Some(receipt) = self.receipt {
            // A manual acceptance has the same readback. Keep the original
            // request result separate, including across missing samples.
            if self.answered {
                feedback.show("Ready check accepted", Outcome::Confirmed);
            }
            feedback.show("Auto accept", receipt);
        }
    }
}

#[derive(Default)]
struct Settings {
    config: Config,
    player: String,
    session: u64,
    revision: u64,
    binding: crate::lcu::Binding,
}

impl Settings {
    fn apply(
        &self,
        previous: &Settings,
        last_player: &mut String,
        check: &mut Check,
        draft: &mut crate::champ_select::Automation,
    ) -> bool {
        // An initially empty identity can resolve without changing either
        // generation. Never forget the last known owner during that gap.
        let new_player = !self.player.is_empty() && self.player != *last_player;
        let changed = new_player
            || previous.config.session_generation != self.config.session_generation
            || previous.session != self.session;
        if new_player {
            last_player.clone_from(&self.player);
            draft.reset_session();
            *check = Check::default();
        } else if changed {
            draft.reconnect();
            check.reconnect();
        } else if !self.config.enabled || previous.config.delay_ms != self.config.delay_ms {
            check.gate = Gate::default();
        }
        draft.configure(&previous.config.draft, &self.config.draft, Instant::now());
        changed
    }
}

pub struct Control {
    tx: mpsc::Sender<Settings>,
    revision: Arc<AtomicU64>,
}

pub struct Inbox {
    rx: mpsc::Receiver<Settings>,
    revision: Arc<AtomicU64>,
    closing: Arc<AtomicBool>,
}

pub fn channel(closing: Arc<AtomicBool>) -> (Control, Inbox) {
    let (tx, rx) = mpsc::channel();
    let revision = Arc::new(AtomicU64::new(0));
    (
        Control {
            tx,
            revision: revision.clone(),
        },
        Inbox {
            rx,
            revision,
            closing,
        },
    )
}

impl Control {
    pub fn current(&self, revision: u64) -> bool {
        self.revision.load(Ordering::Acquire) == revision
    }

    pub fn configure(
        &self,
        config: &Config,
        model: &crate::stats::Model,
        view: &mut crate::ui::View,
    ) {
        let revision = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
        view.automation.expect(revision);
        if self
            .tx
            .send(Settings {
                config: config.clone(),
                player: model.player.puuid.clone(),
                session: view.session,
                revision,
                binding: model.binding.clone(),
            })
            .is_err()
        {
            view.automation.stopped = true;
        }
    }
}

impl Inbox {
    fn current(&self, revision: u64) -> bool {
        !self.closing.load(Ordering::Acquire) && self.revision.load(Ordering::Acquire) == revision
    }
}

// A worker exit (including unwinding) invalidates any displayed pending status.
struct End<F: Fn(Option<Update>) -> bool>(F);
impl<F: Fn(Option<Update>) -> bool> Drop for End<F> {
    fn drop(&mut self) {
        (self.0)(None);
    }
}

pub fn run(
    inbox: Inbox,
    report_honor: impl Fn(u64, String),
    report_bench: impl Fn(crate::champ_select::BenchChoice, String),
    report: impl Fn(Option<Update>) -> bool,
    mut report_postgame: impl FnMut(u64, u64, crate::postgame::Update),
) {
    let report = End(report);
    let mut publisher = Publisher::default();
    let mut client = Lcu::new(crate::lcu::lockfile());
    let mut settings = Settings::default();
    let mut last_player = String::new();
    let mut check = Check::default();
    let mut draft = crate::champ_select::Automation::default();
    let mut riot = None;
    let mut postgame = crate::postgame::Worker::default();
    let mut finished_bench = None;
    while !inbox.closing.load(Ordering::Acquire) {
        let config = &settings.config;
        let next = if config.enabled
            || config.honor
            || config.auto_lobby
            || config.report_review
            || config.draft.enabled()
        {
            match inbox.rx.recv_timeout(Duration::from_millis(250)) {
                Ok(next) => Some(next),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match inbox.rx.recv() {
                Ok(next) => Some(next),
                Err(_) => break,
            }
        };
        if let Some(next) = next {
            let new_player = !next.player.is_empty() && next.player != last_player;
            if next.apply(&settings, &mut last_player, &mut check, &mut draft) {
                if new_player {
                    postgame.change_player(&last_player);
                } else {
                    postgame.reconnect();
                }
                riot = None;
                finished_bench = None;
            }
            postgame.configure(&next.config);
            settings = next;
            continue;
        }

        let revision = settings.revision;
        let mut publish = |feedback| {
            publisher
                .changed(revision, feedback)
                .is_none_or(|update| (report.0)(Some(update)))
        };
        if !inbox.current(revision) {
            continue;
        }
        if client.refresh() != Ok(true) || !settings.binding.matches(&client) {
            if !publish(Feedback {
                problem: Some("Automation paused. Client session unavailable."),
                ..Default::default()
            }) {
                break;
            }
            continue;
        }
        let generation = client.generation;
        let current = || inbox.current(revision) && settings.binding.active();
        let phase = client.get(generation, "/lol-gameflow/v1/gameflow-phase");
        let phase = phase
            .as_ref()
            .ok()
            .and_then(|value| value.as_str())
            .filter(|s| !s.is_empty());
        if !current() {
            continue;
        }
        let mut feedback = Feedback::default();
        if let Some(phase) = phase {
            if matches!(
                phase,
                "None"
                    | "Lobby"
                    | "Matchmaking"
                    | "ChampSelect"
                    | "GameStart"
                    | "InProgress"
                    | "Reconnect"
                    | "WaitingForStats"
                    | "PreEndOfGame"
                    | "EndOfGame"
            ) {
                check = Default::default();
            }
            if phase != "ChampSelect" {
                draft.leave();
                riot = None;
            }
        } else if config.enabled || config.draft.enabled() {
            feedback.problem = Some("Automation paused. Client phase unavailable.");
        }

        if config.enabled && phase == Some("ReadyCheck") {
            let value = client.get(generation, "/lol-matchmaking/v1/ready-check");
            if !current() || client.generation != generation {
                continue;
            }
            let response = value
                .as_ref()
                .ok()
                .and_then(|v| v["playerResponse"].as_str());
            let mut live = Live {
                lcu: &mut client,
                riot: &mut riot,
                generation,
                current: &current,
            };
            check.observe(
                response,
                config,
                || reaction_delay(config.delay_ms),
                &mut Turn::new(Instant::now(), &mut live),
                &mut feedback,
            );
        }

        let choice = config
            .draft
            .bench
            .filter(|choice| Some(*choice) != finished_bench);
        if let Some(choice) = choice {
            let status = if phase.is_some_and(|phase| phase != "ChampSelect") {
                Some("Champ select closed; bench swap cancelled")
            } else if choice.started.elapsed() >= Duration::from_secs(10) {
                Some("Could not take the champion from the bench")
            } else {
                None
            };
            if let Some(status) = status {
                finished_bench = Some(choice);
                report_bench(choice, status.into());
            }
        }
        if phase == Some("ChampSelect") && config.draft.enabled() && current() {
            let session = crate::champ_select::session(&mut client, generation);
            if !current() || client.generation != generation {
                continue;
            }
            match session {
                Ok(session) if draft.owns(&session) => {
                    let mut live = Live {
                        lcu: &mut client,
                        riot: &mut riot,
                        generation,
                        current: &current,
                    };
                    let mut turn = Turn::new(Instant::now(), &mut live);
                    if let Some(choice) = choice
                        && Some(choice) != finished_bench
                        && let Some(status) =
                            crate::champ_select::try_bench(&mut turn, &session, choice)
                    {
                        finished_bench = Some(choice);
                        report_bench(choice, status);
                    }
                    draft.tick(&session, &config.draft, &mut turn, &mut feedback);
                }
                _ => {
                    feedback.problem = Some("Draft unavailable. Could not verify current actions.")
                }
            }
        }
        if !current() || client.generation != generation {
            continue;
        }
        if matches!(phase, Some("ChampSelect" | "ReadyCheck"))
            && (client.refresh() != Ok(true) || client.generation != generation || !current())
        {
            continue;
        }
        if !publish(feedback) {
            break;
        }
        postgame.tick(
            &mut crate::postgame::Turn {
                client: &mut client,
                generation,
                current: &current,
            },
            config,
            phase,
            Instant::now(),
            |status| report_honor(revision, status),
            |update| report_postgame(revision, settings.session, update),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceptance_confirms_the_ready_check_without_rewriting_the_automatic_receipt() {
        let config = Config {
            enabled: true,
            ..Default::default()
        };
        for initial in [
            Outcome::Rejected(403),
            Outcome::Unknown("timeout"),
            Outcome::HttpUnknown(500),
            Outcome::Acknowledged,
        ] {
            let mut check = Check::default();
            let mut script = crate::automation_fixture::Script::with([initial]);
            let now = Instant::now();
            let mut publisher = Publisher::default();
            for (step, response) in [Some("None"), Some("Accepted"), Some("Accepted"), None]
                .into_iter()
                .enumerate()
            {
                let mut feedback = Feedback::default();
                check.observe(
                    response,
                    &config,
                    || Duration::ZERO,
                    &mut Turn::new(now + Duration::from_secs(step as u64), &mut script),
                    &mut feedback,
                );
                assert_eq!(
                    feedback.problem,
                    response
                        .is_none()
                        .then_some("Latest ready-check update unavailable.")
                );
                assert_eq!(feedback.lines.len(), if step == 0 { 1 } else { 2 });
                if step != 0 {
                    assert_eq!(
                        feedback.lines[0].text(&[]),
                        "Ready check accepted - confirmed by client"
                    );
                }
                let receipt = feedback.lines.last().unwrap();
                assert_eq!(receipt.label, "Auto accept");
                assert_eq!(receipt.outcome, initial);
                assert_eq!(publisher.changed(1, feedback).is_some(), step != 2);
                assert_eq!(script.writes.len(), 1);
            }
            assert_eq!(
                script.effects,
                usize::from(matches!(
                    initial,
                    Outcome::Acknowledged | Outcome::Unknown(_)
                ))
            );
        }
    }

    #[test]
    fn late_identity_keeps_the_reconnecting_players_guard_and_releases_it_for_a_new_owner() {
        let mut previous = Settings::default();
        let mut owner = String::new();
        let mut check = Check::default();
        let mut draft = crate::champ_select::Automation::default();
        let mut script = crate::automation_fixture::Script::with([
            Outcome::Unknown("timeout"),
            Outcome::Acknowledged,
        ]);
        let now = Instant::now();
        for (generation, player) in [
            (1, ""),
            (1, "first"),
            (2, ""),
            (2, "first"),
            (3, ""),
            (3, "second"),
        ] {
            let next = Settings {
                player: player.into(),
                session: generation,
                config: Config {
                    session_generation: generation,
                    enabled: !player.is_empty(),
                    ..Default::default()
                },
                ..Default::default()
            };
            next.apply(&previous, &mut owner, &mut check, &mut draft);
            if next.config.enabled {
                let mut status = Feedback::default();
                check.observe(
                    Some("None"),
                    &next.config,
                    || Duration::ZERO,
                    &mut Turn::new(now + Duration::from_secs(generation), &mut script),
                    &mut status,
                );
                match generation {
                    1 => assert_eq!(status.lines[0].outcome, Outcome::Unknown("timeout")),
                    2 => {
                        assert!(matches!(status.lines[0].outcome, Outcome::NotSent(_)));
                        assert_eq!(script.writes.len(), 1);
                    }
                    _ => assert_eq!(status.lines[0].outcome, Outcome::Acknowledged),
                }
            }
            previous = next;
        }
        assert_eq!(script.writes.len(), 2);
    }

    #[test]
    fn pending_check_after_reconnect_cannot_reuse_a_prior_reply_or_repeat_a_write() {
        let mut check = Check::default();
        let config = Config {
            enabled: true,
            ..Default::default()
        };
        let mut script = crate::automation_fixture::Script::with([
            Outcome::Unknown("timeout"),
            Outcome::Acknowledged,
        ]);
        let now = Instant::now();
        for i in 0..4 {
            if i == 1 {
                check.reconnect()
            }
            let mut feedback = Feedback::default();
            check.observe(
                Some(if i == 2 { "Accepted" } else { "None" }),
                &config,
                || Duration::ZERO,
                &mut Turn::new(now + Duration::from_secs(i), &mut script),
                &mut feedback,
            );
            if i == 1 {
                assert!(matches!(feedback.lines[0].outcome, Outcome::NotSent(_)));
                assert_eq!(script.writes.len(), 1);
            } else if i == 2 {
                assert_eq!(feedback.lines[0].label, "Ready check accepted");
                assert_eq!(feedback.lines[0].outcome, Outcome::Confirmed);
                assert!(matches!(feedback.lines[1].outcome, Outcome::NotSent(_)));
                assert_eq!(script.writes.len(), 1);
            }
        }
        assert_eq!(script.writes.len(), 2);
    }

    #[test]
    fn a_new_revision_or_shutdown_cancels_queued_work_and_failed_channels_are_visible() {
        let closing = Arc::new(AtomicBool::new(false));
        let (control, inbox) = channel(closing.clone());
        let mut view = crate::ui::View::default();
        let model = crate::stats::Model::default();
        let config = Config {
            enabled: true,
            session_generation: 7,
            ..Default::default()
        };
        control.configure(&config, &model, &mut view);
        let old = inbox.rx.recv().unwrap();
        assert!(inbox.current(old.revision));
        control.configure(&Config::default(), &model, &mut view);
        assert!(!inbox.current(old.revision));
        let disabled = inbox.rx.recv().unwrap();
        assert!(!disabled.config.enabled);
        control.configure(&config, &model, &mut view);
        let current = inbox.rx.recv().unwrap();
        closing.store(true, Ordering::Release);
        assert!(!inbox.current(current.revision));
        drop(inbox);
        control.configure(&config, &model, &mut view);
        assert!(view.automation.stopped);
        let (tx, rx) = mpsc::channel();
        drop(End(|update| tx.send(update).is_ok()));
        assert!(rx.try_recv().unwrap().is_none());
    }
    #[test]
    fn a_second_check_does_not_require_observing_a_phase_change() {
        let mut gate = Gate::default();
        let t = Instant::now();
        let delay = Duration::ZERO;
        assert!(gate.tick(1, true, t, delay, || delay));
        assert!(!gate.tick(1, false, t + Duration::from_millis(250), delay, || delay));
        assert!(gate.tick(1, true, t + Duration::from_millis(500), delay, || delay));
    }
    #[test]
    fn pending_check_can_be_retried_even_if_the_previous_response_was_not_seen() {
        let mut gate = Gate::default();
        let t = Instant::now();
        let delay = Duration::ZERO;
        assert!(gate.tick(1, true, t, delay, || delay));
        assert!(!gate.tick(1, true, t + Duration::from_millis(100), delay, || delay));
        assert!(gate.tick(1, true, t + Duration::from_millis(250), delay, || delay));
    }
    #[test]
    fn changing_generation_restarts_delay() {
        let mut gate = Gate::default();
        let t = Instant::now();
        let delay = Duration::from_secs(1);
        assert!(!gate.tick(1, true, t, delay, || delay));
        assert!(!gate.tick(2, true, t + delay, delay, || delay));
        assert!(gate.tick(2, true, t + 2 * delay, delay, || delay));
    }
}
