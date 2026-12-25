use super::*;
use crate::{
    lcu::{Lcu, MockRequest},
    stats::{FRIENDS, HISTORY, Match, Participant, RANKED, presentation::Status},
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
fn a_ui_write_cannot_follow_a_player_change_in_the_same_generation() {
    let mut client = Lcu::mocked([player("Current"), rank("GOLD")]);
    let (requests, inbox) = channel(Default::default());
    let mut stale = Model {
        generation: 1,
        connected: true,
        ..Model::default()
    };
    stale.player.puuid = "Previous".into();
    let mut state = State::default();
    let write = Job::Control(controls::Action::Status("must not be sent".into()));
    let mut loading = Some(write.label());
    requests.submit(&stale, &mut state, write).unwrap();
    let mut current = stale.clone();
    current.player.puuid = "Current".into();
    let mut calls = 0;
    let mut completed = false;
    let mut refresh = connected();
    inbox.run(
        &mut client,
        |lcu| {
            calls += 1;
            if calls == 3 {
                // First iteration identifies the player and drops the stale
                // write. The next iteration must still serve current work.
                requests
                    .submit(&current, &mut State::default(), Job::Rank)
                    .unwrap();
            }
            refresh(lcu)
        },
        |event| {
            if matches!(event, Event::Session(..)) {
                assert!(event.project(&stale, &mut state, &mut loading));
                assert_eq!(loading, None);
                return true;
            }
            let Event::Completed(1, model, message) = event else {
                panic!("unexpected event")
            };
            assert_eq!(model.player.puuid, "Current");
            assert!(message.is_empty() && !model.ranks.is_empty());
            completed = true;
            false
        },
    );
    assert!(completed);
    client.assert_mock_complete();
}

#[test]
fn waiting_for_identity_never_admits_an_account_command_but_allows_local_launch() {
    let model = Model {
        generation: 1,
        connected: true,
        ..Model::default()
    };
    let (requests, inbox) = channel(Default::default());
    let mut state = State::default();
    for job in [
        Job::Control(controls::Action::Misc(crate::misc::Action::FriendRequests(
            false,
        ))),
        Job::Control(controls::Action::Misc(crate::misc::Action::Refund(
            String::new(),
        ))),
        Job::Control(controls::Action::Status("test".into())),
        Job::Draft(champ_select::Action::Dodge(None)),
        Job::Social(crate::stats::Social::Block),
        Job::Builds(crate::builds::Action::DeleteRunes(Default::default())),
    ] {
        assert!(!job.allowed_for(&model));
        assert_eq!(
            requests.submit(&model, &mut state, job),
            Err("Waiting for the connected player")
        );
        assert!(matches!(
            inbox.jobs.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
    }
    let offline = Model::default();
    requests
        .submit(
            &offline,
            &mut state,
            Job::Control(controls::Action::LaunchLegacy),
        )
        .unwrap();
    assert!(matches!(
        inbox.jobs.try_recv(),
        Ok(Work::Foreground(
            0,
            _,
            Job::Control(controls::Action::LaunchLegacy)
        ))
    ));
}

#[test]
fn background_reports_only_retry_a_full_queue_and_worker_loss_is_observable() {
    let (requests, inbox) = channel(Default::default());
    let model = identified_model();
    let mut state = State::default();
    assert_eq!(requests.try_load_report(&model, 42), Ok(true));
    assert_eq!(requests.try_load_report(&model, 43), Ok(false));
    drop(inbox);
    assert!(Event::Stopped.project(&model, &mut state, &mut None));
    assert_eq!(
        requests.try_load_report(&model, 43),
        Err("Stats worker unavailable")
    );
}

#[test]
fn foreground_worker_loss_and_closing_cannot_leave_controls_busy() {
    let closing = Arc::new(AtomicBool::new(false));
    let (requests, inbox) = channel(closing.clone());
    let model = identified_model();
    let mut state = State::default();
    let mut loading = Some(Job::Rank.label());
    requests.submit(&model, &mut state, Job::Rank).unwrap();
    drop(inbox);
    assert!(Event::Stopped.project(&model, &mut state, &mut loading));
    assert!(loading.is_none());
    assert_eq!(
        requests.submit(&model, &mut state, Job::Rank),
        Err("Stats worker unavailable")
    );
    closing.store(true, Ordering::Relaxed);
    assert_eq!(
        requests.submit(&model, &mut state, Job::Rank),
        Err("Application closing")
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

#[test]
fn history_and_detail_recover_across_the_native_fixture_sequence() {
    use Status::{Empty, Failed, Loading, Ready, Unrequested};
    let (requests, inbox) = channel(Default::default());
    let (sink, events) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(move || fixture::run_history(inbox, gate, |e| sink.send(e).is_ok()));
        let (requests, release) = (requests, release);
        let mut state = State::default();
        let mut model = session(&events);
        assert_eq!(state.snapshot(&model).history, Unrequested);
        for (job, generation, history, detail, ids, shown, message) in [
            (Job::History, 2, Unrequested, Unrequested, &[][..], None, ""),
            (Job::History, 2, Ready, Unrequested, &[42, 7], None, ""),
            (Job::Detail(42), 3, Unrequested, Unrequested, &[], None, ""),
            (Job::History, 3, Empty, Unrequested, &[], None, ""),
            (
                Job::History,
                3,
                Failed,
                Unrequested,
                &[],
                None,
                "Client request timed out",
            ),
            (Job::History, 3, Ready, Unrequested, &[42, 7], None, ""),
            (
                Job::Detail(42),
                3,
                Ready,
                Failed,
                &[42, 7],
                None,
                "No match participants",
            ),
            (
                Job::Detail(42),
                3,
                Ready,
                Ready,
                &[42, 7],
                Some((1, 42)),
                "",
            ),
            (Job::Detail(7), 3, Ready, Ready, &[42, 7], Some((2, 7)), ""),
            // Reopen the cached first game with no additional mock reads.
            (
                Job::Detail(42),
                3,
                Ready,
                Ready,
                &[42, 7],
                Some((1, 42)),
                "",
            ),
            (Job::History, 3, Ready, Unrequested, &[7, 42], None, ""),
            (
                Job::Detail(42),
                3,
                Ready,
                Ready,
                &[7, 42],
                Some((2, 42)),
                "",
            ),
        ] {
            let mut loading = Some(job.label());
            let selected = if let Job::Detail(id) = job {
                Some(id)
            } else {
                None
            };
            requests.submit(&model, &mut state, job).unwrap();
            for _ in 0..3 {
                let view = state.snapshot(&model);
                if let Some(id) = selected {
                    assert_eq!((view.detail, view.selected), (Loading, Some(id)));
                    assert!(view.game.is_none_or(|(_, game, _)| game.id == id));
                } else {
                    assert_eq!(view.history, Loading);
                }
            }
            assert!(requests.submit(&model, &mut state, Job::History).is_err());
            release.send(()).unwrap();
            let event = next(&events);
            assert!(event.project(&model, &mut state, &mut loading));
            assert_eq!(loading, None);
            let (result, error) = match event {
                Event::Session(m, e) | Event::MatchRead(_, m, e) => (m, e),
                _ => panic!("unexpected history event"),
            };
            model = result;
            assert_eq!(model.generation, generation);
            assert_eq!(
                model.player.puuid,
                if generation == 2 { "Second" } else { "Current" }
            );
            assert_eq!(error, message);
            if detail == Failed {
                for _ in 0..2 {
                    assert!(!next(&events).project(&model, &mut state, &mut loading));
                }
            }
            let view = state.snapshot(&model);
            assert_eq!((view.history, view.detail), (history, detail));
            assert_eq!(view.matches.iter().map(|m| m.id).collect::<Vec<_>>(), ids);
            assert_eq!(view.game.map(|(i, m, _)| (i, m.id)), shown);
            if let Some((_, game, players)) = view.game {
                assert_eq!(view.selected, Some(game.id));
                assert_eq!(players[0].team, 100);
                assert_eq!(
                    players[1].match_rank(game),
                    if game.id == 42 {
                        "Gold IV"
                    } else {
                        "Silver III"
                    }
                );
                assert_eq!(
                    players[0].person.name,
                    if game.id == 42 { "Current" } else { "Teammate" }
                );
            }
            if detail == Unrequested {
                assert!(view.selected.is_none());
            }
        }
    });
    assert!(events.try_recv().is_err());
}

fn identified_model() -> Model {
    let mut model = Model {
        generation: 1,
        connected: true,
        ..Default::default()
    };
    model.player.puuid = "first".into();
    model
}

fn take_read(inbox: &Inbox) -> Arc<Request> {
    let Work::MatchRead(read) = inbox.jobs.try_recv().unwrap() else {
        panic!("untagged read")
    };
    read
}

#[test]
fn only_the_current_click_can_publish_a_selected_game_or_end_loading() {
    let (jobs, inbox) = channel(Default::default());
    let mut model = identified_model();
    let mut state = State::default();
    model.matches = [42, 7]
        .map(|id| Match {
            id,
            ..Default::default()
        })
        .into();
    assert!(jobs.submit(&model, &mut state, Job::Detail(8)).is_err());
    assert!(inbox.jobs.try_recv().is_err());
    jobs.submit(&model, &mut state, Job::Detail(42)).unwrap();
    let first = take_read(&inbox);
    let mut loading = Some(Job::Detail(42).label());
    let failed = Event::MatchRead(first.clone(), model.clone(), "timeout".into());
    assert!(failed.project(&model, &mut state, &mut loading));
    let ready = |row: usize| {
        let mut result = model.clone();
        result.detail = Some((model.matches[row].clone(), vec![Participant::default()]));
        result
    };
    let late = Event::MatchRead(first, ready(0), String::new());
    for (index, id) in [42, 7].into_iter().enumerate() {
        jobs.submit(&model, &mut state, Job::Detail(id)).unwrap();
        let current = take_read(&inbox);
        loading = Some(Job::Detail(id).label());
        for old in [
            &failed,
            &late,
            &Event::Completed(1, model.clone(), String::new()),
        ] {
            assert!(!old.project(&model, &mut state, &mut loading));
            assert_eq!(loading, Some(Job::Detail(id).label()));
            assert_eq!(state.snapshot(&model).selected, Some(id));
        }
        let result = ready(index);
        let success = Event::MatchRead(current, result.clone(), String::new());
        assert!(success.project(&model, &mut state, &mut loading));
        assert!(!failed.project(&result, &mut state, &mut loading));
        let (number, game, _) = state.snapshot(&result).game.unwrap();
        assert_eq!((number, game.id), (index + 1, id));
        let mut foreign = result.clone();
        foreign.player.puuid = "other".into();
        let snapshot = state.snapshot(&foreign);
        assert_eq!(snapshot.history, Status::NoContext);
        assert!(snapshot.matches.is_empty() && snapshot.game.is_none());
        foreign.player.puuid = model.player.puuid.clone();
        foreign.generation += 1;
        assert!(state.snapshot(&foreign).game.is_none());
    }
}

#[test]
fn identity_change_and_reconnect_disown_old_success_and_error_even_for_the_same_player() {
    let (jobs, inbox) = channel(Default::default());
    let mut model = Model::default();
    let mut state = State::default();
    assert_eq!(state.snapshot(&model).history, Status::NoContext);
    model.connected = true;
    assert!(jobs.submit(&model, &mut state, Job::History).is_err());
    model = identified_model();
    for (generation, player) in [(1, "other"), (2, "other"), (3, "first")] {
        jobs.submit(&model, &mut state, Job::History).unwrap();
        let old = take_read(&inbox);
        let mut loading = Some(Job::History.label());
        let mut replacement = identified_model();
        replacement.generation = generation;
        replacement.player.puuid = player.into();
        assert!(!old.current(&replacement));
        let session = Event::Session(replacement.clone(), String::new());
        assert!(session.project(&model, &mut state, &mut loading));
        assert_eq!(loading, None);
        assert_eq!(state.snapshot(&replacement).history, Status::Unrequested);
        jobs.submit(&replacement, &mut state, Job::History).unwrap();
        let current = take_read(&inbox);
        loading = Some(Job::History.label());
        for message in ["", "old failure"] {
            let event = Event::MatchRead(old.clone(), model.clone(), message.into());
            assert!(!event.project(&replacement, &mut state, &mut loading));
            assert_eq!(loading, Some(Job::History.label()));
            assert_eq!(state.snapshot(&replacement).history, Status::Loading);
        }
        let result = Event::MatchRead(current, replacement.clone(), "new failure".into());
        assert!(result.project(&replacement, &mut state, &mut loading));
        assert_eq!(state.snapshot(&replacement).history, Status::Failed);
        model = replacement;
    }
}

#[test]
fn match_admission_and_worker_loss_never_report_a_queued_read_as_success() {
    let closing = Arc::new(AtomicBool::new(false));
    let (jobs, inbox) = channel(closing.clone());
    let model = identified_model();
    let mut state = State::default();
    assert!(jobs.try_submit(1, Job::Rank));
    let error = jobs.submit(&model, &mut state, Job::History).unwrap_err();
    assert!(error.contains("not queued"));
    assert_eq!(state.snapshot(&model).history, Status::Failed);
    assert!(matches!(inbox.jobs.try_recv(), Ok(Work::Job(1, Job::Rank))));
    jobs.submit(&model, &mut state, Job::History).unwrap();
    let mut loading = Some(Job::History.label());
    let read = take_read(&inbox);
    drop(inbox);
    assert!(Event::Stopped.project(&model, &mut state, &mut loading));
    assert_eq!(loading, None);
    let late = Event::MatchRead(read, model.clone(), String::new());
    assert!(!late.project(&model, &mut state, &mut loading));
    assert_eq!(state.snapshot(&model).history, Status::Failed);
    assert_eq!(
        jobs.submit(&model, &mut state, Job::History),
        Err("Stats worker unavailable")
    );
    closing.store(true, Ordering::Relaxed);
    assert_eq!(
        jobs.submit(&model, &mut state, Job::History),
        Err("Application closing")
    );
    assert!(!state.pending());
}

#[test]
fn wrong_game_and_same_generation_player_change_cannot_poison_match_caches() {
    let mut client = Lcu::mocked([
        player("First"),
        fixture::champions(),
        fixture::games(&[42]),
        get(
            fixture::GAME,
            Ok(json!({"gameId":7,"participants":[{"gameName":"Wrong"}]})),
        ),
        fixture::game(42, "First"),
        get(FRIENDS, Ok(json!([]))),
        fixture::opponent_rank(),
        player("Second"),
        fixture::games(&[42]),
        fixture::game(42, "Second"),
        get(FRIENDS, Ok(json!([]))),
        fixture::opponent_rank(),
        get(HISTORY, Ok(json!({}))),
    ]);
    let mut service = Service::default();
    service.reset(1, true);
    for name in ["First", "Second"] {
        service.identify(&mut client).unwrap();
        assert!(service.model.matches.is_empty() && service.model.detail.is_none());
        service.run(&mut client, Job::History).unwrap();
        if name == "First" {
            assert!(service.run(&mut client, Job::Detail(42)).is_err());
            assert!(service.model.detail.is_none());
            assert_eq!(service.model.matches[0].id, 42);
        }
        for _ in 0..2 {
            service.run(&mut client, Job::Detail(42)).unwrap();
            let (game, rows) = service.model.detail.as_ref().unwrap();
            assert_eq!((game.id, rows[0].person.name.as_str()), (42, name));
        }
    }
    assert_eq!(
        service.run(&mut client, Job::History).unwrap_err(),
        "Invalid match history"
    );
    assert!(service.model.matches.is_empty() && service.model.detail.is_none());
    client.assert_mock_complete();
}

#[test]
fn partial_identity_recovers_and_only_usable_history_rows_can_be_selected() {
    let mut rows = vec![
        json!({}),
        json!({"gameId": 0, "participants":[{}]}),
        json!({"gameId": 42, "participants":[null]}),
    ];
    let malformed = json!({"games":{"games":rows}});
    for id in [42, 42, 7].into_iter().chain(8..=22) {
        rows.push(json!({"gameId":id,"participants":[{}]}));
    }
    let mut client = Lcu::mocked([
        get(
            "/lol-summoner/v1/current-summoner",
            Ok(json!({"gameName":"Current"})),
        ),
        player("Current"),
        fixture::champions(),
        get(HISTORY, Ok(malformed)),
        get(HISTORY, Ok(json!({"games":{"games":rows}}))),
        get(fixture::GAME, Ok(json!({"participants":[null]}))),
    ]);
    let mut service = Service::default();
    service.reset(1, true);
    let state = State::default();
    service.identify(&mut client).unwrap();
    assert!(needs_identity(&service.model));
    assert_eq!(state.snapshot(&service.model).history, Status::NoContext);
    service.identify(&mut client).unwrap();
    assert!(!needs_identity(&service.model));
    assert_eq!(state.snapshot(&service.model).history, Status::Unrequested);
    assert!(service.run(&mut client, Job::History).is_err());
    service.run(&mut client, Job::History).unwrap();
    let ids: Vec<_> = service.model.matches.iter().map(|m| m.id).collect();
    assert_eq!(ids, [42].into_iter().chain(7..=21).collect::<Vec<_>>());
    assert!(service.run(&mut client, Job::Detail(42)).is_err());
    assert!(service.model.detail.is_none());
    client.assert_mock_complete();
}

#[test]
fn post_read_disconnect_publishes_only_a_reset_and_worker_stop_wakes_pending_read() {
    let (jobs, inbox) = channel(Default::default());
    let mut state = State::default();
    let mut model = identified_model();
    let mut client = Lcu::mocked([player("first"), fixture::champions(), fixture::games(&[42])]);
    jobs.submit(&model, &mut state, Job::History).unwrap();
    let mut loading = Some(Job::History.label());
    let mut refreshes = 0;
    inbox.run(
        &mut client,
        |c| {
            refreshes += 1;
            if refreshes == 3 {
                c.generation += 1;
                return Ok(false);
            }
            Ok(true)
        },
        |event| {
            if matches!(event, Event::Session(..)) {
                return true;
            }
            assert!(event.project(&model, &mut state, &mut loading));
            let Event::MatchRead(_, result, _) = event else {
                panic!("missing read")
            };
            model = result;
            false
        },
    );
    assert_eq!(loading, None);
    assert_eq!(model.generation, 2);
    assert!(model.matches.is_empty());
    assert_eq!(state.snapshot(&model).history, Status::NoContext);
    client.assert_mock_complete();

    let (jobs, inbox) = channel(Default::default());
    let (tx, events) = mpsc::channel();
    // Lose delivery after dispatch. The worker exits without a MatchRead.
    let mut sink = Sink(|e| !matches!(e, Event::MatchRead(..)) && tx.send(e).is_ok());
    let mut client = Lcu::mocked([player("first"), fixture::champions(), fixture::games(&[42])]);
    model = identified_model();
    jobs.submit(&model, &mut state, Job::History).unwrap();
    loading = Some(Job::History.label());
    inbox.run(&mut client, connected(), &mut sink.0);
    drop(sink);
    model = session(&events);
    let stopped = next(&events);
    assert!(matches!(stopped, Event::Stopped));
    assert!(stopped.project(&model, &mut state, &mut loading));
    assert_eq!(loading, None);
    assert_eq!(state.snapshot(&model).history, Status::Failed);
    assert!(jobs.submit(&model, &mut state, Job::History).is_err());
    client.assert_mock_complete();
}
