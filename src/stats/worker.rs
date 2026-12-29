//! Serial Stats dispatch. Only the worker owns the client, mutable service and caches.
use super::{
    Job, Model, Service,
    presentation::{Request, State},
};
use crate::{champ_select, controls, game, lcu, patch, reports};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub mod fixture;

pub enum Event {
    Session(Model, String),
    Completed(u64, Model, String),
    MatchRead(Arc<Request>, Model, String),
    Stopped,
    Draft(u64, champ_select::Panel),
    Lobby(u64, game::Panel),
    MiscData {
        generation: u64,
        minimap: Option<f32>,
        champions: Arc<[(u64, String)]>,
    },
    ReportData {
        generation: u64,
        game_id: u64,
        review: reports::Model,
        error: String,
    },
    CounterAvailability(u64, u64, u64, Option<Arc<[u64]>>, String),
    LocalNotice(String),
}

impl Event {
    pub fn project(
        &self,
        current: &Model,
        state: &mut State,
        loading: &mut Option<&'static str>,
    ) -> bool {
        match self {
            Self::MatchRead(request, next, error) => {
                if !state.finish(request, current, next, error) {
                    return false;
                }
                *loading = None;
                true
            }
            Self::Stopped => {
                // The worker may have owned only a background read.
                state.lost_worker();
                *loading = None;
                true
            }
            Self::Session(next, _) if next.generation >= current.generation => {
                if next.generation != current.generation
                    || next.connected != current.connected
                    || next.player.puuid != current.player.puuid
                {
                    // A discarded foreground command has no completion to
                    // release the old account's busy indicator.
                    *loading = None;
                    *state = State::default();
                } else if state.pending() {
                    return false;
                }
                true
            }
            Self::Completed(_, next, _)
                if state.pending()
                    || (next.connected && next.player.puuid != current.player.puuid) =>
            {
                false
            }
            _ => self.accept(current, loading),
        }
    }

    // A post-job refresh may already have reset the snapshot. Its generation
    // cannot tell us which foreground request this completion belongs to.
    fn accept(&self, current: &Model, loading: &mut Option<&'static str>) -> bool {
        match self {
            Self::MatchRead(..) | Self::Stopped => false,
            Self::Session(next, _) => next.generation >= current.generation,
            Self::Completed(owner, next, _) => {
                if *owner != current.generation || next.generation < current.generation {
                    return false;
                }
                *loading = None;
                true
            }
            Self::Draft(g, _)
            | Self::Lobby(g, _)
            | Self::CounterAvailability(g, ..)
            | Self::MiscData { generation: g, .. }
            | Self::ReportData { generation: g, .. } => *g == current.generation,
            Self::LocalNotice(_) => true,
        }
    }
}

enum Work {
    #[cfg(test)]
    Job(u64, Job),
    Foreground(u64, String, Job),
    MatchRead(Arc<Request>),
}

#[derive(Default)]
struct Visible {
    game: AtomicBool,
    misc: AtomicBool,
}

pub struct Requests {
    jobs: mpsc::SyncSender<Work>,
    closing: Arc<AtomicBool>,
    pub patch: mpsc::SyncSender<patch::Query>,
    visible: Arc<Visible>,
}

impl Requests {
    #[cfg(test)]
    fn try_submit(&self, generation: u64, job: Job) -> bool {
        self.jobs.try_send(Work::Job(generation, job)).is_ok()
    }

    pub fn try_load_report(&self, model: &Model, game: u64) -> Result<bool, &'static str> {
        let read = Job::Reports(reports::Action::Load(game));
        self.try_enqueue(model, read)
    }

    // Only temporary queue pressure is retryable. A disconnected sender is terminal.
    fn try_enqueue(&self, model: &Model, job: Job) -> Result<bool, &'static str> {
        if self.closing.load(Ordering::Relaxed) {
            return Err("Application closing");
        }
        if !job.allowed_for(model) {
            return Err("Waiting for the connected player");
        }
        match self.jobs.try_send(Work::Foreground(
            model.generation,
            model.player.puuid.clone(),
            job,
        )) {
            Ok(()) => Ok(true),
            Err(mpsc::TrySendError::Full(_)) => Ok(false),
            Err(mpsc::TrySendError::Disconnected(_)) => Err("Stats worker unavailable"),
        }
    }

    pub fn submit(&self, model: &Model, state: &mut State, job: Job) -> Result<(), &'static str> {
        let game = match job {
            Job::History => None,
            Job::Detail(id) => Some(id),
            _ => {
                return self
                    .try_enqueue(model, job)?
                    .then_some(())
                    .ok_or("Request not queued");
            }
        };
        state.submit(model, game, |request| {
            if self.closing.load(Ordering::Relaxed) {
                return Err("Application closing");
            }
            self.jobs
                .try_send(Work::MatchRead(request))
                .map_err(|e| match e {
                    mpsc::TrySendError::Full(_) => "Match request not queued. Please retry.",
                    mpsc::TrySendError::Disconnected(_) => "Stats worker unavailable",
                })
        })
    }

    pub fn visible(&self, game: bool, misc: bool) {
        self.visible.game.store(game, Ordering::Relaxed);
        self.visible.misc.store(misc, Ordering::Relaxed);
    }
}

pub struct Inbox {
    jobs: mpsc::Receiver<Work>,
    patch: mpsc::Receiver<patch::Query>,
    visible: Arc<Visible>,
    closing: Arc<AtomicBool>,
}

pub fn channel(closing: Arc<AtomicBool>) -> (Requests, Inbox) {
    let (jobs, rx) = mpsc::sync_channel(1);
    let (patch, patch_rx) = mpsc::sync_channel(1);
    let visible = Arc::new(Visible::default());
    (
        Requests {
            jobs,
            closing: closing.clone(),
            patch,
            visible: visible.clone(),
        },
        Inbox {
            jobs: rx,
            patch: patch_rx,
            visible,
            closing,
        },
    )
}

// Signal an unexpected worker exit (including unwinding) without polling.
struct Sink<F: FnMut(Event) -> bool>(F);

impl<F: FnMut(Event) -> bool> Drop for Sink<F> {
    fn drop(&mut self) {
        (self.0)(Event::Stopped);
    }
}

fn needs_identity(model: &Model) -> bool {
    model.player.name.is_empty() || model.player.puuid.is_empty()
}

impl Inbox {
    // Patch-only fixtures must leave the ordinary job channel disconnected.
    pub fn into_patch_receiver(self) -> mpsc::Receiver<patch::Query> {
        self.patch
    }

    pub fn start(self, emit: impl FnMut(Event) -> bool + Send + 'static) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            let mut sink = Sink(emit);
            self.run(
                &mut lcu::Lcu::new(lcu::lockfile()),
                lcu::Lcu::refresh,
                |e| (sink.0)(e),
            );
        })
    }

    fn run(
        self,
        lcu: &mut lcu::Lcu,
        mut refresh: impl FnMut(&mut lcu::Lcu) -> lcu::Result<bool>,
        mut emit: impl FnMut(Event) -> bool,
    ) {
        let Self {
            jobs: rx,
            patch: patch_rx,
            visible,
            closing,
        } = self;
        let mut stats = Service::with_close_flag(closing.clone());
        let mut seen = None;
        let mut next_identity = Instant::now();
        let mut next_invites = Instant::now();
        let mut misc_prefetched = false;
        while !closing.load(Ordering::Relaxed) {
            let (connected, mut message) = match refresh(lcu) {
                Ok(connected) => (connected, String::new()),
                Err(error) => (false, error),
            };
            if seen != Some((lcu.generation, connected)) {
                seen = Some((lcu.generation, connected));
                stats.reset(lcu.generation, connected);
                stats.model.binding = lcu.binding();
                next_identity = Instant::now();
                next_invites = Instant::now();
                misc_prefetched = false;
                if !connected && !emit(Event::Session(stats.model.clone(), message.clone())) {
                    break;
                }
            }
            if connected && Instant::now() >= next_identity && needs_identity(&stats.model) {
                message = stats.identify(lcu).err().unwrap_or_default();
                if refresh(lcu).ok() != Some(true) || lcu.generation != stats.model.generation {
                    continue;
                }
                next_identity = Instant::now() + Duration::from_secs(3);
                if !emit(Event::Session(stats.model.clone(), message)) {
                    break;
                }
            }
            if let Ok(query) = patch_rx.try_recv()
                && query.current(&stats.model)
                && !closing.load(Ordering::Relaxed)
            {
                let result = query.read(lcu);
                if refresh(lcu).ok() != Some(true) || lcu.generation != query.generation {
                    continue;
                }
                query.respond(result);
            }
            match rx.recv_timeout(Duration::from_secs(1)) {
                _ if closing.load(Ordering::Relaxed) => break,
                // The session reset already releases the old loading state. Never
                // label a stale queued job's completion with the new model.
                Ok(work) => {
                    let generation = stats.model.generation;
                    let (job, read) = match work {
                        #[cfg(test)]
                        Work::Job(g, job) if generation == g => (job, None),
                        Work::Foreground(g, owner, job)
                            if generation == g
                                && owner == stats.model.player.puuid
                                && job.allowed_for(&stats.model) =>
                        {
                            (job, None)
                        }
                        Work::MatchRead(request) if request.current(&stats.model) => {
                            (request.job(), Some(request))
                        }
                        _ => continue,
                    };
                    let report_load = match &job {
                        Job::Reports(reports::Action::Load(game_id)) => Some(*game_id),
                        _ => None,
                    };
                    let counter_session = match &job {
                        Job::CounterPickable(_, session, attempt) => {
                            // Deliver draft changes independently. An obsolete availability
                            // reply must neither replace the draft nor hide a game change.
                            if let Some(draft) = stats.refresh_draft(lcu)
                                && !emit(Event::Draft(generation, draft))
                            {
                                break;
                            }
                            Some((*session, *attempt))
                        }
                        _ => None,
                    };
                    let cleanup = matches!(
                        job,
                        Job::Control(controls::Action::Cleanup(_) | controls::Action::LaunchLegacy)
                    );
                    let error = stats.run(lcu, job).err().unwrap_or_default();
                    let local_notice = cleanup.then(|| {
                        if error.is_empty() {
                            stats.model.controls.notice.clone()
                        } else {
                            error.clone()
                        }
                    });
                    if refresh(lcu).ok() != Some(true) || lcu.generation != stats.model.generation {
                        stats.reset(lcu.generation, false);
                        seen = None;
                    }
                    let completed = if let Some(request) = read {
                        Event::MatchRead(request, stats.model.clone(), error)
                    } else if let Some(game_id) = report_load {
                        Event::ReportData {
                            generation,
                            game_id,
                            review: stats.model.reports.clone(),
                            error,
                        }
                    } else if let Some((session, attempt)) = counter_session {
                        Event::CounterAvailability(
                            generation,
                            session,
                            attempt,
                            // Only the matching receipt can publish these IDs.
                            stats.model.draft.pickable.take(),
                            error,
                        )
                    } else {
                        Event::Completed(generation, stats.model.clone(), error)
                    };
                    if !emit(completed) {
                        break;
                    }
                    if let Some(notice) = local_notice
                        && !emit(Event::LocalNotice(notice))
                    {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if connected && visible.game.load(Ordering::Relaxed) {
                        let generation = stats.model.generation;
                        if let Some(draft) = stats.refresh_draft(lcu) {
                            if draft.phase != "Lobby" {
                                stats.model.game.bots = Default::default();
                            }
                            if !emit(Event::Draft(generation, draft)) {
                                break;
                            }
                        }
                        if matches!(
                            stats.model.draft.phase.as_str(),
                            "None" | "Lobby" | "Matchmaking" | "ReadyCheck" | "ChampSelect"
                        ) && Instant::now() >= next_invites
                        {
                            let mut panel = stats.model.game.clone();
                            if panel.queues.is_empty() {
                                panel.queues = game::queues(lcu, generation).unwrap_or_default();
                            }
                            let _ = game::refresh_invites(lcu, generation, &mut panel);
                            if panel != stats.model.game {
                                stats.model.game = panel.clone();
                                if !emit(Event::Lobby(generation, panel)) {
                                    break;
                                }
                            }
                            next_invites = Instant::now() + Duration::from_secs(3);
                        }
                    }
                    if connected && !misc_prefetched && visible.misc.load(Ordering::Relaxed) {
                        misc_prefetched = true;
                        let generation = stats.model.generation;
                        if stats.model.controls.minimap.is_none() {
                            stats.model.controls.minimap =
                                controls::read_minimap(lcu, generation).ok();
                        }
                        stats.load_champion_catalog(lcu);
                        if !emit(Event::MiscData {
                            generation,
                            minimap: stats.model.controls.minimap,
                            champions: stats.model.draft.champions.clone(),
                        }) {
                            break;
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests;
