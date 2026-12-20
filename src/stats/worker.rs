//! Serial Stats dispatch. Only the worker owns the client, mutable service and caches.
use super::{Job, Model, Service};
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
    // A post-job refresh may already have reset the snapshot. Its generation
    // cannot tell us which foreground request this completion belongs to.
    pub fn accept(&self, current: &Model, loading: &mut Option<&'static str>) -> bool {
        match self {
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

#[derive(Default)]
struct Visible {
    game: AtomicBool,
    misc: AtomicBool,
}

pub struct Requests {
    jobs: mpsc::SyncSender<(u64, Job)>,
    pub patch: mpsc::SyncSender<patch::Query>,
    visible: Arc<Visible>,
}

impl Requests {
    pub fn try_submit(&self, generation: u64, job: Job) -> bool {
        self.jobs.try_send((generation, job)).is_ok()
    }

    pub fn visible(&self, game: bool, misc: bool) {
        self.visible.game.store(game, Ordering::Relaxed);
        self.visible.misc.store(misc, Ordering::Relaxed);
    }
}

pub struct Inbox {
    jobs: mpsc::Receiver<(u64, Job)>,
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

impl Inbox {
    // Patch-only fixtures must leave the ordinary job channel disconnected.
    pub fn into_patch_receiver(self) -> mpsc::Receiver<patch::Query> {
        self.patch
    }

    pub fn start(self, emit: impl FnMut(Event) -> bool + Send + 'static) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            self.run(&mut lcu::Lcu::new(lcu::lockfile()), lcu::Lcu::refresh, emit);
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
            if connected && Instant::now() >= next_identity && stats.model.player.name.is_empty() {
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
                Ok((generation, _)) if generation != stats.model.generation => continue,
                Ok((generation, job)) => {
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
                    let completed = if let Some(game_id) = report_load {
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
