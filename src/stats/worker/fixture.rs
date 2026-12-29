//! Finite, read-only script for the native Stats page. Delay delivery, never HTTP.
use super::{Event, Inbox};
use crate::lcu::{Lcu, MockRequest, Result};
use crate::stats::{FRIENDS, HISTORY};
use serde_json::{Value, json};
use std::{cell::Cell, sync::mpsc, thread, time::Duration};

pub(super) fn get(endpoint: &'static str, result: Result<Value>) -> MockRequest {
    MockRequest {
        method: reqwest::Method::GET,
        endpoint,
        body: None,
        result,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum History {
    Initial,
    Waiting,
    Loading,
    Empty,
    Failed,
    DetailFailed,
    Detail,
}

// Drive the real presentation state without a worker, transport or synthetic
// UI events. A preview cannot set an arbitrary Game ID or supply a URL.
pub fn seed_history(
    case: History,
    model: &mut super::Model,
    state: &mut super::State,
) -> Result<()> {
    use History::*;
    let detail = matches!(case, Detail | DetailFailed);
    if !detail {
        model.matches.clear();
        model.people.clear();
        model.shared = None;
    }
    if case == Waiting {
        model.player = Default::default();
    }
    if matches!(case, Initial | Waiting) {
        return Ok(());
    }
    let game = detail.then(|| model.matches[0].clone());
    let mut admitted = None;
    state.submit(model, game.as_ref().map(|m| m.id), |request| {
        admitted = Some(request);
        Ok(())
    })?;
    if case == Loading {
        return Ok(());
    }
    if let Some(game) = game
        && case == Detail
    {
        let players = (0..10)
            .map(|i| {
                let mut player = crate::stats::Participant::default();
                player.person = model.people[i].clone();
                player.champion = model.matches[i].champion.clone();
                player.team = if i < 5 { 100 } else { 200 };
                player.lane = ["TOP", "JUNGLE", "MID", "BOT", "SUPPORT"][i % 5];
                player.won = i < 5;
                player.kills = i as u64 + 1;
                player.assists = 3;
                player.kda = format!("{}/2/3", player.kills);
                player.gold = 8900 + i as u64 * 204;
                player.cs = 100 + i as u64 * 13;
                player.level = 15;
                player
            })
            .collect();
        model.detail = Some((game, players));
    }
    let error = if matches!(case, Failed | DetailFailed) {
        "Synthetic read failed"
    } else {
        ""
    };
    if !state.finish(
        &admitted.ok_or("Missing fixture receipt")?,
        model,
        model,
        error,
    ) {
        return Err("Unexpected fixture state".into());
    }
    Ok(())
}

pub(super) fn player(name: &str) -> MockRequest {
    get(
        "/lol-summoner/v1/current-summoner",
        Ok(json!({"gameName":name,"tagLine":"TEST","puuid":name})),
    )
}

pub(super) fn rank(tier: &str) -> MockRequest {
    get(
        crate::stats::RANKED,
        Ok(json!({"queues":[{"queueType":"RANKED_SOLO_5x5","tier":tier}]})),
    )
}

pub fn start(
    inbox: Inbox,
    history: bool,
    emit: impl FnMut(Event) -> bool + Send + 'static,
) -> (thread::JoinHandle<()>, mpsc::SyncSender<()>) {
    let (release, gate) = mpsc::sync_channel(1);
    let handle = thread::spawn(move || {
        let mut sink = super::Sink(emit);
        let emit = |event| (sink.0)(event);
        if history {
            run_history(inbox, gate, emit);
        } else {
            run(inbox, gate, emit);
        }
    });
    (handle, release)
}

pub(super) fn champions() -> MockRequest {
    get(
        "/lol-game-data/assets/v1/champion-summary.json",
        Ok(json!([{"id":22,"name":"Ashe"},{"id":103,"name":"Ahri"}])),
    )
}

pub(super) fn games(ids: &[u64]) -> MockRequest {
    let rows: Vec<_> = ids
        .iter()
        .map(|&id| {
            json!({
                "gameId": id, "queueId": if id == 42 {420} else {440},
                "gameDuration": 1500, "gameCreationDate": "2026-12-17T12:00",
                "participants": [{"championId":if id == 42 {22} else {103},
                    "stats":{"win":id == 42, "kills":5, "deaths":2, "assists":7}}]
            })
        })
        .collect();
    get(HISTORY, Ok(json!({"games":{"games":rows}})))
}

pub(super) const GAME: &str = "/lol-match-history/v1/games/42";
pub(super) const OTHER: &str = "/lol-match-history/v1/games/7";

pub(super) fn game(id: u64, name: &str) -> MockRequest {
    get(
        if id == 42 { GAME } else { OTHER },
        Ok(json!({
            "gameId": id,
            "participants":[
                {"teamId":200,"gameName":"Opponent","puuid":"opponent","championId":103,"stats":{"kills":2,"goldEarned":6000}},
                {"teamId":100,"gameName":name,"championId":22,
                 "stats":{"win":true,"kills":5,"deaths":2,"goldEarned":8000}}
            ]
        })),
    )
}

pub(super) fn opponent_rank() -> MockRequest {
    get(
        "/lol-ranked/v1/ranked-stats/opponent",
        Ok(json!({"queueMap":{
            "RANKED_SOLO_5x5":{"tier":"GOLD","division":"IV"},
            "RANKED_FLEX_SR":{"tier":"SILVER","division":"III"},
        }})),
    )
}

pub(super) fn run_history(
    inbox: Inbox,
    gate: mpsc::Receiver<()>,
    mut emit: impl FnMut(Event) -> bool,
) {
    let friends = || get(FRIENDS, Ok(json!([])));
    let mut client = Lcu::mocked([
        player("First"),
        champions(),
        games(&[7]),
        player("Second"),
        champions(),
        games(&[42, 7]),
        game(42, "Second"),
        friends(),
        opponent_rank(),
        player("Current"),
        champions(),
        games(&[]),
        get(HISTORY, Err("Client request timed out".into())),
        games(&[42, 7]),
        get(GAME, Ok(json!({"participants":[]}))),
        game(42, "Current"),
        friends(),
        opponent_rank(),
        game(7, "Teammate"),
        friends(),
        games(&[7, 42]),
        game(42, "Current"),
        friends(),
    ]);
    let reconnect = Cell::new(false);
    let mut held = Vec::new();
    let mut step = 0;
    inbox.run(
        &mut client,
        |client| {
            if reconnect.replace(false) {
                client.generation += 1;
            }
            Ok(true)
        },
        |event| {
            if let Event::MatchRead(..) = &event {
                step += 1;
                println!("History held step={step}");
                if gate.recv_timeout(Duration::from_secs(30)).is_err() {
                    return false;
                }
                match step {
                    1 | 3 => {
                        held.push(event);
                        reconnect.set(true);
                        return true;
                    }
                    7 => return emit(event) && held.drain(..).all(&mut emit),
                    _ => {}
                }
            }
            emit(event)
        },
    );
    #[cfg(test)]
    client.assert_mock_complete();
}

pub(super) fn run(inbox: Inbox, gate: mpsc::Receiver<()>, mut emit: impl FnMut(Event) -> bool) {
    let mut client = Lcu::mocked([
        player("First"),
        rank("SILVER"),
        player("Second"),
        get(crate::stats::RANKED, Err("Old failure".into())),
        player("Current"),
        get(crate::stats::RANKED, Err("Client request timed out".into())),
        rank("GOLD"),
    ]);
    let reconnect = Cell::new(false);
    let mut held = Vec::new();
    inbox.run(
        &mut client,
        |client| {
            if reconnect.replace(false) {
                client.generation += 1;
            }
            Ok(true)
        },
        |event| {
            if let Event::Completed(owner, _, error) = &event {
                println!("Stats held generation={owner} error={error:?}");
                if gate.recv_timeout(Duration::from_secs(30)).is_err() {
                    return false;
                }
                if *owner < 3 {
                    held.push(event);
                    reconnect.set(true);
                    return true;
                }
                if error.is_empty() {
                    return emit(event) && held.drain(..).all(&mut emit);
                }
            }
            emit(event)
        },
    );
    #[cfg(test)]
    client.assert_mock_complete();
}
