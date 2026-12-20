//! One consumer for the production Stats worker. No rendering or client access.
use f1t_core::stats::{
    Job, Model,
    presentation::{Snapshot, State, Status},
    worker::{self, Event, Requests},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    History,
    Detail(u64),
}

// The existing finite HTTP script accepts only this sequence. Never send
// out-of-order clicks to it. In live mode either read is freely selectable.
use Read::{Detail, History};
pub const SCRIPT: [Read; 12] = [
    History,
    History,
    Detail(42),
    History,
    History,
    History,
    Detail(42),
    Detail(42),
    Detail(7),
    Detail(42),
    History,
    Detail(42),
];

struct Demo {
    gate: mpsc::SyncSender<()>,
    released: bool,
    step: usize,
    // Replay the actual failed read during the next same-game retry.
    failed: Option<Box<Event>>,
}

pub struct Stats {
    model: Model,
    state: State,
    requests: Requests,
    events: mpsc::Receiver<Event>,
    closing: Arc<AtomicBool>,
    demo: Option<Demo>,
    loading: Option<&'static str>,
    pub error: String,
    pub stopped: bool,
    pub rejected: usize,
}

impl Stats {
    pub fn start(live: bool, wake: impl Fn() + Send + 'static) -> (Self, JoinHandle<()>) {
        let closing = Arc::new(AtomicBool::new(false));
        let (requests, inbox) = worker::channel(closing.clone());
        let (tx, events) = mpsc::channel();
        let emit = move |event| {
            if tx.send(event).is_err() {
                return false;
            }
            wake();
            true
        };
        let (handle, demo) = if live {
            (inbox.start(emit), None)
        } else {
            let (handle, gate) = worker::fixture::start(inbox, true, emit);
            (
                handle,
                Some(Demo {
                    gate,
                    step: 0,
                    released: false,
                    failed: None,
                }),
            )
        };
        (
            Self {
                model: Model::default(),
                state: State::default(),
                requests,
                events,
                closing,
                demo,
                loading: None,
                error: String::new(),
                stopped: false,
                rejected: 0,
            },
            handle,
        )
    }

    pub fn snapshot(&self) -> Snapshot<'_> {
        self.state.snapshot(&self.model)
    }

    pub fn player(&self) -> (&str, u64) {
        (&self.model.player.name, self.model.generation)
    }

    pub fn step(&self) -> Option<usize> {
        self.demo.as_ref().map(|demo| demo.step)
    }

    pub fn can_read(&self, read: Read) -> bool {
        !self.stopped
            && self.loading.is_none()
            && self.snapshot().history != Status::NoContext
            && self
                .demo
                .as_ref()
                .is_none_or(|d| SCRIPT.get(d.step) == Some(&read))
    }

    pub fn submit(&mut self, read: Read) {
        if !self.can_read(read) {
            return;
        }
        let job = match read {
            History => Job::History,
            Detail(id) => Job::Detail(id),
        };
        let label = job.label();
        if let Err(error) = self.requests.submit(&self.model, &mut self.state, job) {
            self.error = error.into();
            return;
        }
        self.error.clear();
        self.loading = Some(label);
        if let Some(demo) = &mut self.demo {
            demo.released = false;
            if let Some(old) = demo.failed.take() {
                self.apply(*old);
            }
        }
    }

    pub fn held(&self) -> bool {
        self.loading.is_some() && self.demo.as_ref().is_some_and(|d| !d.released)
    }

    pub fn release(&mut self) {
        if self.held()
            && let Some(demo) = &mut self.demo
        {
            demo.released = demo.gate.try_send(()).is_ok();
        }
    }

    // Called from eframe's logic pass, also when hidden. A closed channel is
    // terminal even if the worker stopped while there was no foreground read.
    pub fn drain(&mut self) {
        while !self.stopped {
            match self.events.try_recv() {
                Ok(event) => self.apply(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => self.apply(Event::Stopped),
            }
        }
    }

    fn apply(&mut self, event: Event) {
        let pending = self.loading.is_some();
        let accepted = event.project(&self.model, &mut self.state, &mut self.loading);
        if matches!(event, Event::Stopped) {
            self.stopped = true;
            self.error = "Stats worker stopped. Restart the prototype.".into();
        } else if !accepted {
            self.rejected += 1;
        } else {
            if pending && let Some(demo) = &mut self.demo {
                demo.step += 1;
                if let Event::MatchRead(request, next, error) = &event
                    && self.state.snapshot(next).detail == Status::Failed
                {
                    demo.failed = Some(Box::new(Event::MatchRead(
                        request.clone(),
                        next.clone(),
                        error.clone(),
                    )));
                }
            }
            if let Event::Session(next, error) | Event::MatchRead(_, next, error) = event {
                self.model = next;
                self.error = error;
            }
        }
    }
}

impl Drop for Stats {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Release);
        // Dropping both senders wakes an idle inbox or a held demo read.
        // The owner joins only after the native event loop has returned.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn closed_response_channel_fails_pending_read_and_close_releases_the_gate() {
        let (tx, wake) = mpsc::channel();
        let (mut stats, worker) = Stats::start(false, move || {
            let _ = tx.send(());
        });
        wake.recv_timeout(Duration::from_secs(5)).unwrap();
        stats.drain();
        stats.submit(History);
        assert_eq!(stats.snapshot().history, Status::Loading);
        stats.events = mpsc::channel().1;
        stats.drain();
        assert!(stats.stopped && !stats.error.is_empty());
        assert_eq!(stats.snapshot().history, Status::Failed);
        assert!(!stats.can_read(History));
        drop(stats);
        // The fixture watchdog is 30 seconds. Dropping the gate must wake it.
        assert_eq!(
            wake.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        worker.join().unwrap();
    }

    #[test]
    fn disconnected_and_partial_sessions_cannot_admit_reads_or_inherit_results() {
        let (tx, wake) = mpsc::channel();
        let (mut stats, worker) = Stats::start(false, move || {
            let _ = tx.send(());
        });
        wake.recv_timeout(Duration::from_secs(5)).unwrap();
        stats.drain();
        stats.submit(History);
        let mut next = stats.model.clone();
        next.generation += 1;
        next.player.puuid.clear();
        stats.apply(Event::Session(next.clone(), "Identifying".into()));
        assert_eq!(stats.snapshot().history, Status::NoContext);
        assert!(!stats.held() && !stats.can_read(History));
        next.connected = false;
        stats.apply(Event::Session(next, "Disconnected".into()));
        assert_eq!(stats.error, "Disconnected");
        assert_eq!(stats.snapshot().history, Status::NoContext);
        drop(stats);
        worker.join().unwrap();
    }
}
