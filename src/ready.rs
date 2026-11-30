use crate::lcu::Lcu;
use reqwest::Method;
use std::{
    hash::{BuildHasher, RandomState},
    sync::mpsc,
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

pub fn run(
    rx: mpsc::Receiver<Config>,
    report_honor: impl Fn(String),
    report_bench: impl Fn(crate::champ_select::BenchChoice, String),
    mut report_late: impl FnMut(Option<u64>, crate::champ_select::Completion),
    mut report_postgame: impl FnMut(crate::postgame::Update),
) {
    let mut client = Lcu::new(crate::lcu::lockfile());
    let mut config = Config::default();
    let mut gate = Gate::default();
    let mut bound_generation = None;
    let mut honor = crate::honor::Tracker::default();
    let mut next_honor = Instant::now();
    let mut draft = crate::champ_select::Automation::default();
    let mut postgame = crate::postgame::Tracker::default();
    loop {
        let next = if config.enabled
            || config.honor
            || config.auto_lobby
            || config.report_review
            || config.draft.enabled()
        {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(next) => Some(next),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(next) => Some(next),
                Err(_) => break,
            }
        };
        if let Some(next) = next {
            if config.session_generation != next.session_generation {
                honor = Default::default();
                postgame = Default::default();
                draft = Default::default();
            }
            postgame.configure(&next);
            config = next;
            gate = Gate::default();
            bound_generation = None;
            continue;
        }
        if client.refresh().ok() != Some(true) {
            gate = Gate::default();
            config.enabled = false;
            config.honor = false;
            config.auto_lobby = false;
            config.report_review = false;
            config.draft = Default::default();
            draft = Default::default();
            honor = crate::honor::Tracker::default();
            postgame = crate::postgame::Tracker::default();
            continue;
        }
        let generation = client.generation;
        if *bound_generation.get_or_insert(generation) != generation {
            config.enabled = false;
            config.honor = false;
            config.auto_lobby = false;
            config.report_review = false;
            config.draft = Default::default();
            draft = Default::default();
            honor = crate::honor::Tracker::default();
            postgame = crate::postgame::Tracker::default();
            gate = Gate::default();
            continue;
        }
        let phase = client
            .get(generation, "/lol-gameflow/v1/gameflow-phase")
            .ok();
        let phase = phase.as_ref().and_then(|value| value.as_str());
        let pending = config.enabled
            && phase == Some("ReadyCheck")
            && client
                .get(generation, "/lol-matchmaking/v1/ready-check")
                .ok()
                .is_some_and(|v| v["playerResponse"].as_str() == Some("None"));
        let due = gate.tick(
            generation,
            pending,
            Instant::now(),
            Duration::from_millis(config.delay_ms.clamp(0, 10000) as u64),
            || reaction_delay(config.delay_ms),
        );
        match rx.try_recv() {
            Ok(next) => {
                if config.session_generation != next.session_generation {
                    honor = Default::default();
                    postgame = Default::default();
                    draft = Default::default();
                }
                postgame.configure(&next);
                config = next;
                gate = Gate::default();
                bound_generation = None;
                continue;
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if due {
            let _ = client.request(
                generation,
                Method::POST,
                "/lol-matchmaking/v1/ready-check/accept",
                None,
            );
        }
        if let Some(choice) = config.draft.bench {
            let status = if phase.is_some_and(|phase| phase != "ChampSelect") {
                Some("Champ select closed; bench swap cancelled".into())
            } else if choice.started.elapsed() >= Duration::from_secs(10) {
                Some("Could not take the champion from the bench".into())
            } else {
                None
            };
            if let Some(status) = status {
                config.draft.bench = None;
                report_bench(choice, status);
            }
        }
        if phase == Some("ChampSelect") && config.draft.enabled() {
            if let Ok(session) = crate::champ_select::session(&mut client, generation) {
                match rx.try_recv() {
                    Ok(next) => {
                        if config.session_generation != next.session_generation {
                            honor = Default::default();
                            postgame = Default::default();
                            draft = Default::default();
                        }
                        postgame.configure(&next);
                        config = next;
                        gate = Gate::default();
                        continue;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => break,
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                if let Some(choice) = config.draft.bench
                    && let Some(status) =
                        crate::champ_select::try_bench(&mut client, generation, &session, choice)
                {
                    config.draft.bench = None;
                    report_bench(choice, status);
                }
                let _ = draft.tick(
                    &mut client,
                    generation,
                    &session,
                    &config.draft,
                    &mut report_late,
                );
            }
        } else if phase.is_some() {
            draft = Default::default();
        }
        if config.honor
            && matches!(phase, Some("PreEndOfGame" | "EndOfGame"))
            && Instant::now() >= next_honor
        {
            next_honor = Instant::now() + Duration::from_secs(2);
            if let Ok(Some(status)) = honor.vote(&mut client, generation, &config.preferred) {
                report_honor(status);
            }
        }
        if config.auto_lobby || config.report_review {
            postgame.tick(
                &mut client,
                &config,
                phase,
                honor.completed_game(),
                Instant::now(),
                &mut report_postgame,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
