//! Fixed synthetic inputs. Capture never enters the interactive event loop.
mod metrics;

use crate::stats::worker::fixture::{History, seed_history};
use crate::{
    automation, automation_fixture, champ_select, counter, counter_fixture, fixture, game,
    graphics, honor, patch, postgame, reports, stats::Model, ui,
};
use std::{error::Error, time::Instant};
use winit::dpi::PhysicalSize;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page<'a> {
    Stats,
    History(History),
    Privacy,
    SaveError,
    Launch,
    Settings,
    Tools,
    Profile,
    Players,
    PlayerResult,
    Builds,
    BuildReview,
    Game,
    Draft,
    Postgame,
    Report,
    Automation(&'a str),
}

#[derive(Debug)]
struct Capture<'a> {
    page: Page<'a>,
    path: &'a str,
    gl: bool,
    cache: bool,
    scale: f32,
    minimum: bool,
    measure: bool,
}

pub fn requested(args: &[String]) -> bool {
    args.iter().any(|arg| {
        let flag = arg.to_ascii_lowercase();
        (arg != "--capture-state-test" && flag.starts_with("--capture"))
            || flag.starts_with("--dpi")
            || flag.starts_with("--measure")
            || flag == "--minimum"
    })
}

fn parse(args: &[String]) -> Result<Capture<'_>, &'static str> {
    let mut gl = false;
    let mut cache = true;
    let mut minimum = false;
    let mut measure = false;
    let mut scale = None;
    let mut rest = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--opengl" if !gl => gl = true,
            "--no-font-cache" if cache => cache = false,
            "--minimum" if !minimum => minimum = true,
            "--measure" if !measure => measure = true,
            arg if arg.starts_with("--dpi=") && scale.is_none() => {
                scale = Some(match arg {
                    "--dpi=100" => 1.,
                    "--dpi=125" => 1.25,
                    "--dpi=150" => 1.5,
                    "--dpi=175" => 1.75,
                    "--dpi=200" => 2.,
                    _ => return Err("Expected --dpi=100|125|150|175|200"),
                });
            }
            other => rest.push(other),
        }
    }
    let (page, path) = match rest.as_slice() {
        ["--capture-layout", path] => (Page::Stats, *path),
        ["--capture-history", path] => (Page::History(History::Initial), *path),
        ["--capture-waiting", path] => (Page::History(History::Waiting), *path),
        ["--capture-loading", path] => (Page::History(History::Loading), *path),
        ["--capture-empty", path] => (Page::History(History::Empty), *path),
        ["--capture-failed", path] => (Page::History(History::Failed), *path),
        ["--capture-detail-failed", path] => (Page::History(History::DetailFailed), *path),
        ["--capture-detail", path] => (Page::History(History::Detail), *path),
        ["--capture-privacy", path] => (Page::Privacy, *path),
        ["--capture-save-error", path] => (Page::SaveError, *path),
        ["--capture-settings", path] => (Page::Settings, *path),
        ["--capture-launch", path] => (Page::Launch, *path),
        ["--capture-tools", path] => (Page::Tools, *path),
        ["--capture-profile", path] => (Page::Profile, *path),
        ["--capture-players", path] => (Page::Players, *path),
        ["--capture-player-result", path] => (Page::PlayerResult, *path),
        ["--capture-builds", path] => (Page::Builds, *path),
        ["--capture-build-review", path] => (Page::BuildReview, *path),
        ["--capture-game", path] => (Page::Game, *path),
        ["--capture-postgame", path] => (Page::Postgame, *path),
        ["--capture-draft", path] => (Page::Draft, *path),
        ["--capture-report", path] => (Page::Report, *path),
        ["--capture-automation", case, path] => (Page::Automation(case), *path),
        _ => return Err("Use one synthetic capture switch and an output.ppm file"),
    };
    if measure && page != Page::Stats {
        return Err("Measurement requires the fixed Stats layout");
    }
    if path.starts_with('-') || !path.ends_with(".ppm") {
        return Err("Expected a .ppm capture destination");
    }
    Ok(Capture {
        page,
        path,
        gl,
        cache: cache && !matches!(page, Page::Automation(_)),
        minimum,
        measure,
        scale: scale.unwrap_or(1.),
    })
}

fn lobby(model: &mut Model, view: &mut ui::View) {
    model.game.honor_targets = vec![
        ("premade-a".into(), "Premade One#TR1".into()),
        ("premade-b".into(), "Premade Two#TR1".into()),
    ];
    model.game.friends = vec![game::Friend {
        puuid: "premade-a".into(),
        id: 1,
        name: "Premade One#TR1".into(),
        presence: "In lobby".into(),
        note: String::new(),
        in_lobby: true,
    }];
    model.draft.phase = "Lobby".into();
    view.ready.honor = true;
    view.ready
        .preferred
        .push(("premade-b".into(), "Premade Two#TR1".into()));
}

pub fn draft(model: &mut Model, view: &mut ui::View) {
    model.draft.phase = "ChampSelect".into();
    model.draft.active = true;
    model.draft.game = Some(42);
    model.draft.roster = champ_select::Roster::from_session(&serde_json::json!({
        "gameId":42,
        "myTeam":(0..5).map(|cell| serde_json::json!({
            "cellId":cell, "gameName":format!("Teammate {}", cell + 1),
            "tagLine":"TEST", "nameVisibilityType":"VISIBLE"
        })).collect::<Vec<_>>()
    }));
    model.draft.own_position = "BOTTOM".into();
    model.draft.enemies = vec![(22, "Ashe".into())];
    model.draft.unavailable = vec![22];
    model.draft.champions = vec![
        (22, "Ashe".into()),
        (51, "Caitlyn".into()),
        (15, "Sivir".into()),
        (18, "Tristana".into()),
    ]
    .into();
    model.draft.owned = Some(model.draft.champions.clone());
    model.draft.pickable = Some(vec![51, 15, 18].into());
    model.draft.teammates = (0..5)
        .map(|cell| champ_select::Teammate {
            cell,
            name: format!("Teammate {}#TEST", cell + 1),
            champion: "Morgana".into(),
            position: "UTILITY".into(),
        })
        .collect();
    view.ready.auto_lobby = true;
    view.ready.report_review = true;
    model.reports = reports::Model {
        game_id: 41,
        candidates: vec![reports::Candidate {
            puuid: "fixture-only".into(),
            name: "Review fixture#TEST".into(),
            champion: "Annie".into(),
            lane: "mid".into(),
            kda: "0/12/1".into(),
            kda_ratio: 1. / 12.,
            observations: vec!["Synthetic layout preview".into()],
            ..Default::default()
        }],
        notice: String::new(),
    };
}

fn seed(page: Page<'_>) -> Result<(Model, ui::View), String> {
    let mut model = fixture();
    let mut view = ui::View::default();
    view.prepare_preview();
    if page == Page::Launch {
        model = Model::default();
    }
    if let Page::History(case) = page {
        seed_history(case, &mut model, &mut view.history)?;
    }
    if page == Page::PlayerResult {
        let mut result = model.people[1].clone();
        result.puuid = "00000000-0000-0000-0000-000000000001".into();
        model.inspected_id = 42;
        model.inspected_json = r#"{"fixture":true,"summonerId":42}"#.into();
        view.prefs.player_name.clone_from(&result.name);
        model.inspected = Some((
            result,
            vec![
                "Solo/Duo · Gold IV · 36 LP".into(),
                "Flex · Unranked".into(),
            ],
        ));
    }
    if matches!(page, Page::Builds | Page::BuildReview) {
        view.prefs.builds_open = true;
        model.builds.account = 1;
        model.builds.sets = vec![("F1tExt-demo".into(), "Practice".into())];
        model.builds.runes = vec![(1, "Fixture page".into())];
        model.builds.builtin_runes = vec!["Built-in preset".into()];
        if page == Page::BuildReview {
            view.preview_build_review = true;
            model.builds.runes.push((2, "F1t Rust Example".into()));
            model.builds.runes.push((3, "F1tExt Practice".into()));
        }
        model.draft.phase = "EndOfGame".into();
    }
    if page == Page::Privacy {
        view.prefs.stream_proof = true;
        view.saves.record(Ok(()));
        view.capture = crate::capture::State::startup(true, |_| crate::capture::Outcome::Windows {
            set: Ok(()),
            read: Err(87),
        });
    }
    if matches!(
        page,
        Page::Game | Page::Report | Page::Draft | Page::Postgame | Page::Automation(_)
    ) {
        lobby(&mut model, &mut view);
    }
    if matches!(page, Page::Draft | Page::Report | Page::Postgame) {
        draft(&mut model, &mut view);
        view.preview_report = page == Page::Report;
        let request = counter::Request::new(
            model.generation,
            Some(42),
            22,
            "Ashe",
            counter::Role::Bottom,
            "16.22",
        )?;
        let result = counter_fixture(&request);
        view.patch = patch::State::Ready(request.patch.clone());
        view.preview_counter(request, result);
        if matches!(page, Page::Postgame | Page::Report) {
            model.draft.phase = "EndOfGame".into();
            model.draft.active = false;
            view.honor_status =
                "Honor requests acknowledged: 1 of 1 · Support · Preview#TEST".into();
            view.postgame_status = "Auto lobby waiting for the client".into();
        }
    } else {
        view.display_patch = "Test data".into();
    }
    if let Page::Automation(case) = page {
        if matches!(case, "honor-lost" | "lobby-lost") {
            // Rendering only. Dispatch is exercised separately by the scripted worker tests.
            model.draft.phase = "EndOfGame".into();
            model.game.honor_targets.clear();
            view.ready.preferred.clear();
            view.ready.auto_lobby = true;
            view.ready.honor = case == "honor-lost";
            let lost = automation::Outcome::Unknown("timeout");
            if view.ready.honor {
                view.honor_status = honor::stopped(lost);
                view.postgame_status = "Auto lobby: waiting for honor".into();
            } else {
                view.honor_status.clear();
                view.postgame_status = postgame::stopped(true, lost);
            }
            println!("Offline {case} rendering only. No client or dispatch.");
        } else {
            automation_fixture::capture(case, &mut model, &mut view)?;
        }
        view.display_patch = "Offline fixture".into();
    }
    Ok((model, view))
}

pub fn render(args: &[String]) -> Result<(), Box<dyn Error>> {
    graphics::fixture_errors_to_stderr()?;
    let started = Instant::now();
    let capture = parse(args)?;
    let (model, mut view) = seed(capture.page)?;
    let tab = match capture.page {
        Page::Stats | Page::History(_) => ui::Tab::Stats,
        Page::Settings | Page::Privacy | Page::SaveError => ui::Tab::Settings,
        Page::Launch => ui::Tab::Launch,
        Page::Tools => ui::Tab::Tools,
        Page::Profile => ui::Tab::Profile,
        Page::Players | Page::PlayerResult => ui::Tab::Players,
        _ => ui::Tab::Game,
    };
    let logical = if capture.minimum {
        crate::preferences::MIN_WINDOW
    } else {
        [765, 560]
    };
    let size: PhysicalSize<u32> =
        winit::dpi::LogicalSize::<u32>::from(logical).to_physical(capture.scale.into());
    let mut graphics = graphics::Graphics::offscreen(size, capture.gl, capture.cache)?;
    let (renderer, imgui, window) = graphics.parts();
    println!("Renderer: {}", renderer.name());
    // No platform input, screen reads, live workers, job dispatch, presentation or ShowWindow.
    imgui.io_mut().display_size = crate::window_state::logical_size(size, capture.scale.into());
    imgui.io_mut().display_framebuffer_scale = [capture.scale; 2];
    let busy =
        (capture.page == Page::History(History::Loading)).then_some("Loading match history...");
    let mut draw = |first: bool| -> Result<(), String> {
        window.check(size)?;
        let ui = imgui.frame();
        if capture.page == Page::SaveError {
            ui::save_failure(
                ui,
                "The settings file is read-only. The original file is unchanged.",
                first,
            );
        } else {
            let _ = view.draw(ui, &model, busy, "", Some(tab), None);
        }
        renderer.draw(imgui.render())
    };
    for frame in 0..5 {
        draw(frame == 0)?;
    }
    if capture.measure {
        metrics::measure(started, || draw(false))?;
    }
    window.check(size)?;
    renderer.save_frame(size, capture.path)?;
    println!("Saved synthetic layout at {}x{}", size.width, size.height);
    println!(
        "OFFSCREEN/SYNTHETIC scale={} elapsed_ms={}",
        capture.scale,
        started.elapsed().as_millis()
    );
    Ok(())
}

#[test]
fn capture_options_cannot_mix_with_interactive_or_live_modes() {
    for command in [
        "--dpi=125",
        "--minimum",
        "--capture-layout",
        "--capture-layout --probe",
        "--smoke --capture-game frame.ppm",
        "--capture-automation ack frame.ppm --window-test idle",
        "--capture-draft frame.ppm --dpi=300",
        "--measure",
        "--measure --capture-draft frame.ppm",
        "--measure --measure --capture-layout frame.ppm",
        "--measure --smoke",
        "--capture-state-test off --capture-layout frame.ppm",
        "--CAPTURE-layout frame.ppm",
    ] {
        let args: Vec<String> = command.split_whitespace().map(String::from).collect();
        assert!(requested(&args));
        assert!(parse(&args).is_err(), "{command}");
    }
    let options = [
        "--opengl",
        "--capture-layout",
        "frame.ppm",
        "--no-font-cache",
        "--dpi=125",
    ]
    .map(String::from);
    let capture = parse(&options).unwrap();
    assert!(capture.gl && !capture.cache);
    assert_eq!(capture.scale, 1.25);
    let run = ["--measure", "--capture-layout", "frame.ppm"].map(String::from);
    assert!(parse(&run).unwrap().measure);
    assert_eq!(capture.page, Page::Stats);
    let automation = ["--capture-automation", "ack", "frame.ppm"].map(String::from);
    assert!(!parse(&automation).unwrap().cache);
    assert!(!requested(&["--capture-state-test".into(), "off".into()]));
}
