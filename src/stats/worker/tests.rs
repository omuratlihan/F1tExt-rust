use super::*;
use crate::{
    lcu::{Lcu, MockRequest},
    stats::{HISTORY, RANKED},
};
use fixture::{get, player, rank};
use serde_json::json;
use std::sync::mpsc::Receiver;

const WAIT: Duration = Duration::from_secs(5);

fn next(events: &Receiver<Event>) -> Event {
    events.recv_timeout(WAIT).expect("missing worker event")
}

fn connected() -> impl FnMut(&mut Lcu) -> lcu::Result<bool> {
    let deadline = Instant::now() + WAIT;
    move |_| {
        assert!(Instant::now() < deadline, "worker did not terminate");
        Ok(true)
    }
}

fn session(events: &Receiver<Event>) -> Model {
    let Event::Session(model, status) = next(events) else {
        panic!("expected session")
    };
    assert!(model.connected && status.is_empty());
    model
}

#[test]
fn history_survives_rank_failure_and_explicit_retry() {
    let mut client = Lcu::mocked([
        player("Current"),
        get(
            "/lol-game-data/assets/v1/champion-summary.json",
            Ok(json!([{"id":22,"name":"Ashe"}])),
        ),
        get(
            HISTORY,
            Ok(json!({"games":{"games":[{"gameId":42,"participants":[{"championId":22}]}]}})),
        ),
        get(RANKED, Err("Client request timed out".into())),
        rank("GOLD"),
    ]);
    let (requests, inbox) = channel(Default::default());
    let (sink, events) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| inbox.run(&mut client, connected(), |e| sink.send(e).is_ok()));
        // The sender is owned inside the scope, so unwinding disconnects before join.
        let jobs = requests;
        let mut model = session(&events);
        for (job, expected) in [
            (Job::History, ""),
            (Job::Rank, "Client request timed out"),
            (Job::Rank, ""),
        ] {
            let mut loading = Some(job.label());
            assert!(jobs.try_submit(model.generation, job));
            let event = next(&events);
            assert!(event.accept(&model, &mut loading));
            let Event::Completed(1, result, error) = event else {
                panic!("expected completion")
            };
            assert_eq!(loading, None);
            assert_eq!(error, expected);
            model = result;
            assert_eq!(model.player.puuid, "Current");
            assert_eq!(model.matches.len(), 1);
            assert_eq!(model.matches[0].id, 42);
            assert_eq!(model.matches[0].champion, "Ashe");
        }
        assert_eq!(model.ranks, ["Solo/Duo: Gold 0 LP"]);
    });
    client.assert_mock_complete();
    assert!(events.try_recv().is_err());
}

#[test]
fn held_success_and_failure_cannot_finish_a_reconnected_request() {
    let (requests, inbox) = channel(Default::default());
    let (sink, events) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(move || fixture::run(inbox, gate, |e| sink.send(e).is_ok()));
        let (requests, release) = (requests, release);
        for owner in ["First", "Second"] {
            let model = session(&events);
            assert_eq!(model.player.puuid, owner);
            assert!(requests.try_submit(model.generation, Job::Rank));
            release.send(()).unwrap();
        }
        let mut model = session(&events);
        assert_eq!(model.player.puuid, "Current");
        assert_eq!(model.generation, 3);
        for expected in ["Client request timed out", ""] {
            assert!(requests.try_submit(model.generation, Job::Rank));
            release.send(()).unwrap();
            let mut loading = Some(Job::Rank.label());
            let event = next(&events);
            assert!(event.accept(&model, &mut loading));
            let Event::Completed(3, result, error) = event else {
                panic!("expected current result")
            };
            assert_eq!(error, expected);
            assert_eq!(loading, None);
            model = result;
        }
        let mut loading = Some(Job::History.label());
        for (owner, failure) in [(1, false), (2, true)] {
            let late = next(&events);
            assert!(
                matches!(&late, Event::Completed(g, _, error) if *g == owner && error.is_empty() != failure)
            );
            assert!(!late.accept(&model, &mut loading));
            assert_eq!(loading, Some(Job::History.label()));
        }
        assert_eq!(model.ranks, ["Solo/Duo: Gold 0 LP"]);
    });
}

#[test]
fn post_job_disconnect_does_not_relabel_a_completion_or_run_stale_work() {
    let mut client = Lcu::mocked([
        player("Old"),
        get(RANKED, Err("old failure".into())),
        player("New"),
        rank("GOLD"),
    ]);
    let (requests, inbox) = channel(Default::default());
    let (sink, events) = mpsc::channel();
    let (started, waiting) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    client.after_mock = Some(Box::new(move |endpoint| {
        if endpoint == RANKED && started.send(()).is_ok() {
            gate.recv_timeout(WAIT).unwrap();
        }
    }));
    assert!(requests.try_submit(1, Job::Rank));
    let mut refreshes = 0;
    thread::scope(|scope| {
        scope.spawn(|| {
            inbox.run(
                &mut client,
                |c| {
                    refreshes += 1;
                    match refreshes {
                        3 | 4 => {
                            c.generation = 2;
                            Ok(false)
                        }
                        5.. => {
                            c.generation = 3;
                            Ok(true)
                        }
                        _ => Ok(true),
                    }
                },
                |e| sink.send(e).is_ok(),
            )
        });
        let (requests, resume, waiting) = (requests, resume, waiting);
        assert_eq!(session(&events).player.puuid, "Old");
        waiting.recv_timeout(WAIT).unwrap();
        drop(waiting);
        assert!(requests.try_submit(1, Job::History));
        assert!(!requests.try_submit(1, Job::Mastery));
        resume.send(()).unwrap();
        let late = next(&events);
        assert!(matches!(&late, Event::Completed(1, m, _) if !m.connected && m.generation == 2));
        let Event::Session(offline, _) = next(&events) else {
            panic!("missing disconnect")
        };
        // Before the disconnect has been projected, the reset still terminates
        // the original request. It cannot finish a request on the new projection.
        let mut loading = Some(Job::Rank.label());
        assert!(late.accept(
            &Model {
                generation: 1,
                ..Default::default()
            },
            &mut loading
        ));
        assert!(loading.is_none());
        let mut loading = Some("pending");
        assert!(!late.accept(&offline, &mut loading));
        assert_eq!(loading, Some("pending"));
        let current = session(&events);
        assert_eq!(current.player.puuid, "New");
        assert!(requests.try_submit(current.generation, Job::Rank));
        assert!(
            matches!(next(&events), Event::Completed(3, m, e) if m.ranks.len() == 1 && e.is_empty())
        );
    });
    client.assert_mock_complete();
}

#[test]
fn final_exit_finishes_in_flight_work_and_skips_the_queued_write() {
    let closing = Arc::new(AtomicBool::new(false));
    let (requests, inbox) = channel(closing.clone());
    let mut client = Lcu::mocked([player("Current"), rank("GOLD")]);
    let (started, waiting) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    client.after_mock = Some(Box::new(move |endpoint| {
        if endpoint == RANKED {
            started.send(()).unwrap();
            gate.recv_timeout(WAIT).unwrap();
        }
    }));
    let (sink, events) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| inbox.run(&mut client, connected(), |e| sink.send(e).is_ok()));
        let (requests, resume) = (requests, resume);
        let model = session(&events);
        assert!(requests.try_submit(model.generation, Job::Rank));
        waiting.recv_timeout(WAIT).unwrap();
        assert!(requests.try_submit(model.generation, Job::Control(controls::Action::ShowClient)));
        closing.store(true, Ordering::Relaxed);
        resume.send(()).unwrap();
        assert!(
            matches!(next(&events), Event::Completed(1, m, e) if m.ranks.len() == 1 && e.is_empty())
        );
    });
    client.assert_mock_complete();
    assert!(events.try_recv().is_err());
}

#[test]
fn idle_disconnect_and_lost_sink_close_both_request_slots() {
    let mut client = Lcu::mocked([player("Current")]);
    let (requests, inbox) = channel(Default::default());
    drop(requests);
    let (sink, events) = mpsc::channel();
    inbox.run(&mut client, connected(), |event| sink.send(event).is_ok());
    assert_eq!(session(&events).player.puuid, "Current");
    client.assert_mock_complete();

    let mut client = Lcu::mocked([player("Current")]);
    let (requests, inbox) = channel(Default::default());
    assert!(requests.try_submit(1, Job::Rank));
    drop(events);
    inbox.run(&mut client, connected(), |event| sink.send(event).is_ok());
    client.assert_mock_complete();
    assert!(!requests.try_submit(1, Job::Rank));
    let mut state = patch::State::Waiting;
    let model = Model {
        connected: true,
        generation: 1,
        ..Default::default()
    };
    assert!(state.poll(Instant::now(), &model, &requests.patch));
    assert!(
        matches!(state, patch::State::Failed { error, .. } if error == "Patch worker unavailable")
    );
}

#[test]
fn uncertain_write_is_not_confirmed_or_replayed_when_delivery_fails() {
    let mut client = Lcu::mocked([
        player("Current"),
        MockRequest {
            method: reqwest::Method::PUT,
            endpoint: "/lol-chat/v1/me",
            body: Some(json!({"statusMessage":"test"})),
            result: Err("Client request timed out".into()),
        },
    ]);
    let (requests, inbox) = channel(Default::default());
    assert!(requests.try_submit(1, Job::Control(controls::Action::Status("test".into()))));
    let mut trace = Vec::new();
    inbox.run(&mut client, connected(), |event| match event {
        Event::Session(_, _) => {
            trace.push("session");
            true
        }
        Event::Completed(1, model, error) => {
            assert_eq!(error, "Client request timed out");
            assert!(model.controls.notice.is_empty());
            trace.push("timeout");
            false
        }
        _ => panic!("unexpected event"),
    });
    assert_eq!(trace, ["session", "timeout"]);
    client.assert_mock_complete();
    assert!(!requests.try_submit(1, Job::Rank));
}

#[test]
fn patch_slot_is_independent_and_patch_only_mode_rejects_jobs() {
    let model = Model {
        connected: true,
        generation: 1,
        ..Default::default()
    };
    let (requests, inbox) = channel(Default::default());
    let mut state = patch::State::Waiting;
    assert!(state.poll(Instant::now(), &model, &requests.patch));
    assert!(requests.try_submit(1, Job::Rank));
    let mut client = Lcu::mocked([
        player("Current"),
        get("/lol-patch/v1/game-version", Ok(json!("16.22.1"))),
        rank("GOLD"),
    ]);
    inbox.run(&mut client, connected(), |event| match event {
        Event::Session(_, _) => true,
        Event::Completed(1, m, _) => {
            assert!(state.poll(state.deadline().unwrap(), &m, &requests.patch));
            assert_eq!(state.version(), Some("16.22"));
            false
        }
        _ => panic!("unexpected event"),
    });
    client.assert_mock_complete();

    let (requests, inbox) = channel(Default::default());
    let patch = inbox.into_patch_receiver();
    assert!(!requests.try_submit(1, Job::History));
    let mut state = patch::State::Waiting;
    assert!(state.poll(Instant::now(), &model, &requests.patch));
    assert!(patch.try_recv().unwrap().current(&model));
}
