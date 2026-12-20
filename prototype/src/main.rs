#![windows_subsystem = "windows"]

mod adapter;
#[cfg(test)]
mod tests;

use adapter::{Read, SCRIPT, Stats};
use eframe::egui::{self, Button, Grid, Ui};
use f1t_core::stats::presentation::Status;
use std::{
    ffi::OsString,
    process::ExitCode,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Demo,
    Trace,
    Live,
}

fn mode(args: &[OsString]) -> Option<Mode> {
    match args {
        [] => Some(Mode::Demo),
        [arg] if arg == "--demo" => Some(Mode::Demo),
        [arg] if arg == "--demo-trace" => Some(Mode::Trace),
        [arg] if arg == "--live-read-only" => Some(Mode::Live),
        _ => None,
    }
}

fn main() -> ExitCode {
    let Some(mode) = mode(&std::env::args_os().skip(1).collect::<Vec<_>>()) else {
        eprintln!("Choose one of --demo, --demo-trace or --live-read-only");
        return ExitCode::from(2);
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760., 490.])
            .with_min_inner_size([440., 300.]),
        renderer: eframe::Renderer::Wgpu,
        persist_window: false,
        ..Default::default()
    };
    let mut worker = None;
    let result = eframe::run_native(
        "F1tExt Stats Prototype",
        options,
        Box::new(|cc| {
            let trace = mode == Mode::Trace;
            if trace && let Some(state) = &cc.wgpu_render_state {
                println!("Renderer wgpu {:?}", state.adapter.get_info().backend);
            }
            let ctx = cc.egui_ctx.clone();
            let (stats, handle) = Stats::start(mode == Mode::Live, move || ctx.request_repaint());
            worker = Some(handle);
            Ok(Box::new(App {
                stats,
                trace,
                release_at: None,
            }))
        }),
    );
    let joined = worker.is_some_and(|handle| handle.join().is_ok());
    if result.is_err() || !joined {
        eprintln!("Stats prototype could not start or stopped unexpectedly");
        return ExitCode::FAILURE;
    }
    if mode == Mode::Trace {
        println!("Worker joined");
    }
    ExitCode::SUCCESS
}

struct App {
    stats: Stats,
    trace: bool,
    release_at: Option<Instant>,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.stats.drain();
        if self.trace {
            println!("Logic");
        }
        // Keep the existing 30-second fixture watchdog as a last resort.
        // A user who leaves the guide open need not race that deadline.
        if self.stats.held()
            && let Some(at) = self.release_at
        {
            if Instant::now() >= at {
                self.stats.release();
            } else {
                ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.draw(ui));
        });
    }
}

impl App {
    fn clicked(&self, ui: &mut Ui, read: Read, button: Button<'_>) -> bool {
        let response = ui.add_enabled(self.stats.can_read(read), button);
        if self.trace && response.enabled() {
            target(&format!("{read:?}"), &response);
        }
        response.clicked()
    }

    fn draw(&mut self, ui: &mut Ui) {
        let stats = &self.stats;
        let view = stats.snapshot();
        let (name, generation) = stats.player();
        if self.trace {
            println!(
                "Frame session={generation} history={:?} rows={} detail={:?} selected={:?} shown={:?} stale={}",
                view.history,
                view.matches.len(),
                view.detail,
                view.selected,
                view.game.map(|(index, game, _)| (index, game.id)),
                stats.rejected
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("Match history");
            ui.separator();
            ui.strong(if name.is_empty() {
                "Waiting for player"
            } else {
                name
            });
            ui.weak(format!("Session {generation}"));
        });
        let mut deliver = false;
        if let Some(step) = stats.step() {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Offline demo");
                    if let Some(next) = SCRIPT.get(step) {
                        ui.label(format!("Step {} of {}", step + 1, SCRIPT.len()));
                        if stats.held() {
                            let response = ui.button("Show reply");
                            if self.trace {
                                target("Reply", &response);
                            }
                            deliver = response.clicked();
                            ui.weak("Automatic after 15 seconds");
                        } else if view.history == Status::Loading || view.detail == Status::Loading
                        {
                            ui.label("Receiving reply…");
                        } else if !stats.stopped {
                            match next {
                                Read::History => ui.label("Use the history button below."),
                                Read::Detail(id) => ui.label(format!("Select game {id} below.")),
                            };
                            if matches!(step, 0 | 2) {
                                ui.label("The next reply switches players.");
                            }
                        }
                    } else {
                        ui.label("Complete. Restart to replay.");
                    }
                });
                ui.weak(format!(
                    "Scripted replies only. Stale replies rejected: {}",
                    stats.rejected
                ));
            });
        } else {
            ui.label("Live client · Read-only Stats");
        }

        let mut action = None;
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            let label = match view.history {
                Status::Failed => "Retry history",
                Status::Ready | Status::Empty => "Refresh history",
                _ => "Load history",
            };
            if self.clicked(ui, Read::History, Button::new(label)) {
                action = Some(Read::History);
            }
            match view.history {
                Status::NoContext => ui.label("No active player session."),
                Status::Unrequested => ui.label("Up to 20 recent games"),
                Status::Loading => ui.label("Loading match history…"),
                Status::Empty => ui.label("No games found."),
                Status::Failed => ui.label("History unavailable."),
                Status::Ready => ui.label(format!("{} games", view.matches.len())),
            };
        });
        if !stats.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &stats.error);
        }
        if !view.matches.is_empty() {
            ui.add_space(4.);
            egui::ScrollArea::both()
                .id_salt("games")
                .max_height(180.)
                .show(ui, |ui| {
                    Grid::new("history").striped(true).show(ui, |ui| {
                        for col in [
                            "Game",
                            "Champion",
                            "Queue",
                            "Result",
                            "K / D / A",
                            "Time",
                            "Played",
                        ] {
                            ui.strong(col);
                        }
                        ui.end_row();
                        for game in view.matches {
                            ui.push_id(game.id, |ui| {
                                let button = Button::selectable(
                                    view.selected == Some(game.id),
                                    format!("Game {}", game.id),
                                );
                                if self.clicked(ui, Read::Detail(game.id), button) {
                                    action = Some(Read::Detail(game.id));
                                }
                            });
                            ui.label(&game.champion);
                            ui.label(&game.queue);
                            ui.label(if game.won { "Win" } else { "Loss" });
                            ui.label(format!(
                                "{} / {} / {}",
                                game.kills, game.deaths, game.assists
                            ));
                            ui.label(&game.time);
                            ui.label(&game.date);
                            ui.end_row();
                        }
                    });
                });
            ui.add_space(8.);
            ui.separator();
            if let Some((index, game, players)) = view.game {
                ui.heading(format!("Match {index} · Game {} · {}", game.id, game.queue));
                egui::ScrollArea::horizontal()
                    .id_salt("players")
                    .show(ui, |ui| {
                        Grid::new("detail").striped(true).show(ui, |ui| {
                            for col in [
                                "Team",
                                "Player",
                                "Champion",
                                "Rank",
                                "K / D / A",
                                "Gold",
                                "CS",
                                "Damage",
                            ] {
                                ui.strong(col);
                            }
                            ui.end_row();
                            for p in players {
                                ui.label(p.team.to_string());
                                ui.label(&p.person.name);
                                ui.label(&p.champion);
                                ui.label(p.match_rank(game));
                                ui.label(&p.kda);
                                ui.label(p.gold.to_string());
                                ui.label(p.cs.to_string());
                                ui.label(p.damage.to_string());
                                ui.end_row();
                            }
                        });
                    });
            }
            match view.detail {
                Status::Loading => {
                    ui.label("Loading match details…");
                }
                Status::Failed => {
                    ui.label("Details unavailable. Select the game again to retry.");
                }
                Status::Unrequested => {
                    ui.label("Select a game to see its participants.");
                }
                _ => {}
            }
        }
        if let Some(read) = action {
            self.stats.submit(read);
            if self.stats.held() {
                self.release_at = Some(Instant::now() + Duration::from_secs(15));
            }
            ui.ctx().request_repaint();
        }
        if deliver {
            self.stats.release();
        }
    }
}

// Only --demo-trace emits hit points, in the native client coordinate system.
fn target(name: &str, response: &egui::Response) {
    let pos = response.rect.center() * response.ctx.pixels_per_point();
    println!("Target {name} {:.0} {:.0}", pos.x, pos.y);
}
