//! Match reads use the worker's model for data and one foreground state for
//! admission, outcomes and selection. Taking a snapshot never schedules work.
use super::{Job, Match, Model, Participant};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    NoContext,
    #[default]
    Unrequested,
    Loading,
    Empty,
    Ready,
    Failed,
}

// Each admitted click has its own allocation. Keeping the receipt alive also
// prevents identity reuse across a retry of the very same match.
pub struct Request {
    generation: u64,
    player: String,
    game: Option<u64>,
}

impl Request {
    pub(super) fn current(&self, model: &Model) -> bool {
        model.connected && self.generation == model.generation && self.player == model.player.puuid
    }

    pub(super) fn job(&self) -> Job {
        self.game.map_or(Job::History, Job::Detail)
    }
}

#[derive(Default)]
pub struct State {
    // Retain the owner after completion too. A different model must not
    // inherit an earlier selection even if both players share a game.
    last: Option<Arc<Request>>,
    history: Status,
    detail: Status,
    selected: Option<u64>,
}

pub struct Snapshot<'a> {
    pub history: Status,
    pub detail: Status,
    pub matches: &'a [Match],
    pub selected: Option<u64>,
    pub game: Option<(usize, &'a Match, &'a [Participant])>,
}

fn identified(model: &Model) -> bool {
    model.connected && !model.player.puuid.is_empty()
}

impl State {
    fn bound(&self, model: &Model) -> bool {
        identified(model) && self.last.as_ref().is_none_or(|r| r.current(model))
    }

    pub fn snapshot<'a>(&self, model: &'a Model) -> Snapshot<'a> {
        if !self.bound(model) {
            return Snapshot {
                history: Status::NoContext,
                detail: Status::NoContext,
                matches: &[],
                selected: None,
                game: None,
            };
        }
        let matches = model.matches.as_slice();
        let game = model.detail.as_ref().and_then(|(game, players)| {
            if Some(game.id) != self.selected || players.is_empty() || self.detail == Status::Failed
            {
                return None;
            }
            let index = matches.iter().position(|row| row.id == game.id)?;
            Some((index + 1, &matches[index], players.as_slice()))
        });
        Snapshot {
            history: if self.history == Status::Unrequested && !matches.is_empty() {
                // A static layout fixture can start with an already populated model.
                Status::Ready
            } else {
                self.history
            },
            detail: self.detail,
            matches,
            selected: self.selected,
            game,
        }
    }

    pub(super) fn submit(
        &mut self,
        model: &Model,
        game: Option<u64>,
        enqueue: impl FnOnce(Arc<Request>) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if !self.bound(model) {
            return Err("Waiting for player identity");
        }
        if self.pending() {
            return Err("Match request already pending");
        }
        if let Some(id) = game
            && !model.matches.iter().any(|row| row.id == id)
        {
            return Err("Match no longer selected");
        }
        let request = Arc::new(Request {
            generation: model.generation,
            player: model.player.puuid.clone(),
            game,
        });
        let result = enqueue(request.clone());
        self.last = Some(request);
        let status = if result.is_ok() {
            Status::Loading
        } else {
            Status::Failed
        };
        if game.is_some() {
            self.selected = game;
            self.detail = status;
        } else {
            self.history = status;
        }
        result
    }

    pub(super) fn pending(&self) -> bool {
        self.history == Status::Loading || self.detail == Status::Loading
    }

    pub(super) fn lost_worker(&mut self) -> bool {
        if self.detail == Status::Loading {
            self.detail = Status::Failed;
        } else if self.history == Status::Loading {
            self.history = Status::Failed;
        } else {
            return false;
        }
        true
    }

    pub(super) fn finish(
        &mut self,
        request: &Arc<Request>,
        current: &Model,
        next: &Model,
        error: &str,
    ) -> bool {
        if !self.pending()
            || !self.last.as_ref().is_some_and(|p| Arc::ptr_eq(p, request))
            || !request.current(current)
            || next.generation < current.generation
        {
            return false;
        }
        if !next.connected {
            *self = Self::default();
            return true;
        }
        if !request.current(next) {
            return false;
        }
        if let Some(id) = request.game {
            if !error.is_empty() {
                self.detail = Status::Failed;
            } else if next
                .detail
                .as_ref()
                .is_some_and(|(m, rows)| m.id == id && !rows.is_empty())
                && next.matches.iter().any(|m| m.id == id)
            {
                self.detail = Status::Ready;
            } else {
                return false;
            }
        } else {
            // A completed history refresh evicts the service's per-match cache.
            // Do not carry a selection or participants across that boundary.
            self.selected = None;
            self.detail = Status::Unrequested;
            self.history = if !error.is_empty() {
                Status::Failed
            } else if next.matches.is_empty() {
                Status::Empty
            } else {
                Status::Ready
            };
        }
        true
    }
}
