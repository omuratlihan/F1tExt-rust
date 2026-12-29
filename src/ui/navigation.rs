use super::{View, compact_label, counter_controls, palette, play::game, right_align, status};
use crate::{
    patch,
    stats::{Job, Model},
};
use imgui::{Key, StyleColor, StyleVar, TabItemFlags, Ui, WindowFlags};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Launch,
    Game,
    Profile,
    Players,
    Stats,
    Tools,
    Settings,
}

impl Tab {
    fn available(connected: bool) -> &'static [Self] {
        use Tab::*;
        if connected {
            &[Game, Profile, Players, Stats, Tools, Settings]
        } else {
            &[Launch, Settings]
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Launch => "Launch",
            Self::Game => "Game",
            Self::Profile => "Profile",
            Self::Players => "Player search",
            Self::Stats => "Stats",
            Self::Tools => "Tools",
            Self::Settings => "Settings",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::Launch => "Open League or set the launch language",
            Self::Game => "Lobby, champion select, builds and postgame",
            Self::Profile => "Status, ranked display, challenges and appearance",
            Self::Players => "Look up a player, check rank or view your own account",
            Self::Stats => "Ranked, mastery, match history and shared games",
            Self::Tools => "Client performance, social and account tools",
            Self::Settings => "Preferences, window capture, backups and maintenance",
        }
    }
}

fn shortcut(ui: &Ui, tabs: &[Tab]) -> Option<Tab> {
    let io = ui.io();
    if !io.key_ctrl
        || io.key_alt
        || io.key_shift
        || io.want_text_input
        || ui.is_any_item_active()
        || !ui.is_window_focused_with_flags(imgui::WindowFocusedFlags::CHILD_WINDOWS)
    {
        return None;
    }
    let keys = [
        Key::Alpha1,
        Key::Alpha2,
        Key::Alpha3,
        Key::Alpha4,
        Key::Alpha5,
        Key::Alpha6,
    ];
    keys.into_iter()
        .zip(tabs)
        .find_map(|(key, tab)| ui.is_key_pressed_no_repeat(key).then_some(*tab))
}

fn connection(m: &Model) -> (&'static str, palette::Color) {
    if !m.connected {
        ("Waiting for League", palette::MUTED)
    } else if !m.identified() {
        ("Connected · Waiting for player", palette::PENDING)
    } else {
        ("Connected", palette::ACCENT)
    }
}

impl View {
    fn header(&self, ui: &Ui, model: &Model) {
        let [x, y] = ui.cursor_screen_pos();
        let height = ui.text_line_height();
        {
            let draw = ui.get_window_draw_list();
            for (offset, length) in [(0., 17.), (5., 12.), (10., 7.)] {
                draw.add_line(
                    [x, y + offset + 2.],
                    [x + length, y + offset + 2.],
                    palette::ACCENT,
                )
                .thickness(3.)
                .build();
            }
        }
        ui.dummy([17., height]);
        ui.same_line();
        ui.text("F1tExt");
        let (state, color) = connection(model);
        ui.same_line_with_spacing(0., 18.);
        ui.text_colored(color, state);
        if model.connected && !model.player.name.is_empty() {
            ui.same_line();
            let name = &model.player.name;
            let short = compact_label(ui, name, (ui.content_region_avail()[0] - 270.).max(90.));
            ui.text(&short);
            if short != *name && ui.is_item_hovered() {
                ui.tooltip_text(name);
            }
        }
        let patch = if !model.connected {
            String::new()
        } else if self
            .display_patch
            .starts_with(|ch: char| ch.is_ascii_digit())
        {
            format!("Patch {}", self.display_patch)
        } else if !self.display_patch.is_empty() {
            self.display_patch.clone()
        } else {
            match &self.patch {
                patch::State::Waiting | patch::State::Loading { .. } => "Checking patch...".into(),
                patch::State::Ready(version) => format!("Patch {version}"),
                patch::State::Failed {
                    retry_at: Some(_), ..
                } => "Retrying patch...".into(),
                patch::State::Failed { .. } => "Patch unavailable".into(),
            }
        };
        let saved = if self.saves.error.is_empty()
            && self.install_initialized
            && self.install_edit != self.prefs.install
        {
            "Folder not saved"
        } else {
            self.saves.label().unwrap_or_default()
        };
        let width = ui.calc_text_size(saved)[0]
            + ui.calc_text_size(&patch)[0]
            + if !saved.is_empty() && !patch.is_empty() {
                16.
            } else {
                0.
            };
        if width > 0. {
            ui.same_line();
            right_align(ui, width);
            if !saved.is_empty() {
                ui.text_colored(
                    if self.saves.error.is_empty() {
                        palette::MUTED
                    } else {
                        palette::STATUS_ERROR
                    },
                    saved,
                );
                if !patch.is_empty() {
                    ui.same_line_with_spacing(0., 16.);
                }
            }
            if !patch.is_empty() {
                ui.text_disabled(patch);
            }
        }
        ui.spacing();
    }

    pub fn draw(
        &mut self,
        ui: &Ui,
        model: &Model,
        loading: Option<&str>,
        error: &str,
        initial: Option<Tab>,
        fixture_help: Option<&str>,
    ) -> Option<Job> {
        self.game_visible = false;
        self.misc_visible = false;
        self.process_menu_open = false;
        // The isolated Counter fixture has its own compact layout and input contract.
        let _padding = fixture_help
            .is_none()
            .then(|| ui.push_style_var(StyleVar::WindowPadding([14., 11.])));
        let _square = ui.push_style_var(StyleVar::WindowRounding(0.));
        ui.window("##F1t")
            .position([0., 0.], imgui::Condition::Always)
            .size(ui.io().display_size, imgui::Condition::Always)
            .flags(
                WindowFlags::NO_TITLE_BAR
                    | WindowFlags::NO_MOVE
                    | WindowFlags::NO_RESIZE
                    | WindowFlags::NO_SAVED_SETTINGS,
            )
            .build(|| {
                if let Some(help) = fixture_help {
                    ui.text("F1tExt · Offline fixture");
                    ui.separator();
                    ui.text("Offline fixture | Game | Champ select");
                    ui.separator();
                    ui.text("Bottom lane");
                    if let Some(Job::CounterPickable(_, session, attempt)) =
                        counter_controls(ui, model, self, true)
                    {
                        self.counter_pickable_needed = false;
                        self.counter_pickable_pending = true;
                        self.finish_availability(model, session, attempt, String::new());
                    }
                    ui.separator();
                    ui.text_disabled(help);
                    return None;
                }
                let _spacing = ui.push_style_var(StyleVar::ItemSpacing([7., 5.]));
                let _frames = ui.push_style_var(StyleVar::FramePadding([7., 4.]));
                self.header(ui, model);
                let tabs = Tab::available(model.connected);
                let requested = shortcut(ui, tabs).or_else(|| initial.filter(|_| !self.opened));
                let mut job = None;
                let _bar = {
                    let _pad = ui.push_style_var(StyleVar::FramePadding([16., 6.]));
                    ui.tab_bar("##tabs")?
                };
                for (i, tab) in tabs.iter().copied().enumerate() {
                    let flags = if requested == Some(tab) {
                        TabItemFlags::SET_SELECTED
                    } else {
                        TabItemFlags::empty()
                    };
                    let token = {
                        let _pad = ui.push_style_var(StyleVar::FramePadding([16., 6.]));
                        ui.tab_item_with_flags(tab.label(), None, flags)
                    };
                    if ui.is_item_hovered() {
                        ui.tooltip_text(format!("{}  (Ctrl+{})", tab.help(), i + 1));
                    }
                    if let Some(_tab) = token {
                        ui.spacing();
                        self.capture_warning(ui);
                        // Keep the title and tabs in reach even on a long page.
                        // The tab's own ID scopes its scroll offset and focused items.
                        job = ui
                            .child_window("##page")
                            .build(|| {
                                #[cfg(test)]
                                {
                                    self.page_scroll = (ui.scroll_y(), ui.scroll_max_y());
                                }
                                if !self.saves.error.is_empty() {
                                    let _color = ui
                                        .push_style_color(StyleColor::Text, palette::STATUS_ERROR);
                                    ui.text_wrapped(&self.saves.error);
                                }
                                self.page(ui, tab, model, loading, error)
                            })
                            .flatten();
                    }
                }
                self.opened |= model.connected;
                job
            })
            .flatten()
    }

    fn page(
        &mut self,
        ui: &Ui,
        tab: Tab,
        model: &Model,
        loading: Option<&str>,
        error: &str,
    ) -> Option<Job> {
        match tab {
            Tab::Launch => {
                if let Some(label) = loading {
                    ui.text_colored(palette::PENDING, label);
                }
                status(ui, error);
                status(ui, &self.local_status);
                if loading.is_none() {
                    self.import_reminder(ui);
                }
                let _busy = ui.begin_disabled(loading.is_some());
                self.launch(ui)
            }
            Tab::Game => {
                self.game_visible = true;
                let _identity = ui.begin_disabled(!model.identified());
                game(ui, model, self, loading, error)
            }
            Tab::Profile => {
                self.message(ui, model, loading, error);
                let _disabled = ui.begin_disabled(loading.is_some() || !model.identified());
                self.profile(ui, model, loading.is_some())
            }
            Tab::Players => {
                let _identity = ui.begin_disabled(!model.identified());
                self.players(ui, model, loading, error)
            }
            Tab::Stats => self.stats_page(ui, model, loading, error),
            Tab::Tools => {
                self.misc_visible = true;
                if let Some(label) = loading {
                    ui.text_colored(palette::PENDING, label);
                } else if !error.is_empty() {
                    status(ui, error);
                } else {
                    status(ui, &model.controls.misc_notice);
                }
                let _disabled = ui.begin_disabled(loading.is_some());
                self.misc(ui, model, loading.is_some())
            }
            Tab::Settings => {
                self.message(ui, model, loading, error);
                self.settings(ui, model, loading)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waiting_identity_has_its_own_status_and_settings_survives_disconnect() {
        let mut model = Model::default();
        assert_eq!(connection(&model).0, "Waiting for League");
        assert_eq!(Tab::available(false), [Tab::Launch, Tab::Settings]);
        model.connected = true;
        assert_eq!(connection(&model).0, "Connected · Waiting for player");
        model.player.puuid = "fixture".into();
        assert_eq!(connection(&model).0, "Connected");
        assert_eq!(Tab::available(true).len(), 6);
        assert_eq!(Tab::available(true).last(), Some(&Tab::Settings));
    }
}
