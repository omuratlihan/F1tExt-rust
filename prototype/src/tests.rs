use super::*;
use Read::{Detail, History};
use Status::{Empty, Failed, Loading, NoContext, Ready, Unrequested};
use std::sync::mpsc;

#[test]
fn live_access_requires_one_exact_argument_and_cannot_enable_tracing() {
    assert_eq!(mode(&[]), Some(Mode::Demo));
    assert_eq!(mode(&["--demo".into()]), Some(Mode::Demo));
    assert_eq!(mode(&["--demo-trace".into()]), Some(Mode::Trace));
    assert_eq!(mode(&["--live-read-only".into()]), Some(Mode::Live));
    for args in [
        vec!["--live-read-only=1".into()],
        vec!["--live-read-only".into(), "--demo-trace".into()],
        vec!["--demo".into(), "--live-read-only".into()],
        vec!["--live".into()],
    ] {
        assert_eq!(mode(&args), None);
    }
}

#[test]
fn offline_worker_drives_the_same_screen_through_reconnects_retry_and_reordering() {
    let (tx, wake) = mpsc::channel();
    let (stats, worker) = Stats::start(false, move || {
        let _ = tx.send(());
    });
    let mut app = App {
        stats,
        trace: false,
        release_at: None,
    };
    let ctx = egui::Context::default();
    let draw = |app: &mut App| {
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        // There is no GPU texture consumer in this headless pass.
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    };
    let wait = || {
        wake.recv_timeout(Duration::from_secs(5))
            .expect("missing worker wake")
    };
    assert_eq!(app.stats.snapshot().history, NoContext);
    app.stats.submit(History);
    assert!(!app.stats.held());
    wait();
    app.stats.drain();
    assert_eq!(app.stats.player(), ("First#TEST", 1));
    assert_eq!(app.stats.snapshot().history, Unrequested);
    for (step, (read, generation, history, detail, shown)) in [
        (History, 2, Unrequested, Unrequested, None),
        (History, 2, Ready, Unrequested, None),
        (Detail(42), 3, Unrequested, Unrequested, None),
        (History, 3, Empty, Unrequested, None),
        (History, 3, Failed, Unrequested, None),
        (History, 3, Ready, Unrequested, None),
        (Detail(42), 3, Ready, Failed, None),
        (Detail(42), 3, Ready, Ready, Some((1, 42))),
        (Detail(7), 3, Ready, Ready, Some((2, 7))),
        (Detail(42), 3, Ready, Ready, Some((1, 42))),
        (History, 3, Ready, Unrequested, None),
        (Detail(42), 3, Ready, Ready, Some((2, 42))),
    ]
    .into_iter()
    .enumerate()
    {
        draw(&mut app);
        draw(&mut app);
        assert!(app.stats.can_read(read));
        assert!(!app.stats.can_read(Detail(999)));
        app.stats.submit(read);
        app.stats.submit(read);
        for _ in 0..3 {
            draw(&mut app);
            assert!(app.stats.held());
            assert!(app.stats.error.is_empty());
            let view = app.stats.snapshot();
            match read {
                History => assert_eq!(view.history, Loading),
                Detail(id) => {
                    assert_eq!((view.detail, view.selected), (Loading, Some(id)));
                    assert!(view.game.is_none());
                }
            }
        }
        if step == 7 {
            // Includes the failed attempt at this very same ID and generation.
            assert_eq!(app.stats.rejected, 3);
        }
        app.stats.release();
        app.stats.release();
        wait();
        if step == 6 {
            wait();
            wait();
        }
        app.stats.drain();
        let view = app.stats.snapshot();
        assert_eq!(app.stats.step(), Some(step + 1));
        assert_eq!(app.stats.player().1, generation);
        assert_eq!((view.history, view.detail), (history, detail));
        let ids: Vec<_> = view.matches.iter().map(|row| row.id).collect();
        if history != Ready {
            assert!(ids.is_empty());
        } else if step >= 10 {
            assert_eq!(ids, [7, 42]);
        } else {
            assert_eq!(ids, [42, 7]);
        }
        assert_eq!(view.game.map(|(n, m, _)| (n, m.id)), shown);
        if let Some((_, game, rows)) = view.game {
            assert_eq!(view.selected, Some(game.id));
            assert_eq!(
                rows[1].match_rank(game),
                if game.id == 42 {
                    "Gold IV"
                } else {
                    "Silver III"
                }
            );
        } else if detail == Failed {
            assert_eq!(view.selected, Some(42));
            assert_eq!(app.stats.rejected, 2);
            assert_eq!(app.stats.error, "No match participants");
        } else {
            assert_eq!(view.selected, None);
            assert_eq!(
                app.stats.error,
                if history == Failed {
                    "Client request timed out"
                } else {
                    ""
                }
            );
        }
    }
    draw(&mut app);
    assert!(!app.stats.can_read(History));
    assert!(!app.stats.can_read(Detail(42)));
    drop(app);
    worker.join().unwrap();
}
