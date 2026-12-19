#![windows_subsystem = "windows"]

mod automation;
mod automation_fixture;
mod builds;
mod capture;
mod champ_select;
mod client_performance;
mod clipboard;
mod controls;
mod counter;
mod font_cache;
mod game;
mod graphics;
mod honor;
mod lcu;
mod misc;
mod palette;
mod patch;
mod postgame;
mod preferences;
mod private_room;
mod ready;
mod reports;
mod stats;
#[cfg(test)]
mod test_dir;
mod ui;
mod window_fixture;
mod window_state;
mod windows_ops;

use imgui_winit_support::WinitPlatform;
use preferences::CloseAction;
use stats::{Job, Model, Service};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use winit::{
    dpi::{LogicalSize, PhysicalSize, Size},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::Window,
};

const APP_NAME: &str = "F1tExt R";

enum Update {
    Session(Model, String),
    Completed(Model, String),
    Draft(u64, champ_select::Panel),
    Lobby(u64, game::Panel),
    Clients(lcu::Result<Vec<(u32, String)>>),
    MiscData {
        generation: u64,
        minimap: Option<f32>,
        champions: std::sync::Arc<[(u64, String)]>,
    },
    Honor(u64, String),
    Bench(champ_select::BenchChoice, String),
    Automation(Option<automation::Update>),
    Postgame(u64, u64, postgame::Update),
    ReportData {
        generation: u64,
        game_id: u64,
        review: reports::Model,
        error: String,
    },
    Counter(u64, counter::Request, Result<counter::Results, String>),
    CounterAvailability(u64, u64, u64, Option<std::sync::Arc<[u64]>>, String),
    LocalNotice(String),
    Patch {
        session: u64,
        prefix: String,
        version: String,
    },
}

struct PendingReportLoad {
    generation: u64,
    game_id: u64,
    attempts: u8,
    due: Instant,
    in_flight: bool,
}

fn lookup_patch(prefix: &str) -> Option<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let versions: Vec<String> = client
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    versions.into_iter().find(|version| {
        version
            .strip_prefix(prefix)
            .and_then(|suffix| suffix.strip_prefix('.'))
            .is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
    })
}

fn probe() -> lcu::Result<()> {
    let mut lcu = lcu::Lcu::new(lcu::lockfile());
    if !lcu.refresh()? {
        return Err("League lockfile not available".into());
    }
    let mut stats = Service::default();
    stats.reset(lcu.generation, true);
    stats.identify(&mut lcu)?;
    for job in [
        Job::Mastery,
        Job::History,
        Job::People,
        Job::Rank,
        Job::Restrictions,
    ] {
        let label = job.label();
        let start = Instant::now();
        stats.run(&mut lcu, job)?;
        println!("{label} {:.1} ms", start.elapsed().as_secs_f64() * 1000.);
    }
    if let Some(m) = stats.model.matches.first() {
        let game_id = m.id;
        stats.run(&mut lcu, Job::Detail(game_id))?;
        stats.run(&mut lcu, Job::Reports(reports::Action::Load(game_id)))?;
        println!(
            "Report review read verified: {} candidates",
            stats.model.reports.candidates.len()
        );
    }
    stats.run(&mut lcu, Job::Inspect(None))?;
    let summoner_id = stats.model.inspected_id;
    let expected = stats
        .model
        .inspected
        .as_ref()
        .ok_or("Missing self lookup")?
        .0
        .clone();
    stats.run(&mut lcu, Job::Inspect(Some(expected.name)))?;
    if !stats
        .model
        .inspected
        .as_ref()
        .is_some_and(|(player, _)| player.puuid == expected.puuid)
    {
        return Err("Riot ID lookup did not match the current player".into());
    }
    stats.run(&mut lcu, Job::InspectRank)?;
    stats.run(&mut lcu, Job::InspectById(true, expected.puuid.clone()))?;
    stats.run(&mut lcu, Job::InspectById(false, summoner_id.to_string()))?;
    if !stats
        .model
        .inspected
        .as_ref()
        .is_some_and(|(p, _)| p.puuid == expected.puuid)
    {
        return Err("Summoner ID lookup did not match the current player".into());
    }
    println!("Verified Info: self, Riot ID, PUUID, summoner ID, and rank");
    stats.run(&mut lcu, Job::Builds(builds::Action::Refresh))?;
    stats.run(&mut lcu, Job::Control(controls::Action::ReadMinimap))?;
    stats.run(&mut lcu, Job::Control(controls::Action::LoadSkins))?;
    stats.run(
        &mut lcu,
        Job::Control(controls::Action::Misc(misc::Action::LoadGroups)),
    )?;
    println!(
        "Verified {} profile skins",
        stats
            .model
            .controls
            .skins
            .iter()
            .map(|group| group.skins.len())
            .sum::<usize>()
    );
    stats.run(&mut lcu, Job::Game(game::Action::Queues))?;
    stats.run(&mut lcu, Job::Game(game::Action::RefreshInvites))?;
    let owned = champ_select::owned_champions(&mut lcu, stats.model.generation)?;
    if owned.is_empty() {
        return Err("No owned or free-rotation champions were returned".into());
    }
    println!("Verified {} owned or free-rotation champions", owned.len());
    println!(
        "Verified Game read paths ({} available modes, {} reachable friends, {} received invitations)",
        stats.model.game.queues.len(),
        stats.model.game.friends.len(),
        stats.model.game.received.len()
    );
    println!(
        "Verified build lists ({} sets, {} editable runes) and minimap read",
        stats.model.builds.sets.len(),
        stats.model.builds.runes.len()
    );
    if let Some(p) = stats.model.people.first().cloned() {
        for _ in 0..2 {
            let requests = lcu.requests;
            let start = Instant::now();
            stats.run(&mut lcu, Job::Shared(p.clone()))?;
            println!(
                "Shared matches: {:.1} ms, {} GETs, {} unavailable",
                start.elapsed().as_secs_f64() * 1000.,
                lcu.requests - requests,
                stats.model.shared.as_ref().map_or(0, |r| r.2)
            );
        }
    }
    if stats.model.mastery.is_empty()
        || stats.model.mastery.iter().any(|row| row.0.starts_with('#'))
    {
        return Err("Mastery champion names did not resolve".into());
    }
    println!(
        "{} matches, {} players, {} mastery rows; {} GETs total",
        stats.model.matches.len(),
        stats.model.people.len(),
        stats.model.mastery.len(),
        lcu.requests
    );
    Ok(())
}

fn add_fonts(context: &mut imgui::Context) {
    let directory = font_cache::font_directory();
    let atlas = context.fonts();
    atlas.add_font(&[imgui::FontSource::DefaultFontData {
        config: Some(imgui::FontConfig {
            oversample_h: 1,
            oversample_v: 1,
            ..Default::default()
        }),
    }]);
    use imgui::{internal::RawCast, sys};
    static RANGES: [u32; 3] = [1, 0x1ffff, 0];
    // The atlas owns the fallback font bytes. Load each file straight into it when possible.
    let config = unsafe {
        let raw = sys::ImFontConfig_ImFontConfig();
        let mut config = *raw;
        sys::ImFontConfig_destroy(raw);
        config.MergeMode = true;
        config.OversampleH = 1;
        config.OversampleV = 1;
        config.FontBuilderFlags = 1 << 8; // ImGuiFreeTypeBuilderFlags_LoadColor
        config
    };
    for name in font_cache::FALLBACK_FONTS {
        let path = directory.join(name);
        if !path.is_file() {
            continue;
        }
        if let Some(path) = path.to_str().filter(|path| path.is_ascii())
            && let Ok(path) = std::ffi::CString::new(path)
        {
            unsafe {
                sys::ImFontAtlas_AddFontFromFileTTF(
                    atlas.raw_mut(),
                    path.as_ptr(),
                    13.,
                    &config,
                    RANGES.as_ptr(),
                );
            }
        } else if let Ok(bytes) = std::fs::read(path)
            && let Ok(size) = i32::try_from(bytes.len())
            && size > 0
        {
            unsafe {
                let data = sys::igMemAlloc(bytes.len());
                if !data.is_null() {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast::<u8>(), bytes.len());
                    sys::ImFontAtlas_AddFontFromMemoryTTF(
                        atlas.raw_mut(),
                        data,
                        size,
                        13.,
                        &config,
                        RANGES.as_ptr(),
                    );
                }
            }
        }
    }
}

fn fixture() -> Model {
    let matches: Vec<_> = (0..20)
        .map(|i| stats::Match {
            id: i + 1,
            champion: ["Nunu & Willump", "Morgana", "Miss Fortune", "Ahri"][i as usize % 4].into(),
            queue: "Solo/Duo".into(),
            time: "28:24".into(),
            duration_seconds: 28 * 60 + 24,
            date: "04.11 20:30".into(),
            won: i % 2 == 0,
            kills: i % 8,
            deaths: 3,
            assists: 9,
        })
        .collect();
    let people = (0..167)
        .map(|i| stats::Person {
            name: format!("Player {i:03}#TEST"),
            puuid: i.to_string(),
            friend: i < 3,
        })
        .collect();
    let shared = matches
        .iter()
        .take(7)
        .enumerate()
        .map(|(i, m)| {
            let mut participant = stats::Participant::default();
            participant.champion = "Caitlyn".into();
            participant.won = i % 3 == 0;
            (i + 1, m.clone(), participant)
        })
        .collect();
    Model {
        connected: true,
        player: stats::Person {
            name: "Example#TEST".into(),
            ..Default::default()
        },
        matches,
        people,
        shared: Some(("Player 000#TEST".into(), shared, 0)),
        ..Default::default()
    }
}

fn counter_fixture(request: &counter::Request) -> counter::Results {
    counter::Results {
        request: request.clone(),
        source_url: request.source_url(),
        tier: "All ranks",
        rows: [51, 15, 18]
            .into_iter()
            .map(|champion| counter::Suggestion {
                champion,
                win_rate: 52.,
                advantage: 1.,
                games: 2000,
            })
            .collect(),
    }
}

fn counter_probe() -> lcu::Result<()> {
    let mut client = lcu::Lcu::new(lcu::lockfile());
    if !client.refresh()? {
        return Err("Open the League client first".into());
    }
    let version = client.get(client.generation, "/lol-patch/v1/game-version")?;
    let request = counter::Request::new(
        client.generation,
        None,
        22,
        "Ashe",
        counter::Role::Bottom,
        version.as_str().ok_or("Missing client patch")?,
    )?;
    let mut service = counter::Service::default();
    let start = Instant::now();
    let result = service.load(&request)?;
    println!(
        "Counter source verified for patch {}: {} qualified matchups in {:.1} ms",
        request.patch,
        result.rows.len(),
        start.elapsed().as_secs_f64() * 1000.
    );
    let start = Instant::now();
    service.load(&request)?;
    println!(
        "Cached lookup: {:.2} ms",
        start.elapsed().as_secs_f64() * 1000.
    );
    Ok(())
}

enum WindowMode {
    Normal,
    WindowTest { active: bool },
    Smoke,
    PreferencesTest,
    PatchTest,
    CounterTest,
    BotTest,
    CaptureTest(capture::Fixture),
    AutomationTest(String),
}

fn run_window(
    mode: WindowMode,
    continuous: bool,
    capture: Option<String>,
    capture_game: bool,
    capture_draft: bool,
    opengl: bool,
    font_cache: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let launched = Instant::now();
    let smoke = matches!(mode, WindowMode::Smoke);
    let offline = matches!(mode, WindowMode::PreferencesTest);
    let patch_test = matches!(mode, WindowMode::PatchTest);
    let mut counter_test =
        matches!(mode, WindowMode::CounterTest).then(counter::fixture::Fixture::default);
    let bot_test = matches!(mode, WindowMode::BotTest);
    let mut bot_fixture = bot_test.then(private_room::fixture::Fixture::default);
    let capture_fixture = match mode {
        WindowMode::CaptureTest(case) => Some(case),
        _ => None,
    };
    let remember_preferences =
        capture.is_none() && matches!(mode, WindowMode::Normal | WindowMode::PreferencesTest);
    let live = remember_preferences && !offline;
    let client_worker = live || (smoke && capture.is_none());
    let (prefs, preferences_error) = if remember_preferences {
        match preferences::Preferences::try_load() {
            Ok(prefs) => (prefs, String::new()),
            Err(error) => (preferences::Preferences::default(), error),
        }
    } else {
        (preferences::Preferences::default(), String::new())
    };
    let loop_ = EventLoop::<Update>::with_user_event().build()?;
    let proxy = loop_.create_proxy();
    let mut window_test =
        matches!(mode, WindowMode::WindowTest { .. }).then(window_fixture::Fixture::default);
    let trace_input = (offline || window_test.is_some())
        && std::env::var("F1T_FIXTURE_TRACE").as_deref() == Ok("1");
    let _offline_worker = matches!(mode, WindowMode::WindowTest { active: true })
        .then(|| window_fixture::Worker::start(proxy.clone()));
    // Earlier offline fixtures use fixed physical pixels for captures and clicks.
    let native_dpi = live || smoke || window_test.is_some();
    let initial = if capture.is_some() || bot_test || window_test.is_some() {
        [765, 560]
    } else {
        prefs.window_size
    };
    let attributes = Window::default_attributes()
        .with_title(APP_NAME)
        .with_inner_size(if native_dpi {
            Size::from(LogicalSize::<u32>::from(initial))
        } else {
            Size::from(PhysicalSize::<u32>::from(initial))
        })
        .with_min_inner_size(if live || smoke {
            Size::from(LogicalSize::<u32>::from(preferences::MIN_WINDOW))
        } else {
            Size::from(PhysicalSize::<u32>::from(preferences::MIN_WINDOW))
        })
        .with_theme(Some(winit::window::Theme::Light))
        .with_visible(false);
    let mut graphics = graphics::Graphics::new(&loop_, attributes, opengl, font_cache)?;
    let (renderer, imgui, window) = graphics.parts();
    if !live {
        println!("Renderer: {}", renderer.name());
    }
    let mut platform = WinitPlatform::new(imgui);
    let mut cursor = None;
    let mut surface = window.inner_size();
    window_state::attach(
        &mut platform,
        imgui.io_mut(),
        window,
        if native_dpi {
            window.scale_factor()
        } else {
            1.
        },
        cursor,
    );

    let (tx, rx) = mpsc::sync_channel::<(u64, Job)>(1);
    let (patch_tx, patch_rx) = mpsc::sync_channel::<patch::Query>(1);
    let mut patch_rx = Some(patch_rx);
    let patch_events = proxy.clone();
    let client_events = proxy.clone();
    let game_visible = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let poll_game = game_visible.clone();
    let misc_visible = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let poll_misc = misc_visible.clone();
    let closing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker_closing = closing.clone();
    let (ready_tx, ready_rx) = ready::channel(closing.clone());
    let honor_events = proxy.clone();
    let counter_events = proxy.clone();
    let (counter_tx, counter_rx) = mpsc::channel::<(u64, counter::Request)>();
    let counter_worker = live.then(|| {
        std::thread::spawn(move || {
            let mut service = counter::Service::default();
            while let Ok(mut work) = counter_rx.recv() {
                while let Ok(newer) = counter_rx.try_recv() {
                    work = newer;
                }
                let (session, request) = work;
                let result = service.load(&request);
                if counter_events
                    .send_event(Update::Counter(session, request, result))
                    .is_err()
                {
                    break;
                }
            }
        })
    });
    let ready_worker = live.then(|| {
        std::thread::spawn(move || {
            ready::run(
                ready_rx,
                |revision, status| {
                    let _ = honor_events.send_event(Update::Honor(revision, status));
                },
                |choice, status| {
                    let _ = honor_events.send_event(Update::Bench(choice, status));
                },
                |update| honor_events.send_event(Update::Automation(update)).is_ok(),
                |revision, session, update| {
                    let _ = honor_events.send_event(Update::Postgame(revision, session, update));
                },
            )
        })
    });
    let worker = client_worker.then(|| {
        let patch_rx = patch_rx.take().unwrap();
        std::thread::spawn(move || {
            let mut lcu = lcu::Lcu::new(lcu::lockfile());
            let mut stats = Service::with_close_flag(worker_closing.clone());
            let mut seen = None;
            let mut next_identity = Instant::now();
            let mut next_invites = Instant::now();
            let mut misc_prefetched = false;
            while !worker_closing.load(std::sync::atomic::Ordering::Relaxed) {
                let (connected, mut message) = match lcu.refresh() {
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
                    if !connected
                        && proxy
                            .send_event(Update::Session(stats.model.clone(), message.clone()))
                            .is_err()
                    {
                        break;
                    }
                }
                if connected
                    && Instant::now() >= next_identity
                    && stats.model.player.name.is_empty()
                {
                    message = stats.identify(&mut lcu).err().unwrap_or_default();
                    if lcu.refresh().ok() != Some(true) || lcu.generation != stats.model.generation
                    {
                        continue;
                    }
                    next_identity = Instant::now() + Duration::from_secs(3);
                    if proxy
                        .send_event(Update::Session(stats.model.clone(), message))
                        .is_err()
                    {
                        break;
                    }
                }
                if let Ok(query) = patch_rx.try_recv()
                    && query.current(&stats.model)
                    && !worker_closing.load(std::sync::atomic::Ordering::Relaxed)
                {
                    let result = query.read(&mut lcu);
                    if lcu.refresh().ok() != Some(true) || lcu.generation != query.generation {
                        continue;
                    }
                    query.respond(result);
                }
                match rx.recv_timeout(Duration::from_secs(1)) {
                    _ if worker_closing.load(std::sync::atomic::Ordering::Relaxed) => break,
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
                                if let Some(draft) = stats.refresh_draft(&mut lcu)
                                    && proxy.send_event(Update::Draft(generation, draft)).is_err()
                                {
                                    break;
                                }
                                Some((*session, *attempt))
                            }
                            _ => None,
                        };
                        let cleanup = matches!(
                            job,
                            Job::Control(
                                controls::Action::Cleanup(_) | controls::Action::LaunchLegacy
                            )
                        );
                        let error = stats.run(&mut lcu, job).err().unwrap_or_default();
                        let local_notice = cleanup.then(|| {
                            if error.is_empty() {
                                stats.model.controls.notice.clone()
                            } else {
                                error.clone()
                            }
                        });
                        if lcu.refresh().ok() != Some(true)
                            || lcu.generation != stats.model.generation
                        {
                            stats.reset(lcu.generation, false);
                            seen = None;
                        }
                        let completed = if let Some(game_id) = report_load {
                            Update::ReportData {
                                generation,
                                game_id,
                                review: stats.model.reports.clone(),
                                error,
                            }
                        } else if let Some((session, attempt)) = counter_session {
                            Update::CounterAvailability(
                                generation,
                                session,
                                attempt,
                                // Only the matching receipt can publish these IDs.
                                stats.model.draft.pickable.take(),
                                error,
                            )
                        } else {
                            Update::Completed(stats.model.clone(), error)
                        };
                        if proxy.send_event(completed).is_err() {
                            break;
                        }
                        if let Some(notice) = local_notice
                            && proxy.send_event(Update::LocalNotice(notice)).is_err()
                        {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if connected && poll_game.load(std::sync::atomic::Ordering::Relaxed) {
                            let generation = stats.model.generation;
                            if let Some(draft) = stats.refresh_draft(&mut lcu) {
                                if draft.phase != "Lobby" {
                                    stats.model.game.bots = Default::default();
                                }
                                if proxy.send_event(Update::Draft(generation, draft)).is_err() {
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
                                    panel.queues =
                                        game::queues(&mut lcu, generation).unwrap_or_default();
                                }
                                let _ = game::refresh_invites(&mut lcu, generation, &mut panel);
                                if panel != stats.model.game {
                                    stats.model.game = panel.clone();
                                    if proxy.send_event(Update::Lobby(generation, panel)).is_err() {
                                        break;
                                    }
                                }
                                next_invites = Instant::now() + Duration::from_secs(3);
                            }
                        }
                        if connected
                            && !misc_prefetched
                            && poll_misc.load(std::sync::atomic::Ordering::Relaxed)
                        {
                            misc_prefetched = true;
                            let generation = stats.model.generation;
                            if stats.model.controls.minimap.is_none() {
                                stats.model.controls.minimap =
                                    controls::read_minimap(&mut lcu, generation).ok();
                            }
                            stats.load_champion_catalog(&mut lcu);
                            if proxy
                                .send_event(Update::MiscData {
                                    generation,
                                    minimap: stats.model.controls.minimap,
                                    champions: stats.model.draft.champions.clone(),
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
    });

    let mut model = if capture.is_some() || patch_test || counter_test.is_some() {
        fixture()
    } else {
        Model::default()
    };
    let mut view = ui::View::default();
    view.prefs = prefs;
    view.ready = view.prefs.game.clone();
    view.saves.error = preferences_error;
    if capture.is_some() && !capture_draft {
        view.display_patch = "Test data".into();
    }
    if capture_game {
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
        view.honor_status = "Honored 1 of 1: SUPPORT - Nami - Preview#TEST [pick]".into();
        view.postgame_status = "Returned to lobby".into();
        view.ready
            .preferred
            .push(("premade-b".into(), "Premade Two#TR1".into()));
    }
    if capture_draft {
        view.preview_report = std::env::args().any(|arg| arg == "--capture-report");
        model.draft.phase = "ChampSelect".into();
        model.draft.active = true;
        model.draft.game = Some(42);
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
            notice: "Synthetic layout preview".into(),
        };
        if let Some(test) = &counter_test {
            test.select(&mut model, &mut view);
        } else if patch_test {
            view.select_counter(22, counter::Role::Bottom);
        } else {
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
        }
    }
    if let WindowMode::AutomationTest(case) = &mode {
        if matches!(case.as_str(), "honor-lost" | "lobby-lost") {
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
    let mut fixture_failed = false;
    let mut ready_settings = ready::Config::default();
    let mut automation_connected = false;
    let mut open_recovery = false;
    // Bind evidence only after graphics initialization has selected its final window.
    let apply_capture = move |window: &Window, enabled| match capture_fixture {
        Some(case) => case.apply(enabled),
        None => windows_ops::capture_exclusion(window, enabled),
    };
    if let Some(case) = capture_fixture {
        view.prefs.stream_proof = case.preference();
    }
    if live || capture_fixture.is_some() {
        view.capture = capture::State::startup(view.prefs.stream_proof, |enabled| {
            apply_capture(window, enabled)
        });
    }
    if live && view.prefs.auto_rename {
        view.local_status = windows_ops::rename_executable()
            .map(|path| format!("Executable renamed to {}", path.display()))
            .unwrap_or_else(|error| error);
    }
    let mut loading = None;
    let mut error = String::new();
    let mut frame_time = Instant::now();
    let mut frame_count = 0u64;
    let mut caret = false;
    let mut smoke_jobs = std::collections::VecDeque::from([Job::History, Job::People]);
    let mut smoke_idle_until = None;
    let mut smoke_frames = None;
    let success = std::rc::Rc::new(std::cell::Cell::new(remember_preferences));
    let passed = success.clone();
    let mut settle_frames = 1u8;
    let mut client_scan_running = false;
    let mut pending_report: Option<PendingReportLoad> = None;
    window.set_visible(true);
    window.request_redraw();

    #[allow(deprecated)]
    loop_.run(move |event, target| {
        if matches!(event, Event::LoopExiting) {
            closing.store(true, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        if target.exiting() || view.saves.exiting() {
            return;
        }
        let mut close_action = None;
        let (renderer, imgui, window) = graphics.parts();
        let mut new_scale = None;
        if let Event::WindowEvent { window_id, event } = &event {
            if *window_id != window.id() {
                return;
            }
            if trace_input {
                window_fixture::trace_event(event, launched);
            }
            match event {
                WindowEvent::Destroyed => {
                    view.capture.invalidate();
                    target.exit();
                    return;
                }
                // Retain the physical point across leave/focus changes. winit
                // suppresses a same-pixel move even on re-entry.
                WindowEvent::CursorMoved { position, .. } => cursor = Some(*position),
                WindowEvent::ScaleFactorChanged { scale_factor, .. } if native_dpi => {
                    new_scale = Some(*scale_factor);
                }
                _ => {}
            }
        }
        if let Some(test) = &mut window_test
            && test.event(&event, window, &mut model.draft.deadline)
        {
            view.game_visible = true;
            new_scale = test.scale.take();
            if new_scale.is_none() {
                return;
            }
        }
        if let Some(scale) = new_scale {
            window_state::attach(&mut platform, imgui.io_mut(), window, scale, cursor);
            settle_frames = 2;
            window.request_redraw();
            return;
        }
        let drawable = || {
            let size = if window_test.as_ref().is_some_and(|test| test.zero) {
                PhysicalSize::new(0, 0)
            } else {
                window.inner_size()
            };
            window_state::drawable(size, window.is_minimized(), window.is_visible())
        };
        platform.handle_event(imgui.io_mut(), window, &event);
        match event {
            Event::UserEvent(update) => {
                let (mut next, status) = match update {
                    Update::Session(ref next, _) | Update::Completed(ref next, _)
                        if next.generation < model.generation =>
                    {
                        return;
                    }
                    Update::Session(next, status) => {
                        if loading.is_none() {
                            view.bot_selection.foreground = false;
                        }
                        (next, status)
                    }
                    Update::Completed(next, status) => {
                        loading = None;
                        (next, status)
                    }
                    Update::Draft(generation, mut draft) => {
                        if model.generation == generation {
                            if draft.phase != "Lobby" {
                                model.game.bots = Default::default();
                            }
                            view.sync_draft(&model.draft, &draft);
                            if view.availability_ready(&model.draft) {
                                draft.pickable = model.draft.pickable.clone();
                            }
                            if draft.phase == "InProgress" {
                                view.honor_status.clear();
                                view.postgame_status.clear();
                            }
                            model.draft = draft;
                            settle_frames = 1;
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::Postgame(
                        _,
                        session,
                        postgame::Update::MatchEnded {
                            generation,
                            game_id,
                        },
                    ) => {
                        if model.generation == generation
                            && session == view.session
                            && automation_connected
                            && view.ready.report_review
                        {
                            pending_report = Some(PendingReportLoad {
                                generation,
                                game_id,
                                attempts: 0,
                                due: Instant::now(),
                                in_flight: false,
                            });
                        }
                        return;
                    }
                    Update::Postgame(
                        revision,
                        session,
                        postgame::Update::Notice {
                            generation,
                            message,
                        },
                    ) => {
                        if model.generation == generation
                            && session == view.session
                            && ready_tx.current(revision)
                            && !view.automation.stopped
                            && automation_connected
                            && view.ready.auto_lobby
                            && view.postgame_status != message
                        {
                            view.postgame_status = message;
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::ReportData {
                        generation,
                        game_id,
                        review,
                        error: report_error,
                    } => {
                        if model.generation == generation
                            && view.ready.report_review
                            && let Some(pending) = pending_report
                                .as_mut()
                                .filter(|pending| pending.game_id == game_id && pending.in_flight)
                        {
                            if report_error.is_empty() {
                                model.reports = review;
                                pending_report = None;
                            } else if pending.attempts < 6 {
                                pending.in_flight = false;
                                pending.due = Instant::now()
                                    + Duration::from_secs(1 << pending.attempts.min(5));
                            } else {
                                view.postgame_status =
                                    format!("Report review unavailable: {report_error}");
                                pending_report = None;
                            }
                            settle_frames = settle_frames.max(2);
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::Counter(session, request, result) => {
                        if view.finish_counter(&model, session, request, result) {
                            settle_frames = settle_frames.max(2);
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::CounterAvailability(generation, session, attempt, ids, message) => {
                        if model.generation == generation
                            && view.finish_availability(&model, session, attempt, message)
                        {
                            model.draft.pickable = ids;
                            settle_frames = settle_frames.max(2);
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::Lobby(generation, lobby) => {
                        if model.generation == generation {
                            model.game = lobby;
                            settle_frames = 1;
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::Clients(clients) => {
                        client_scan_running = false;
                        if let Ok(clients) = clients
                            && view.clients != clients
                        {
                            view.clients = clients;
                            if view.misc_visible {
                                window.request_redraw();
                            }
                        }
                        return;
                    }
                    Update::MiscData {
                        generation,
                        minimap,
                        champions,
                    } => {
                        if model.generation == generation {
                            model.controls.minimap = minimap;
                            model.draft.champions = champions;
                            view.minimap_requested = true;
                            if view.misc_visible || view.game_visible {
                                window.request_redraw();
                            }
                        }
                        return;
                    }
                    Update::Honor(revision, status) => {
                        if automation_connected
                            && view.ready.honor
                            && ready_tx.current(revision)
                            && !view.automation.stopped
                            && view.honor_status != status
                        {
                            view.honor_status = status;
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::Bench(choice, status) => {
                        if view.ready.draft.bench == Some(choice) {
                            view.ready.draft.bench = None;
                            if model.draft.phase == "ChampSelect" && model.draft.game == choice.game
                            {
                                view.bench_status = status;
                            }
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::Automation(update) => {
                        let changed = match update {
                            Some(update) => automation_connected && view.automation.receive(update),
                            None => {
                                view.automation.stopped = true;
                                view.honor_status.clear();
                                view.postgame_status.clear();
                                true
                            }
                        };
                        if changed && view.game_visible {
                            window.request_redraw();
                        }
                        return;
                    }
                    Update::LocalNotice(status) => {
                        view.local_status = status;
                        window.request_redraw();
                        return;
                    }
                    Update::Patch {
                        session,
                        prefix,
                        version,
                    } => {
                        view.apply_display_patch(session, &prefix, version);
                        window.request_redraw();
                        return;
                    }
                };
                let connection_changed = model.generation != next.generation
                    || model.connected != next.connected
                    || model.player.puuid != next.player.puuid;
                if model.generation != next.generation {
                    pending_report = None;
                    view.reset_session();
                    loading = None;
                }
                view.sync_patch(&model, &next);
                if view.availability_ready(&model.draft) {
                    next.draft.pickable = model.draft.pickable.clone();
                }
                if connection_changed {
                    pending_report = None;
                    view.honor_status.clear();
                    view.postgame_status.clear();
                    view.bench_status.clear();
                    view.ready.clear_session();
                    automation_connected = next.connected && !next.player.puuid.is_empty();
                    ready_settings = if automation_connected {
                        view.ready.clone()
                    } else {
                        ready::Config::default()
                    };
                    ready_settings.session_generation = next.generation;
                    if live {
                        ready_tx.configure(&ready_settings, &next, &mut view);
                    }
                }
                settle_frames = if model.connected != next.connected {
                    2
                } else {
                    1
                };
                model = next;
                error = status;
                if smoke && model.connected && error.is_empty() {
                    let job = smoke_jobs.pop_front().or_else(|| {
                        if model.shared.is_none() {
                            model.people.first().cloned().map(Job::Shared)
                        } else {
                            None
                        }
                    });
                    if let Some(job) = job {
                        loading = Some(job.label());
                        let _ = tx.try_send((model.generation, job));
                    } else if smoke_idle_until.is_none() && loading.is_none() {
                        println!(
                            "Window smoke: {} matches, {} players, shared search ready={}",
                            model.matches.len(),
                            model.people.len(),
                            model.shared.is_some()
                        );
                        smoke_idle_until = Some(Instant::now() + Duration::from_secs(3));
                    }
                }
                window.request_redraw();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                close_action = Some(CloseAction::Request);
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                settle_frames = settle_frames.max(2);
                if remember_preferences
                    && !window.is_maximized()
                    && drawable().is_some()
                    && size == window.inner_size()
                {
                    let next_size = window_state::saved_size(size, platform.hidpi_factor());
                    if view.prefs.window_size != next_size {
                        view.prefs.window_size = next_size;
                        view.saves.schedule(Instant::now());
                    }
                }
                window.request_redraw();
            }
            Event::WindowEvent {
                event: WindowEvent::RedrawRequested,
                ..
            } => {
                let Some((width, height)) = drawable() else {
                    return;
                };
                // Coalesce WM_SIZE notifications and resize only for the actual
                // drawable client area, including the first frame after restore.
                let size = PhysicalSize::new(width.get(), height.get());
                if surface != size {
                    if let Err(error) = renderer.resize(width, height) {
                        eprintln!("{error}");
                        passed.set(false);
                        target.exit();
                        return;
                    }
                    surface = size;
                }
                imgui.io_mut().display_size =
                    window_state::logical_size(size, platform.hidpi_factor());
                imgui
                    .io_mut()
                    .update_delta_time(frame_time.elapsed().min(Duration::from_millis(100)));
                frame_time = Instant::now();
                if platform.prepare_frame(imgui.io_mut(), window).is_err() {
                    return;
                }
                let ui = imgui.frame();
                if let Some(test) = &mut counter_test
                    && ui.is_key_pressed_no_repeat(imgui::Key::Enter)
                {
                    test.advance(&mut model, &mut view);
                    window.request_redraw();
                }
                let counter_status = counter_test.as_ref().map(|test| test.status(&view));
                let was_misc_visible = view.misc_visible;
                let was_process_menu_open = view.process_menu_open;
                if view.saves.pending() {
                    close_action =
                        ui::save_failure(ui, &view.saves.error, std::mem::take(&mut open_recovery));
                } else if let Some(test) = &mut window_test {
                    test.draw(ui, &view.local_status);
                    passed.set(true);
                } else if capture_fixture.is_some() {
                    view.capture_fixture(ui);
                    passed.set(true);
                } else if let Some(fixture) = &mut bot_fixture {
                    fixture.draw(ui, &mut view.bot_selection);
                    // The interactive harness separately verifies actions and POST counts.
                    passed.set(true);
                } else if offline {
                    // No client controls or jobs are reachable in the isolated fixture.
                    ui.window("Offline preferences test")
                        .size([650., 160.], imgui::Condition::Always)
                        .build(|| {
                            ui.checkbox("Launch client without admin", &mut view.prefs.no_admin);
                            ui.text_wrapped(&view.saves.error);
                        });
                } else if let Some(job) = view.draw(
                    ui,
                    &model,
                    loading,
                    &error,
                    (capture.is_some() && !capture_game) || smoke,
                    counter_status.as_deref().or(patch_test.then_some(
                        "The first patch request fails. Press Enter during the retry to deliver a fixture response."
                    )),
                ) {
                    let background = matches!(&job, Job::CounterPickable(..));
                    let bot_job =
                        matches!(&job, Job::AddBot(_) | Job::LoadBots | Job::CreateRoom(_));
                    let label = job.label();
                    if tx.try_send((model.generation, job)).is_ok() {
                        if !background {
                            view.bot_selection.foreground = bot_job;
                            loading = Some(label);
                        } else {
                            view.counter_pickable_needed = false;
                            view.counter_pickable_pending = true;
                        }
                        window.request_redraw();
                    } else if bot_job {
                        view.bot_selection.foreground = true;
                        error = "Bot request not queued. Check the connection and retry.".into();
                        window.request_redraw();
                    }
                }
                if patch_test
                    && fixture_failed
                    && ui.is_key_pressed_no_repeat(imgui::Key::Enter)
                    && let Some(rx) = &patch_rx
                    && let Ok(query) = rx.try_recv()
                {
                    query.respond(Ok(serde_json::json!("16.22.1")));
                    println!("Fixture delivered patch 16.22.1");
                }
                if let Some(request) = view.counter_request.take() {
                    if let Some(test) = &mut counter_test {
                        test.dispatch(&model, &mut view, request);
                        window.request_redraw();
                    } else if patch_test {
                        println!("Fixture Counter request for patch {}", request.patch);
                        let result = counter_fixture(&request);
                        if view.finish_counter(&model, view.session, request, Ok(result)) {
                            passed.set(fixture_failed);
                        }
                        window.request_redraw();
                    } else if counter_tx.send((view.session, request)).is_err() {
                        view.counter_pending = None;
                        view.counter_error = "Counter worker is unavailable".into();
                    }
                }
                if let Some(test) = &counter_test {
                    passed.set(test.complete(&view));
                }
                game_visible.store(
                    view.game_visible && !smoke,
                    std::sync::atomic::Ordering::Relaxed,
                );
                misc_visible.store(
                    view.misc_visible && !smoke,
                    std::sync::atomic::Ordering::Relaxed,
                );
                if live
                    && view.misc_visible
                    && (!was_misc_visible || (view.process_menu_open && !was_process_menu_open))
                    && !client_scan_running
                {
                    client_scan_running = true;
                    let events = client_events.clone();
                    std::thread::spawn(move || {
                        let _ = events.send_event(Update::Clients(controls::client_list()));
                    });
                }
                caret = ui.is_any_item_active();
                let mut runtime_settings = if automation_connected {
                    view.ready.clone()
                } else {
                    ready::Config::default()
                };
                runtime_settings.session_generation = model.generation;
                if runtime_settings != ready_settings {
                    if ready_settings.honor && !runtime_settings.honor {
                        view.honor_status.clear();
                    }
                    if ready_settings.auto_lobby && !runtime_settings.auto_lobby {
                        view.postgame_status.clear();
                    }
                    ready_settings = runtime_settings;
                    if live {
                        ready_tx.configure(&ready_settings, &model, &mut view);
                    }
                }
                if remember_preferences {
                    let settings = view.ready.saved();
                    if view.prefs.game != settings {
                        view.prefs.game = settings;
                        view.saves.schedule(Instant::now());
                    }
                }
                if (live || capture_fixture.is_some())
                    && !view.saves.pending()
                    && let Some(enabled) = view.capture.pending.take()
                {
                    let outcome = apply_capture(window, enabled);
                    if view
                        .capture
                        .change(&mut view.prefs.stream_proof, enabled, outcome)
                        && live
                    {
                        view.saves.error = view.prefs.save().err().unwrap_or_default();
                    }
                    window.request_redraw();
                }
                if let Some(pid) = view.client_request.take()
                    && pid != lcu::selected_process()
                {
                    view.local_status = match lcu::select_process(pid) {
                        Ok(()) => {
                            view.reset_patch();
                            view.bench_status.clear();
                            view.ready.clear_session();
                            automation_connected = false;
                            ready_settings = ready::Config::default();
                            ready_tx.configure(&ready_settings, &model, &mut view);
                            "Switching client...".into()
                        }
                        Err(error) => error,
                    };
                    window.request_redraw();
                }
                let input = trace_input.then(|| {
                    let (checked, modal) = window_test.as_ref().map_or_else(
                        || (view.prefs.no_admin, view.saves.pending()),
                        window_fixture::Fixture::state,
                    );
                    format!(
                        "size={width}x{height} scale={} focus={} x={:.0} y={:.0} down={} hover={} active={} escape={} checked={checked} modal={modal} due={} settle={settle_frames}",
                        platform.hidpi_factor(),
                        window.has_focus(),
                        ui.io().mouse_pos[0],
                        ui.io().mouse_pos[1],
                        ui.io().mouse_down[0],
                        ui.is_any_item_hovered(),
                        ui.is_any_item_active(),
                        ui.is_key_down(imgui::Key::Escape),
                        view.saves.deadline().is_some(),
                    )
                });
                platform.prepare_render(ui, window);
                if let Err(error) = renderer.draw(imgui.render()) {
                    eprintln!("{error}");
                    passed.set(false);
                    target.exit();
                    return;
                }
                if let Some(path) = &capture {
                    if frame_count >= 4 {
                        match renderer.save_frame(size, path) {
                            Ok(()) => {
                                passed.set(true);
                                println!(
                                    "Saved synthetic layout at {}x{}",
                                    size.width, size.height
                                );
                            }
                            Err(error) => eprintln!("Layout capture failed: {error}"),
                        }
                        target.exit();
                    } else {
                        window.request_redraw();
                    }
                }
                if let Err(error) = renderer.present() {
                    eprintln!("{error}");
                    passed.set(false);
                    target.exit();
                    return;
                }
                frame_count += 1;
                if let Some(input) = input {
                    println!("frame={frame_count} us={} {input}", launched.elapsed().as_micros());
                }
                if std::mem::take(&mut view.reset_window) {
                    let _ = window
                        .request_inner_size(LogicalSize::<u32>::from(preferences::DEFAULT_WINDOW));
                }
                if let Some(test) = &mut window_test {
                    test.presented(imgui.io());
                }
                let settling = settle_frames > 0;
                if settling {
                    settle_frames -= 1;
                    window.request_redraw();
                }
                if smoke && frame_count == 1 {
                    println!(
                        "First frame: {:.1} ms",
                        launched.elapsed().as_secs_f64() * 1000.
                    );
                }
                if smoke_idle_until.is_some() && smoke_frames.is_none() && !settling {
                    smoke_frames = Some(frame_count);
                }
            }
            Event::WindowEvent { event, .. } => {
                if matches!(
                    event,
                    WindowEvent::MouseInput { .. }
                        | WindowEvent::KeyboardInput { .. }
                        | WindowEvent::MouseWheel { .. }
                        | WindowEvent::CursorMoved { .. }
                ) {
                    // Newly visible tables and tooltips need another layout pass after input.
                    settle_frames = settle_frames.max(2);
                }
                window.request_redraw();
            }
            Event::AboutToWait => {
                if (client_worker || patch_test)
                    && view.patch.poll(Instant::now(), &model, &patch_tx)
                {
                    if patch_test
                        && !fixture_failed
                        && let Some(rx) = &patch_rx
                        && let Ok(query) = rx.try_recv()
                    {
                        query.respond(Err("Client request timed out".into()));
                        fixture_failed = true;
                        println!("Fixture rejected the first patch request");
                    }
                    if live && let Some(prefix) = view.patch.version() {
                        let prefix = prefix.to_owned();
                        let session = view.session;
                        let events = patch_events.clone();
                        std::thread::spawn(move || {
                            if let Some(version) = lookup_patch(&prefix) {
                                let _ = events.send_event(Update::Patch {
                                    session,
                                    prefix,
                                    version,
                                });
                            }
                        });
                    }
                    window.request_redraw();
                }
                if !view.ready.report_review {
                    pending_report = None;
                }
                if let Some(pending) = pending_report.as_mut()
                    && !pending.in_flight
                    && loading.is_none()
                    && Instant::now() >= pending.due
                {
                    if tx
                        .try_send((
                            pending.generation,
                            Job::Reports(reports::Action::Load(pending.game_id)),
                        ))
                        .is_ok()
                    {
                        pending.in_flight = true;
                        pending.attempts += 1;
                    } else {
                        pending.due = Instant::now() + Duration::from_millis(250);
                    }
                }
                if view.saves.autosave(Instant::now(), || view.prefs.save()) {
                    window.request_redraw();
                }
                if smoke
                    && (launched.elapsed() >= Duration::from_secs(25)
                        || smoke_idle_until.is_some_and(|t| Instant::now() >= t))
                {
                    println!(
                        "Idle sample rendered {} extra frames; total {frame_count}",
                        frame_count.saturating_sub(smoke_frames.unwrap_or(0))
                    );
                    passed.set(smoke_idle_until.is_some() && frame_count > 0);
                    target.exit();
                    // winit's Windows loop waits once after AboutToWait.
                    target.set_control_flow(ControlFlow::Poll);
                    return;
                }
                let report_due = pending_report
                    .as_ref()
                    .filter(|pending| !pending.in_flight && loading.is_none())
                    .map(|pending| pending.due);
                let render = window_state::render_deadline(
                    frame_time,
                    continuous,
                    caret,
                    model.draft.deadline.filter(|_| view.game_visible),
                );
                let smoke_due =
                    smoke.then(|| smoke_idle_until.unwrap_or(launched + Duration::from_secs(25)));
                let patch_due = view
                    .patch
                    .deadline()
                    .filter(|_| (client_worker || patch_test) && model.connected);
                let (redraw, flow) = window_state::schedule(
                    Instant::now(),
                    render,
                    || drawable().is_some(),
                    [view.saves.deadline(), patch_due, report_due, smoke_due],
                );
                if redraw {
                    window.request_redraw();
                }
                target.set_control_flow(flow);
                if let Some(test) = &mut window_test {
                    test.waiting(target.control_flow());
                }
            }
            _ => {}
        }
        if let Some(action) = close_action {
            let was_pending = view.saves.pending();
            view.saves.close(action, || {
                if !remember_preferences {
                    return Ok(());
                }
                view.prefs.game = view.ready.saved();
                view.prefs.save()
            });
            if trace_input {
                println!(
                    "close pending={} exiting={} due={} checked={}",
                    view.saves.pending(),
                    view.saves.exiting(),
                    view.saves.deadline().is_some(),
                    view.prefs.no_admin
                );
            }
            if view.saves.exiting() {
                closing.store(true, std::sync::atomic::Ordering::Relaxed);
                target.exit();
            } else {
                open_recovery |= !was_pending && view.saves.pending();
                settle_frames = 2;
                window.request_redraw();
            }
        }
    })?;
    if let Some(worker) = worker {
        let _ = worker.join();
    }
    if let Some(worker) = ready_worker {
        let _ = worker.join();
    }
    // Public statistics are read-only, so an outstanding HTTP timeout need not delay app exit.
    drop(counter_worker);
    if !success.get() {
        return Err("Window verification did not finish".into());
    }
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        };

        // Diagnostic commands can reuse the caller's console or inherited output streams.
        unsafe {
            if [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
                .into_iter()
                .any(|stream| {
                    let handle = GetStdHandle(stream);
                    handle.is_null() || handle == INVALID_HANDLE_VALUE
                })
            {
                AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }
    }
    let result = if args.iter().any(|arg| arg == "--counter-test") {
        if args.len() != 1 {
            Err("Run --counter-test alone".into())
        } else {
            run_window(
                WindowMode::CounterTest,
                false,
                None,
                false,
                true,
                false,
                false,
            )
        }
    } else if args.iter().any(|arg| arg == "--window-test") {
        if let [flag, case] = args.as_slice()
            && flag == "--window-test"
            && matches!(
                case.as_str(),
                "idle" | "active" | "continuous" | "opengl" | "opengl-active" | "opengl-continuous"
            )
        {
            run_window(
                WindowMode::WindowTest {
                    active: matches!(case.as_str(), "active" | "opengl-active"),
                },
                matches!(case.as_str(), "continuous" | "opengl-continuous"),
                None,
                false,
                false,
                case.starts_with("opengl"),
                false,
            )
        } else {
            Err(
                "Use --window-test idle|active|continuous|opengl|opengl-active|opengl-continuous"
                    .into(),
            )
        }
    } else if args.iter().any(|arg| arg == "--capture-state-test") {
        if let [flag, name] = args.as_slice()
            && flag == "--capture-state-test"
            && let Some(case) = capture::Fixture::parse(name)
        {
            run_window(
                WindowMode::CaptureTest(case),
                false,
                None,
                false,
                false,
                false,
                false,
            )
        } else {
            Err("Use --capture-state-test off|rejected|unavailable|removal|mismatch".into())
        }
    } else if args.iter().any(|arg| arg == "--bot-test") {
        if args.len() != 1 {
            Err("Run --bot-test alone".into())
        } else {
            run_window(WindowMode::BotTest, false, None, false, false, false, false)
        }
    } else if args.iter().any(|arg| arg == "--capture-automation") {
        if args.len() != 3 || args[0] != "--capture-automation" || !args[2].ends_with(".ppm") {
            Err("Use --capture-automation CASE output.ppm".into())
        } else {
            run_window(
                WindowMode::AutomationTest(args[1].clone()),
                false,
                Some(args[2].clone()),
                true,
                false,
                false,
                false,
            )
        }
    } else if args.iter().any(|arg| arg == "--patch-test") {
        if args.len() != 1 {
            Err("Run --patch-test alone".into())
        } else {
            run_window(
                WindowMode::PatchTest,
                false,
                None,
                false,
                true,
                false,
                false,
            )
        }
    } else if args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--preferences-test" | "--preferences-test-opengl"
        )
    }) {
        // Require an explicit child-process sandbox before resolving any preferences.
        let isolated = std::env::var_os("APPDATA")
            .map(std::path::PathBuf::from)
            .is_some_and(|path| {
                path.is_absolute()
                    && path.is_dir()
                    && path.ends_with("fixture-appdata")
                    && path.canonicalize().is_ok_and(|root| {
                        root.ends_with("fixture-appdata")
                            && std::fs::canonicalize("fixture-appdata").as_ref().ok() == Some(&root)
                    })
            });
        if args.len() != 1 || !isolated {
            Err(
                "Run the preferences fixture alone with APPDATA set to ./fixture-appdata (absolute)"
                    .into(),
            )
        } else {
            run_window(
                WindowMode::PreferencesTest,
                false,
                None,
                false,
                false,
                args[0] == "--preferences-test-opengl",
                false,
            )
        }
    } else if args.iter().any(|arg| arg == "--private-room-smoke") {
        private_room::smoke().map_err(Into::into)
    } else if args.iter().any(|arg| arg == "--counter-probe") {
        counter_probe().map_err(Into::into)
    } else if args.iter().any(|arg| arg == "--probe") {
        probe().map_err(Into::into)
    } else if args.iter().any(|arg| arg == "--process-probe") {
        (|| -> lcu::Result<()> {
            let pids = windows_ops::league_clients()?;
            let pid = *pids.first().ok_or("No League UX process found")?;
            lcu::select_process(pid)?;
            let mut client = lcu::Lcu::new(lcu::lockfile());
            if !client.refresh()? {
                return Err("Selected League UX did not expose a session".into());
            }
            client.get(client.generation, "/lol-summoner/v1/current-summoner")?;
            println!(
                "Verified League UX selection ({} candidate processes)",
                pids.len()
            );
            Ok(())
        })()
        .map_err(Into::into)
    } else {
        run_window(
            if args.iter().any(|arg| arg == "--smoke") {
                WindowMode::Smoke
            } else {
                WindowMode::Normal
            },
            args.iter().any(|arg| arg == "--continuous"),
            args.windows(2)
                .find(|pair| {
                    matches!(
                        pair[0].as_str(),
                        "--capture-layout"
                            | "--capture-game"
                            | "--capture-draft"
                            | "--capture-report"
                    )
                })
                .map(|pair| pair[1].clone()),
            args.windows(2).any(|pair| {
                matches!(
                    pair[0].as_str(),
                    "--capture-game" | "--capture-draft" | "--capture-report"
                )
            }),
            args.windows(2)
                .any(|pair| matches!(pair[0].as_str(), "--capture-draft" | "--capture-report")),
            args.iter().any(|arg| arg == "--opengl"),
            !args.iter().any(|arg| arg == "--no-font-cache"),
        )
    };
    if let Err(error) = result {
        if args.is_empty() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

            let message: Vec<u16> = error.to_string().encode_utf16().chain([0]).collect();
            let title: Vec<u16> = APP_NAME.encode_utf16().chain([0]).collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    title.as_ptr(),
                    MB_ICONERROR,
                );
            }
        } else {
            eprintln!("{APP_NAME}: {error}");
        }
        std::process::exit(1);
    }
}
