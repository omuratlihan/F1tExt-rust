use crate::{
    lcu,
    stats::{Model, Person},
};
use serde_json::Value;
use std::{
    sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError, TrySendError},
    time::{Duration, Instant},
};

const RETRIES: [u64; 3] = [2, 4, 8];
const CHECK_REPLY: Duration = Duration::from_millis(250);

// The provider keys matchups by major.minor, even for a full LCU build.
pub fn prefix(version: &str) -> Option<String> {
    let mut parts = version.split('.');
    let (major, minor) = (parts.next()?, parts.next()?);
    if version
        .split('.')
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
        || major.parse::<u16>().ok()? == 0
    {
        return None;
    }
    minor.parse::<u16>().ok()?;
    Some(format!("{major}.{minor}"))
}

// A connection can supply its game version before it supplies a summoner.
// Filling in a missing identity does not change that connection's patch.
fn replaced(previous: &Person, current: &Person) -> bool {
    if previous.puuid.is_empty() {
        !previous.name.is_empty() && previous.name != current.name
    } else {
        previous.puuid != current.puuid
    }
}

pub fn context_changed(old: &Model, next: &Model) -> bool {
    old.generation != next.generation
        || old.connected != next.connected
        || replaced(&old.player, &next.player)
}

// Each attempt owns a fresh reply channel. Dropping the receiver on session
// change makes a late success or error undeliverable to the next attempt.
pub struct Query {
    pub generation: u64,
    player: Person,
    reply: Sender<lcu::Result<Value>>,
}

impl Query {
    pub fn current(&self, model: &Model) -> bool {
        model.connected
            && model.generation == self.generation
            && !replaced(&self.player, &model.player)
    }

    pub fn read(&self, lcu: &mut lcu::Lcu) -> lcu::Result<Value> {
        lcu.get(self.generation, "/lol-patch/v1/game-version")
    }

    pub fn respond(self, result: lcu::Result<Value>) {
        // The window may have closed or switched sessions during the GET.
        let _ = self.reply.send(result);
    }
}

#[derive(Default)]
pub enum State {
    #[default]
    Waiting,
    Loading {
        attempt: usize,
        reply: Receiver<lcu::Result<Value>>,
        check_at: Instant,
    },
    Failed {
        error: String,
        attempt: usize,
        retry_at: Option<Instant>,
    },
    Ready(String),
}

impl State {
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Ready(version) => Some(version),
            _ => None,
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Loading { check_at, .. } => Some(*check_at),
            Self::Failed { retry_at, .. } => *retry_at,
            _ => None,
        }
    }

    pub fn retry(&mut self) {
        if matches!(self, Self::Failed { .. }) {
            *self = Self::Waiting;
        }
    }

    fn failed(attempt: usize, error: String, now: Instant) -> Self {
        Self::Failed {
            error,
            attempt,
            retry_at: RETRIES.get(attempt).map(|&s| now + Duration::from_secs(s)),
        }
    }

    // Only AboutToWait drives this. The timer checks a local one-shot reply,
    // never the network. A lost worker drops the sender and resolves as failure.
    pub fn poll(&mut self, now: Instant, model: &Model, tx: &SyncSender<Query>) -> bool {
        if !model.connected {
            return false;
        }
        let attempt = match self {
            Self::Waiting => 0,
            Self::Failed {
                attempt,
                retry_at: Some(due),
                ..
            } if now >= *due => *attempt + 1,
            Self::Loading {
                attempt,
                reply,
                check_at,
            } if now >= *check_at => {
                let result = match reply.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => {
                        *check_at = now + CHECK_REPLY;
                        return false;
                    }
                    Err(TryRecvError::Disconnected) => Err("Patch request interrupted".into()),
                };
                *self = match result {
                    Ok(value) => match value.as_str().and_then(prefix) {
                        Some(version) => Self::Ready(version),
                        None => Self::failed(*attempt, "Invalid client patch".into(), now),
                    },
                    Err(error) => Self::failed(*attempt, error, now),
                };
                return true;
            }
            _ => return false,
        };
        let (sender, reply) = mpsc::channel();
        *self = match tx.try_send(Query {
            generation: model.generation,
            player: model.player.clone(),
            reply: sender,
        }) {
            Ok(()) => Self::Loading {
                attempt,
                reply,
                check_at: now + CHECK_REPLY,
            },
            Err(TrySendError::Full(_)) => Self::failed(attempt, "Patch worker busy".into(), now),
            Err(TrySendError::Disconnected(_)) => {
                Self::failed(attempt, "Patch worker unavailable".into(), now)
            }
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{counter, ui::View};
    use serde_json::json;

    fn connected() -> Model {
        Model {
            generation: 1,
            connected: true,
            ..Default::default()
        }
    }

    #[test]
    fn backoff_is_bounded_and_manual_retry_rearms_only_a_failure() {
        let model = connected();
        let mut state = State::default();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut now = Instant::now();
        for delay in [2, 4, 8, 0] {
            assert!(state.poll(now, &model, &tx));
            let query = rx.try_recv().unwrap();
            state.retry();
            for _ in 0..10 {
                now += CHECK_REPLY;
                assert!(!state.poll(now, &model, &tx));
                assert!(rx.try_recv().is_err());
            }
            query.respond(Err("Client request timed out".into()));
            now += CHECK_REPLY;
            assert!(state.poll(now, &model, &tx));
            assert!(matches!(state, State::Failed { .. }));
            if delay > 0 {
                now += Duration::from_secs(delay);
                assert_eq!(state.deadline(), Some(now));
                assert!(!state.poll(now - Duration::from_millis(1), &model, &tx));
            }
        }
        now += Duration::from_secs(3600);
        assert!(state.deadline().is_none());
        assert!(!state.poll(now, &model, &tx));
        state.retry();
        state.retry();
        assert!(state.poll(now, &model, &tx));
        rx.try_recv().unwrap().respond(Ok(json!("16.22.12.123456")));
        assert!(state.poll(now + CHECK_REPLY, &model, &tx));
        assert_eq!(state.version(), Some("16.22"));
        state.retry();
        assert!(!state.poll(now + Duration::from_secs(60), &model, &tx));
    }

    #[test]
    fn busy_queue_lost_reply_and_closed_worker_are_retryable_failures() {
        let model = connected();
        let now = Instant::now();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut state = State::default();
        let mut previous = State::default();
        previous.poll(now, &model, &tx);
        state.poll(now, &model, &tx);
        assert!(matches!(&state, State::Failed { error, .. } if error.contains("busy")));
        drop(rx.try_recv().unwrap());
        state.retry();
        state.poll(now, &model, &tx);
        drop(rx.try_recv().unwrap());
        assert!(state.poll(now + CHECK_REPLY, &model, &tx));
        assert!(matches!(&state, State::Failed { error, .. } if error.contains("interrupted")));
        drop(rx);
        state.retry();
        state.poll(now + CHECK_REPLY, &model, &tx);
        assert!(matches!(&state, State::Failed { error, .. } if error.contains("unavailable")));
    }

    #[test]
    fn unusable_versions_never_become_ready_or_form_a_provider_request() {
        let now = Instant::now();
        let model = connected();
        let (tx, rx) = mpsc::sync_channel(1);
        for value in [
            Value::Null,
            json!(16.22),
            json!(""),
            json!("16"),
            json!("16."),
            json!("16..2"),
            json!("0.0"),
            json!("16.+2"),
            json!("16.65536"),
            json!("16.22."),
            json!("16.22.bad"),
            json!("16.22&lane=top"),
        ] {
            let mut state = State::default();
            state.poll(now, &model, &tx);
            if let Some(raw) = value.as_str() {
                assert!(
                    counter::Request::new(1, None, 22, "Ashe", counter::Role::Bottom, raw).is_err()
                );
            }
            rx.try_recv().unwrap().respond(Ok(value));
            state.poll(now + CHECK_REPLY, &model, &tx);
            assert!(matches!(state, State::Failed { .. }));
        }
    }

    #[test]
    fn obsolete_replies_and_deadlines_cannot_cross_session_boundaries() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut view = View::default();
        let mut first = connected();
        first.player.puuid = "first".into();
        let now = Instant::now();
        view.patch.poll(now, &first, &tx);
        let late_success = rx.try_recv().unwrap();
        let mut switched = first.clone();
        switched.player.puuid = "second".into();
        assert!(!late_success.current(&switched));
        view.sync_patch(&first, &switched);
        view.patch.poll(now, &switched, &tx);
        let late_failure = rx.try_recv().unwrap();
        let offline = Model {
            generation: 2,
            ..Default::default()
        };
        view.sync_patch(&switched, &offline);
        assert!(!view.patch.poll(now, &offline, &tx));
        assert!(view.patch.deadline().is_none());
        let current = Model {
            generation: 3,
            ..switched.clone()
        };
        assert!(!late_failure.current(&current));
        view.sync_patch(&offline, &current);
        view.patch.poll(now, &current, &tx);
        rx.try_recv().unwrap().respond(Ok(json!("16.23")));
        view.patch.poll(now + CHECK_REPLY, &current, &tx);
        late_success.respond(Ok(json!("16.22")));
        late_failure.respond(Err("Old failure".into()));
        assert!(!view.patch.poll(now + Duration::from_secs(2), &current, &tx));
        assert_eq!(view.patch.version(), Some("16.23"));

        let later = now + Duration::from_secs(3);
        let next = Model {
            generation: 4,
            ..first
        };
        view.sync_patch(&current, &next);
        view.patch.poll(later, &next, &tx);
        rx.try_recv()
            .unwrap()
            .respond(Err("Temporary failure".into()));
        view.patch.poll(later + CHECK_REPLY, &next, &tx);
        let due = view.patch.deadline().unwrap();
        let offline = Model {
            generation: 5,
            ..offline
        };
        view.sync_patch(&next, &offline);
        assert!(!view.patch.poll(due, &offline, &tx));
        assert!(view.patch.deadline().is_none());
        assert!(rx.try_recv().is_err());
    }
}
