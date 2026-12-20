//! Finite, read-only script for the native Stats page. Delay delivery, never HTTP.
use super::{Event, Inbox};
use crate::lcu::{Lcu, MockRequest, Result};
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
    emit: impl FnMut(Event) -> bool + Send + 'static,
) -> (thread::JoinHandle<()>, mpsc::SyncSender<()>) {
    let (release, gate) = mpsc::sync_channel(1);
    let handle = thread::spawn(move || run(inbox, gate, emit));
    (handle, release)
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
