//! Input goes directly into a private Dear ImGui context. There is no window,
//! platform backend, clipboard, application event loop or job dispatcher.
use super::{CloseAction, Job, Model, Tab, View, save_failure, theme};
use crate::stats::worker::fixture::{History, seed_history};
use imgui::{ConfigFlags, Context, FontConfig, FontSource, Key, MouseButton};

fn with_context(test: impl FnOnce(&mut Context)) {
    let _guard = crate::graphics::TEST_CONTEXT.lock().unwrap();
    let mut context = Context::create();
    context.set_ini_filename(None);
    context.io_mut().display_size = [765., 500.];
    context
        .io_mut()
        .config_flags
        .insert(ConfigFlags::NAV_ENABLE_KEYBOARD);
    theme(context.style_mut());
    context.fonts().add_font(&[FontSource::DefaultFontData {
        config: Some(FontConfig {
            size_pixels: crate::font_cache::SIZE,
            ..Default::default()
        }),
    }]);
    context.fonts().build_rgba32_texture();
    test(&mut context);
}

fn frame(context: &mut Context, view: &mut View, model: &Model) -> Option<Job> {
    let job = view.draw(context.frame(), model, None, "", Some(Tab::Stats), None);
    context.render();
    job
}

#[test]
fn a_full_foreground_queue_is_visible_and_never_sets_a_loading_flag() {
    let (requests, _inbox) = crate::stats::worker::channel(Default::default());
    let model = crate::fixture();
    let mut view = View::default();
    let mut error = String::new();
    let mut loading = None;
    assert_eq!(requests.try_load_report(&model, 42), Ok(true));
    for job in [
        Job::Rank,
        Job::Mastery,
        Job::Inspect(None),
        Job::Control(super::Action::ImportSettings(
            model.generation,
            model.player.puuid.clone(),
        )),
    ] {
        assert!(view.submit(&requests, &model, job, &mut loading, &mut error));
        assert_eq!(error, "Request not queued");
        assert!(loading.is_none());
        assert!(!view.check_import);
    }
}

#[test]
fn worker_loss_clears_background_availability_with_no_silent_resubmission() {
    for in_flight in [true, false] {
        let mut view = View::default();
        let (requests, inbox) = crate::stats::worker::channel(Default::default());
        drop(inbox);
        view.counter_pickable_pending = in_flight;
        view.counter_pickable_needed = !in_flight;
        if in_flight {
            view.stop_availability("Stats worker unavailable");
        } else {
            assert!(view.submit(
                &requests,
                &crate::fixture(),
                Job::CounterPickable(Some(42), 1, 1),
                &mut None,
                &mut String::new()
            ));
        }
        assert!(!view.counter_pickable_pending && !view.counter_pickable_needed);
        assert_eq!(view.counter_availability_error, "Stats worker unavailable");
    }
}

#[test]
fn automatic_build_refresh_waits_for_a_player_then_runs_once() {
    with_context(|ctx| {
        let mut view = View::default();
        view.prepare_preview();
        view.prefs.builds_open = true;
        let mut model = Model {
            connected: true,
            ..Model::default()
        };
        let mut requests = 0;
        for identified in [false, true] {
            if identified {
                model.player = crate::fixture().player;
            }
            for _ in 0..6 {
                let job = view.draw(ctx.frame(), &model, None, "", Some(Tab::Game), None);
                ctx.render();
                if let Some(job) = job {
                    assert!(matches!(job, Job::Builds(crate::builds::Action::Refresh)));
                    requests += 1;
                }
            }
            assert_eq!(requests, usize::from(identified));
        }
    });
}

#[test]
fn build_review_cancels_on_escape_rename_or_account_change_without_queueing() {
    for change in ["escape", "default", "rename", "account"] {
        with_context(|ctx| {
            let mut view = View::default();
            view.prepare_preview();
            view.prefs.builds_open = true;
            let mut model = crate::fixture();
            model.builds.account = 7;
            model.builds.runes = vec![
                (2, "F1t Rust Practice".into()),
                (3, "F1tExt Hidden".into()),
                (4, "Other".into()),
            ];
            let draw = |ctx: &mut Context, view: &mut View, model: &Model| {
                let job = view.draw(ctx.frame(), model, None, "", Some(Tab::Game), None);
                ctx.render();
                assert!(job.is_none());
            };
            if change == "default" {
                // ImGui starts with navigation highlighting disabled. Enter
                // keyboard navigation before opening the confirmation.
                for _ in 0..5 {
                    draw(ctx, &mut view, &model);
                }
                for down in [true, false, false, false] {
                    ctx.io_mut().add_key_event(Key::DownArrow, down);
                    draw(ctx, &mut view, &model);
                }
                assert!(ctx.io().nav_visible);
            }
            view.preview_build_review = true;
            for _ in 0..5 {
                draw(ctx, &mut view, &model);
            }
            let pending = view.delete_pending.as_ref().unwrap();
            if change == "default" {
                assert!(ctx.io().nav_visible, "navigation hidden on the modal");
            }
            assert_eq!(pending.action.deletion_counts(), (0, 2));
            assert_eq!(pending.review.as_ref().unwrap().hidden, 1);
            match change {
                "escape" => ctx.io_mut().add_key_event(Key::Escape, true),
                "default" => {
                    // ImGui uses Enter for input and Space for activation.
                    // Enter must never delete. The default button must cancel.
                    for down in [true, false] {
                        ctx.io_mut().add_key_event(Key::Enter, down);
                        draw(ctx, &mut view, &model);
                    }
                    assert!(view.delete_pending.is_some());
                    ctx.io_mut().add_key_event(Key::Space, true);
                }
                "rename" => model.builds.runes[1].1 = "F1tExt New".into(),
                _ => model.builds.account = 8,
            }
            for _ in 0..4 {
                draw(ctx, &mut view, &model);
            }
            assert!(view.delete_pending.is_none(), "{change}");
        });
    }
}

#[test]
fn pending_launch_and_unidentified_account_disable_confirmation_controls() {
    for launching in [true, false] {
        with_context(|ctx| {
            let mut view = View::default();
            view.prepare_preview();
            let mut model = Model {
                connected: !launching,
                ..Model::default()
            };
            let tab = if launching { Tab::Launch } else { Tab::Tools };
            let draw = |ctx: &mut Context, view: &mut View, model: &Model, busy: bool| {
                let job = view.draw(
                    ctx.frame(),
                    model,
                    busy.then_some("Waiting for client..."),
                    "",
                    Some(tab),
                    None,
                );
                ctx.render();
                assert!(job.is_none());
            };
            for _ in 0..5 {
                draw(ctx, &mut view, &model, launching);
            }
            // Target only confirmation buttons. Neither operation is dispatched.
            for allowed in [false, true] {
                if allowed && !launching {
                    model.player = crate::fixture().player;
                }
                let busy = launching && !allowed;
                let point = if launching {
                    // The embedded test font wraps the introductory sentence.
                    [45., if busy { 362. } else { 341. }]
                } else {
                    [40., 359.]
                };
                ctx.io_mut().add_mouse_pos_event(point);
                for down in [false, true, false, false] {
                    ctx.io_mut().add_mouse_button_event(MouseButton::Left, down);
                    draw(ctx, &mut view, &model, busy);
                }
                if launching {
                    // SAFETY: the private context is current, and AnyPopupId
                    // checks the popup stack without consulting a window ID.
                    let open = unsafe {
                        imgui::sys::igIsPopupOpen(
                            c"".as_ptr(),
                            imgui::sys::ImGuiPopupFlags_AnyPopupId as i32,
                        )
                    };
                    assert_eq!(open, allowed);
                } else {
                    assert_eq!(view.misc_pending.is_some(), allowed);
                }
            }
        });
    }
}

#[test]
fn folder_edits_survive_reconnection_and_close_commits_only_valid_input() {
    let root = crate::test_dir::TestDir::new();
    let file = root.join("LeagueClient.exe");
    std::fs::write(&file, b"synthetic, never executed").unwrap();
    let mut view = View::default();
    view.prepare_preview();
    view.install_edit = file.parent().unwrap().to_string_lossy().into();
    view.reset_session();
    view.apply_install_on_close();
    let valid = view.prefs.install.clone();
    assert!(!valid.is_empty());
    view.install_edit = "unfinished".into();
    view.apply_install_on_close();
    assert_eq!(view.prefs.install, valid);
    assert!(view.install_status.contains("not saved"));
}

#[test]
fn queued_import_reminder_survives_scroll_and_session_loss_until_dismissed() {
    use crate::stats::worker::Event;
    with_context(|ctx| {
        let model = crate::fixture();
        let (requests, _inbox) = crate::stats::worker::channel(Default::default());
        let mut view = View::default();
        view.prepare_preview();
        let mut loading = None;
        let job = Job::Control(super::Action::ImportSettings(
            model.generation,
            model.player.puuid.clone(),
        ));
        assert!(view.submit(&requests, &model, job, &mut loading, &mut String::new()));
        assert!(loading.is_some() && view.check_import);
        let result = Event::Completed(
            model.generation,
            model.clone(),
            "Input settings outcome unknown".into(),
        );
        assert!(result.project(&model, &mut view.history, &mut loading));
        assert!(loading.is_none());
        // Another job has already replaced the message when Settings redraws.
        let draw = |ctx: &mut Context, view: &mut View| {
            for _ in 0..6 {
                let job = view.draw(ctx.frame(), &model, None, "", Some(Tab::Settings), None);
                ctx.render();
                assert!(job.is_none());
            }
        };
        ctx.io_mut().add_mouse_pos_event([390., 310.]);
        draw(ctx, &mut view);
        ctx.io_mut().add_mouse_wheel_event([0., -8.]);
        draw(ctx, &mut view);
        assert!(view.page_scroll.0 > 0. && view.check_import);
        let offline = Event::Session(
            Model {
                generation: model.generation + 1,
                ..Default::default()
            },
            String::new(),
        );
        assert!(offline.project(&model, &mut view.history, &mut loading));
        view.reset_session();
        // A later reconnect also resets the view.
        view.reset_session();
        assert!(view.check_import && view.import_pending.is_none());
        // Target only the in-memory ImGui button in an isolated window.
        let reminder = |ctx: &mut Context, view: &mut View| {
            let ui = ctx.frame();
            let point = ui
                .window("Reminder")
                .position([0., 0.], imgui::Condition::Always)
                .size([765., 200.], imgui::Condition::Always)
                .build(|| {
                    view.import_reminder(ui);
                    let [x, y] = ui.item_rect_min();
                    [x + 4., y + 4.]
                })
                .unwrap();
            ctx.render();
            point
        };
        let point = reminder(ctx, &mut view);
        ctx.io_mut().add_mouse_pos_event(point);
        for down in [false, false, true, false] {
            ctx.io_mut().add_mouse_button_event(MouseButton::Left, down);
            reminder(ctx, &mut view);
        }
        view.reset_session();
        assert!(!view.check_import);
    });
}

#[test]
fn import_confirmation_expires_with_its_player_or_generation() {
    for change_player in [true, false] {
        with_context(|ctx| {
            let mut view = View::default();
            view.prepare_preview();
            let mut model = crate::fixture();
            let draw = |ctx: &mut Context, view: &mut View, m: &Model| {
                // Only the backup controls are present. No settings-file,
                // installation or maintenance control is reachable here.
                let ui = ctx.frame();
                let job = ui
                    .window("Backup")
                    .position([0., 0.], imgui::Condition::Always)
                    .size([765., 500.], imgui::Condition::Always)
                    .title_bar(false)
                    .build(|| view.backup(ui, m, None))
                    .flatten();
                ctx.render();
                assert!(job.is_none());
            };
            for _ in 0..5 {
                draw(ctx, &mut view, &model);
            }
            ctx.io_mut().add_mouse_pos_event([162., 39.]);
            for down in [false, true, false, false] {
                ctx.io_mut().add_mouse_button_event(MouseButton::Left, down);
                draw(ctx, &mut view, &model);
            }
            assert!(view.import_pending.is_some());
            if change_player {
                model.player.puuid = "other".into();
            } else {
                model.generation += 1;
            }
            draw(ctx, &mut view, &model);
            assert!(view.import_pending.is_none());
        });
    }
}

fn click(context: &mut Context, view: &mut View, model: &Model, at: [f32; 2]) -> Vec<Job> {
    context.io_mut().add_mouse_pos_event(at);
    let mut jobs = Vec::new();
    for pressed in [false, true, false, false] {
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, pressed);
        jobs.extend(frame(context, view, model));
    }
    jobs
}

#[test]
fn history_load_selection_and_retry_each_submit_once_and_never_on_redraw() {
    with_context(|ctx| {
        let mut view = View::default();
        let mut model = crate::fixture();
        view.prepare_preview();
        for _ in 0..5 {
            assert!(frame(ctx, &mut view, &model).is_none());
        }
        assert!(matches!(
            click(ctx, &mut view, &model, [40., 168.]).as_slice(),
            [Job::History]
        ));
        assert!(matches!(
            click(ctx, &mut view, &model, [45., 215.]).as_slice(),
            [Job::Detail(1)]
        ));
        seed_history(History::DetailFailed, &mut model, &mut view.history).unwrap();
        assert!(matches!(
            click(ctx, &mut view, &model, [45., 390.]).as_slice(),
            [Job::Detail(1)]
        ));
        model.player.puuid = "other".into();
        assert!(click(ctx, &mut view, &model, [40., 168.]).is_empty());
    });
}

// Keep scripts/lib/scenarios.ps1 aligned with the actual offline fixture layouts.
// Mouse events stay in memory. Even the bot submission uses the fixture's server.
fn desktop_context() -> Context {
    let mut ctx = Context::create();
    ctx.set_ini_filename(None);
    ctx.io_mut().display_size = [765., 560.];
    ctx.io_mut()
        .config_flags
        .insert(ConfigFlags::NAV_ENABLE_KEYBOARD);
    theme(ctx.style_mut());
    ctx.fonts()
        .flags
        .insert(imgui::FontAtlasFlags::NO_POWER_OF_TWO_HEIGHT);
    crate::font_cache::build(&mut ctx).unwrap();
    ctx.fonts().build_rgba32_texture();
    ctx
}

#[test]
fn native_stats_targets_request_only_the_expected_offline_read() {
    let _guard = crate::graphics::TEST_CONTEXT.lock().unwrap();
    let mut ctx = desktop_context();
    let mut model = crate::fixture();
    model.matches.truncate(2);
    model.ranks.clear();
    model.mastery.clear();
    model.restrictions.clear();
    let mut view = View::default();
    let mut click = |history, error, x, y, loading| {
        ctx.io_mut().display_size = if history { [1080., 650.] } else { [785., 522.] };
        ctx.io_mut().add_mouse_pos_event([x, y]);
        let mut jobs = Vec::new();
        for down in [false, false, false, true, false, false] {
            ctx.io_mut().add_mouse_button_event(MouseButton::Left, down);
            jobs.extend(view.offline_stats_page(ctx.frame(), &model, loading, error, history));
            ctx.render();
        }
        jobs
    };
    for (error, offset) in [("", 0.), ("Client request timed out", 19.)] {
        assert!(matches!(
            click(false, error, 42., 74. + offset, None).as_slice(),
            [Job::Rank]
        ));
        assert!(matches!(
            click(true, error, 46., 119. + offset, None).as_slice(),
            [Job::History]
        ));
        for (i, game) in model.matches.iter().enumerate() {
            let jobs = click(true, error, 17., 161. + 20. * i as f32 + offset, None);
            assert!(
                matches!(jobs.as_slice(), [Job::Detail(id)] if *id == game.id),
                "unexpected target for row {i}, offset {offset}"
            );
        }
    }
    assert!(click(true, "", 42., 74., None).is_empty());
    assert!(click(false, "", 46., 119., None).is_empty());
    assert!(click(true, "", 46., 138., Some("Loading")).is_empty());
}

#[test]
fn compact_desktop_targets_match_bot_capture_and_patch_controls() {
    let _guard = crate::graphics::TEST_CONTEXT.lock().unwrap();
    let mut ctx = desktop_context();

    fn interact(ctx: &mut Context, point: Option<[f32; 2]>, mut draw: impl FnMut(&imgui::Ui)) {
        if let Some(pos) = point {
            ctx.io_mut().add_mouse_pos_event(pos);
        }
        for down in [false, point.is_some(), false, false, false] {
            ctx.io_mut().add_mouse_button_event(MouseButton::Left, down);
            draw(ctx.frame());
            ctx.render();
        }
    }

    let mut fixture = crate::private_room::fixture::Fixture::default();
    let mut selection = super::BotSelection::default();
    let bot_click = |ctx: &mut Context,
                     s: &mut super::BotSelection,
                     f: &mut crate::private_room::fixture::Fixture,
                     at| {
        interact(ctx, at, |ui| f.draw(ui, s));
    };
    bot_click(&mut ctx, &mut selection, &mut fixture, None);
    bot_click(&mut ctx, &mut selection, &mut fixture, Some([710., 74.]));
    for (index, id) in [22, 122, 86, 99, 37, 22].into_iter().enumerate() {
        bot_click(&mut ctx, &mut selection, &mut fixture, Some([620., 74.]));
        bot_click(
            &mut ctx,
            &mut selection,
            &mut fixture,
            Some([630., 94. + 19. * (index % 5) as f32]),
        );
        assert_eq!(selection.id, id, "catalog row {index}");
    }
    bot_click(&mut ctx, &mut selection, &mut fixture, Some([620., 97.]));
    bot_click(&mut ctx, &mut selection, &mut fixture, Some([630., 136.]));
    assert_eq!(selection.level, Some("MEDIUM"));
    bot_click(&mut ctx, &mut selection, &mut fixture, Some([598., 120.]));
    assert_eq!(fixture.post_count(), 1);

    let mut view = View::default();
    view.prepare_preview();
    ctx.io_mut().display_size = [785., 522.];
    interact(&mut ctx, None, |ui| view.capture_fixture(ui));
    interact(&mut ctx, Some([12., 55.]), |ui| view.capture_fixture(ui));
    assert_eq!(view.capture.pending.take(), Some(true));
    let denied = crate::capture::Outcome::Windows {
        set: Err(5),
        read: Err(87),
    };
    assert!(
        !view
            .capture
            .change(&mut view.prefs.stream_proof, true, denied)
    );
    interact(&mut ctx, Some([12., 74.]), |ui| view.capture_fixture(ui));
    assert_eq!(view.capture.pending.take(), Some(true));
    interact(&mut ctx, Some([250., 74.]), |ui| view.capture_fixture(ui));
    assert_eq!(view.capture.pending.take(), Some(false));

    let mut model = crate::fixture();
    crate::preview::draft(&mut model, &mut view);
    view.select_counter(22, crate::counter::Role::Bottom);
    view.patch = crate::patch::State::Failed {
        error: "synthetic".into(),
        attempt: 0,
        retry_at: Some(std::time::Instant::now()),
    };
    for at in [None, Some([650., 57.])] {
        interact(&mut ctx, at, |ui| {
            assert!(
                view.draw(ui, &model, None, "", None, Some("Synthetic"))
                    .is_none()
            );
        });
    }
    assert!(matches!(view.patch, crate::patch::State::Waiting));
}

#[test]
fn scrolling_settings_at_minimum_size_keeps_navigation_and_tab_positions() {
    with_context(|ctx| {
        let mut view = View::default();
        let model = crate::fixture();
        view.prepare_preview();
        let draw = |ctx: &mut Context, view: &mut View| {
            for _ in 0..6 {
                assert!(frame(ctx, view, &model).is_none());
            }
        };
        let select = |ctx: &mut Context, view: &mut View, key: Key| {
            ctx.io_mut().add_key_event(Key::ModCtrl, true);
            ctx.io_mut().add_key_event(key, true);
            draw(ctx, view);
            ctx.io_mut().add_key_event(key, false);
            ctx.io_mut().add_key_event(Key::ModCtrl, false);
            draw(ctx, view);
        };
        draw(ctx, &mut view);
        select(ctx, &mut view, Key::Alpha6);
        ctx.io_mut().add_mouse_pos_event([390., 310.]);
        draw(ctx, &mut view);
        let (top, limit) = view.page_scroll;
        assert_eq!(top, 0.);
        assert!(limit > 0.);
        ctx.io_mut().add_mouse_wheel_event([0., -8.]);
        draw(ctx, &mut view);
        assert_eq!(view.page_scroll.0, limit);
        select(ctx, &mut view, Key::Alpha4);
        assert_eq!(view.page_scroll.0, 0.);
        select(ctx, &mut view, Key::Alpha6);
        assert_eq!(view.page_scroll.0, limit);
        ctx.io_mut().add_mouse_wheel_event([0., 8.]);
        draw(ctx, &mut view);
        assert_eq!(view.page_scroll.0, 0.);
    });
}

#[test]
fn ctrl_shortcuts_follow_the_visible_tabs_and_ignore_shift() {
    with_context(|ctx| {
        let mut view = View::default();
        let model = crate::fixture();
        view.prepare_preview();
        let draw = |ctx: &mut Context, view: &mut View| {
            for _ in 0..5 {
                assert!(frame(ctx, view, &model).is_none());
            }
        };
        draw(ctx, &mut view);
        assert!(!view.misc_visible && !view.game_visible);
        ctx.io_mut().add_key_event(Key::ModCtrl, true);
        ctx.io_mut().add_key_event(Key::Alpha5, true);
        draw(ctx, &mut view);
        assert!(view.misc_visible);
        ctx.io_mut().add_key_event(Key::Alpha5, false);
        ctx.io_mut().add_key_event(Key::ModShift, true);
        ctx.io_mut().add_key_event(Key::Alpha4, true);
        draw(ctx, &mut view);
        assert!(view.misc_visible);
        ctx.io_mut().add_key_event(Key::Alpha4, false);
        ctx.io_mut().add_key_event(Key::ModShift, false);
        draw(ctx, &mut view);
        ctx.io_mut().add_key_event(Key::Alpha4, true);
        draw(ctx, &mut view);
        assert!(!view.misc_visible);
    });
}

#[test]
fn leaving_a_draft_requires_confirmation_that_expires_on_escape_or_game_change() {
    with_context(|ctx| {
        let mut view = View::default();
        let mut model = crate::fixture();
        view.prepare_preview();
        crate::preview::draft(&mut model, &mut view);
        let draw = |ctx: &mut Context, view: &mut View, model: &Model| {
            let job = view.draw(ctx.frame(), model, None, "", Some(Tab::Game), None);
            ctx.render();
            assert!(
                job.is_none(),
                "opening or cancelling a dialog must not send any job"
            );
        };
        for _ in 0..5 {
            draw(ctx, &mut view, &model);
        }
        for escape in [true, false] {
            ctx.io_mut().add_mouse_pos_event([161., 85.]);
            for down in [false, true, false, false, false] {
                ctx.io_mut().add_mouse_button_event(MouseButton::Left, down);
                draw(ctx, &mut view, &model);
            }
            assert!(view.dodge_pending.is_some());
            if escape {
                ctx.io_mut().add_key_event(Key::Escape, true);
            } else {
                model.draft.game = Some(43);
            }
            draw(ctx, &mut view, &model);
            assert!(view.dodge_pending.is_none());
            ctx.io_mut().add_key_event(Key::Escape, false);
            draw(ctx, &mut view, &model);
        }
    });
}

#[test]
fn escape_cancels_failed_exit_without_retry_or_discard() {
    with_context(|ctx| {
        for i in 0..4 {
            assert!(save_failure(ctx.frame(), "synthetic failure", i == 0).is_none());
            ctx.render();
        }
        ctx.io_mut().add_key_event(Key::Escape, true);
        assert!(matches!(
            save_failure(ctx.frame(), "synthetic failure", false),
            Some(CloseAction::Cancel)
        ));
        ctx.render();
    });
}

#[test]
fn opening_detail_without_sort_and_cycling_the_header_preserves_unsorted_mode() {
    with_context(|ctx| {
        let mut view = View::default();
        let mut model = crate::fixture();
        view.prepare_preview();
        seed_history(History::Detail, &mut model, &mut view.history).unwrap();
        for _ in 0..5 {
            assert!(frame(ctx, &mut view, &model).is_none());
        }
        let draw = |ctx: &mut Context| {
            let ui = ctx.frame();
            let sort = ui
                .window("Sort test")
                .position([0., 0.], imgui::Condition::Always)
                .size([400., 200.], imgui::Condition::Always)
                .title_bar(false)
                .build(|| {
                    let flags = imgui::TableFlags::SORTABLE | imgui::TableFlags::SORT_TRISTATE;
                    let table = ui.begin_table_with_flags("##cycle", 1, flags).unwrap();
                    ui.table_setup_column("Name");
                    ui.table_headers_row();
                    super::statistics::detail_sort(&table)
                })
                .unwrap();
            ctx.render();
            sort
        };
        ctx.io_mut().add_mouse_pos_event([24., 10.]);
        for _ in 0..4 {
            assert_eq!(draw(ctx), None);
        }
        for expected in [Some((0, false)), Some((0, true)), None] {
            ctx.io_mut().add_mouse_button_event(MouseButton::Left, true);
            draw(ctx);
            ctx.io_mut()
                .add_mouse_button_event(MouseButton::Left, false);
            draw(ctx);
            assert_eq!(draw(ctx), expected);
        }
    });
}
