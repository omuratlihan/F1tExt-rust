#[cfg(test)]
mod interaction;
mod navigation;
mod settings;
mod statistics;
pub use navigation::Tab;

use crate::champ_select::{Action as Draft, Panel as DraftPanel};
use crate::controls::Action;
use crate::game::{Action as Lobby, POSITIONS};
use crate::palette;
use crate::preferences::{CloseAction, SaveState};
use crate::private_room::{Bot, Bots, RoomMode};
use crate::stats::{self, Job, Model};
use imgui::{StyleColor, TableFlags as T, Ui};

pub fn theme(s: &mut imgui::Style) {
    s.window_padding = [4., 3.];
    s.frame_padding = [4., 2.];
    s.item_spacing = [4., 3.];
    s.item_inner_spacing = [4., 3.];
    s.cell_padding = [4., 2.];
    s.scrollbar_size = 13.;
    s.grab_min_size = 14.;
    s.window_border_size = 1.;
    s.child_border_size = 1.;
    s.popup_border_size = 1.;
    s.frame_border_size = 1.;
    s.tab_border_size = 0.;
    s.window_rounding = 4.;
    s.child_rounding = 4.;
    s.popup_rounding = 5.;
    s.frame_rounding = 3.;
    s.scrollbar_rounding = 5.;
    s.grab_rounding = 3.;
    s.tab_rounding = 4.;
    s.button_text_align = [0.5, 0.5];
    s.selectable_text_align = [0.5, 0.5];
    s.anti_aliased_lines = true;
    s.anti_aliased_lines_use_tex = false;
    s.anti_aliased_fill = true;
    palette::apply(s);
}

const SCROLL_TABLE: T = T::BORDERS
    .union(T::ROW_BG)
    .union(T::SIZING_FIXED_FIT)
    .union(T::SCROLL_X)
    .union(T::SCROLL_Y)
    .union(T::NO_SAVED_SETTINGS);

fn table(ui: &Ui, id: &str, headers: &[&str], size: [f32; 2], draw: impl FnOnce()) {
    if let Some(_table) = ui.begin_table_with_sizing(id, headers.len(), SCROLL_TABLE, size, 0.) {
        for header in headers {
            ui.table_setup_column(header);
        }
        ui.table_setup_scroll_freeze(0, 1);
        ui.table_headers_row();
        draw();
    }
}
fn cells(ui: &Ui, values: &[String]) {
    for v in values {
        ui.table_next_column();
        ui.text(v);
    }
}
fn status_color(message: &str) -> palette::Color {
    let text = message.to_ascii_lowercase();
    let includes = |words: &[&str]| words.iter().any(|word| text.contains(word));
    if includes(&[
        "unknown",
        "unverified",
        "unconfirmed",
        "timeout",
        "may have",
        "waiting",
    ]) {
        palette::PENDING
    } else if includes(&[
        "fail",
        "could not",
        "error",
        "rejected",
        "not sent",
        "not queued",
        "not saved",
        "unavailable",
        "denied",
    ]) {
        palette::STATUS_ERROR
    } else {
        // Free-form notices cannot establish success. Confirmed operations have typed outcomes.
        palette::STATUS
    }
}

fn status(ui: &Ui, message: &str) {
    if !message.is_empty() {
        let _color = ui.push_style_color(StyleColor::Text, status_color(message));
        ui.text_wrapped(message);
    }
}

// Draw instead of the tabs so a previous popup, disabled group or input losing
// focus cannot intercept the decision or trigger another preference write.
pub fn save_failure(ui: &Ui, error: &str, open: bool) -> Option<CloseAction> {
    const TITLE: &str = "Settings could not be saved";
    if open {
        ui.open_popup(TITLE);
    }
    let _padding = ui.push_style_var(imgui::StyleVar::WindowPadding([16., 12.]));
    let _spacing = ui.push_style_var(imgui::StyleVar::ItemSpacing([10., 10.]));
    let _popup = ui
        .modal_popup_config(TITLE)
        .always_auto_resize(true)
        .resizable(false)
        .movable(false)
        .begin_popup()?;
    ui.child_window("##save_error").size([540., 84.]).build(|| {
        let _color = ui.push_style_color(StyleColor::Text, palette::STATUS_ERROR);
        ui.text_wrapped(error);
    });
    ui.text("Retry the save or cancel to return to the application.");
    ui.text("Exiting without saving will lose unsaved preference changes.");
    ui.separator();
    let retry = ui.button_with_size("Retry save", [120., 28.]);
    ui.same_line();
    let cancel = ui.button_with_size("Cancel", [120., 28.]);
    ui.set_item_default_focus();
    ui.same_line_with_pos(376.);
    let discard = ui.button_with_size("Exit without saving", [180., 28.]);
    if cancel || ui.is_key_pressed_no_repeat(imgui::Key::Escape) {
        ui.close_current_popup();
        Some(CloseAction::Cancel)
    } else if retry {
        Some(CloseAction::Retry)
    } else if discard {
        Some(CloseAction::Discard)
    } else {
        None
    }
}

fn section(ui: &Ui, label: &str) {
    ui.spacing();
    ui.text_colored(palette::ACCENT, label);
    ui.same_line_with_spacing(0., 10.);
    let [x, y] = ui.cursor_screen_pos();
    let width = ui.content_region_avail()[0].max(0.);
    let h = ui.text_line_height();
    let middle = y + (h * 0.5).floor();
    ui.get_window_draw_list()
        .add_line([x, middle], [x + width, middle], palette::RULE)
        .build();
    ui.dummy([width, h]);
}

fn help(ui: &Ui, description: &str) {
    ui.same_line();
    ui.text_disabled("(?)");
    if ui.is_item_hovered_with_flags(imgui::ItemHoveredFlags::ALLOW_WHEN_DISABLED) {
        ui.tooltip(|| {
            let _wrap = ui.push_text_wrap_pos_with_pos(360.);
            ui.text_wrapped(description);
        });
    }
}

fn cancel(ui: &Ui) -> bool {
    let clicked = ui.button("Cancel");
    ui.set_item_default_focus();
    clicked || ui.is_key_pressed_no_repeat(imgui::Key::Escape)
}

fn primary(ui: &Ui, label: &str) -> bool {
    let _base = ui.push_style_color(StyleColor::Button, [0.09, 0.34, 0.34, 1.]);
    let _hover = ui.push_style_color(StyleColor::ButtonHovered, [0.12, 0.43, 0.42, 1.]);
    let _border = ui.push_style_color(StyleColor::Border, [0.18, 0.54, 0.51, 1.]);
    ui.button(label)
}

fn inline_slider(
    ui: &Ui,
    label: &str,
    value: &mut i32,
    range: std::ops::RangeInclusive<i32>,
    width: f32,
    format: &str,
) {
    let _id = ui.push_id(label);
    ui.set_next_item_width((width - 46.).max(45.));
    ui.slider_config("##slider", *range.start(), *range.end())
        .display_format(format)
        .flags(imgui::SliderFlags::ALWAYS_CLAMP)
        .build(value);
    ui.same_line();
    ui.set_next_item_width(42.);
    ui.input_scalar(label, value).build();
    *value = (*value).clamp(*range.start(), *range.end());
}

fn right_align(ui: &Ui, width: f32) {
    let [x, y] = ui.cursor_pos();
    ui.set_cursor_pos([x + (ui.content_region_avail()[0] - width).max(0.), y]);
}

#[derive(Default)]
pub struct BotSelection {
    id: u64,
    level: Option<&'static str>,
    team: usize,
    pub foreground: bool,
}

impl BotSelection {
    // Never transfer a list index to another bot or a refreshed catalog.
    fn reconcile<'a>(&mut self, bots: &'a Bots) -> Option<&'a Bot> {
        let bot = bots.find(self.id);
        if bot.is_none() {
            self.id = 0;
        }
        self.level = self
            .level
            .filter(|level| bot.is_some_and(|b| b.supports(level)));
        bot
    }

    pub fn draw(&mut self, ui: &Ui, bots: &Bots, loading: Option<&str>) -> Option<Job> {
        let _scope = ui.push_id("private-room-bots");
        let loading_bots = self.foreground && loading.is_some();
        let selected = self.reconcile(bots);
        let mut job = None;
        let preview = if loading_bots {
            "Loading bots..."
        } else if !bots.loaded() {
            "Bot"
        } else if bots.entries().is_empty() {
            "No bots"
        } else {
            selected.map_or("Choose bot", |bot| &bot.name)
        };
        {
            let _disabled = ui.begin_disabled(bots.entries().is_empty());
            if let Some(_combo) = ui.begin_combo("##availableBots", preview) {
                for bot in bots.entries() {
                    let _id = ui.push_id_usize(bot.id as usize);
                    if ui
                        .selectable_config(&bot.name)
                        .selected(bot.id == self.id)
                        .build()
                    {
                        self.id = bot.id;
                    }
                }
            }
        }
        ui.same_line();
        if ui.button(if bots.loaded() { "Reload" } else { "Load" }) {
            job = Some(Job::LoadBots);
        }
        let selected = self.reconcile(bots);
        let choices = selected.map_or(&[][..], Bot::choices);
        {
            let _disabled = ui.begin_disabled(choices.is_empty());
            let prompt = selected.map_or("Difficulty", Bot::prompt);
            let preview = if loading_bots {
                "Checking levels..."
            } else {
                self.level.unwrap_or(prompt)
            };
            ui.set_next_item_width(-1.);
            if let Some(_combo) = ui.begin_combo("##botDifficulty", preview) {
                for &level in choices {
                    if ui
                        .selectable_config(level)
                        .selected(Some(level) == self.level)
                        .build()
                    {
                        self.level = Some(level);
                    }
                }
            }
        }
        let choice = self
            .level
            .and_then(|level| bots.choice(self.id, level, self.team == 1));
        {
            let _disabled = ui.begin_disabled(choice.is_none());
            if ui.button("Add bot")
                && let Some(choice) = choice
            {
                job = Some(Job::AddBot(choice));
            }
        }
        ui.same_line();
        ui.radio_button("Blue", &mut self.team, 0);
        ui.same_line();
        ui.radio_button("Red", &mut self.team, 1);
        job
    }
}

fn game(ui: &Ui, m: &Model, view: &mut View, loading: Option<&str>, error: &str) -> Option<Job> {
    let mut job = None;
    let width = ui.io().display_size[0] + 15.;
    ui.columns(4, "##modes", false);
    for (label, id) in [
        ("Quickplay", 490),
        ("Draft pick", 400),
        ("Solo/Duo", 420),
        ("Flex", 440),
    ] {
        if ui.button(label) {
            job = Some(Job::Game(Lobby::Create(id, view.prefs.roles)));
        }
    }
    ui.next_column();
    for (label, id) in [
        ("ARAM", 450),
        ("ARURF", 900),
        ("ARAM Mayhem", 0),
        ("Clash", 700),
    ] {
        if ui.button(label) {
            job = Some(Job::Game(Lobby::Create(id, view.prefs.roles)));
        }
    }
    ui.next_column();
    {
        for (label, mode) in [
            ("Practice Tool", RoomMode::Practice),
            ("Custom Blind", RoomMode::Blind),
            ("Custom ARAM", RoomMode::Aram),
        ] {
            if ui.button(label) {
                job = Some(Job::CreateRoom(mode));
            }
        }
    }
    ui.next_column();
    let selected_mode = m.game.queues.iter().find(|q| q.0 == view.queue);
    if let Some(_combo) = ui.begin_combo(
        "##modes",
        selected_mode.map_or_else(
            || "All Gamemodes".to_owned(),
            |(id, name)| format!("{name} {id}"),
        ),
    ) {
        if m.game.queues.is_empty() && !view.modes_requested {
            view.modes_requested = true;
            job = Some(Job::Game(Lobby::Queues));
        }
        for (id, name) in &m.game.queues {
            if ui
                .selectable_config(format!("{name} {id}"))
                .selected(*id == view.queue)
                .build()
            {
                view.queue = *id;
            }
        }
    }
    ui.same_line();
    {
        let _disabled = ui.begin_disabled(selected_mode.is_none());
        if ui.button("Create") {
            job = Some(Job::Game(Lobby::Create(view.queue, view.prefs.roles)));
        }
    }
    if let Some(bot_job) = view.bot_selection.draw(ui, &m.game.bots, loading) {
        job = Some(bot_job);
    }
    ui.columns(1, "##modes_end", false);
    let bot_error = view.bot_selection.foreground && !error.is_empty();
    if bot_error && loading.is_none() {
        let _color = ui.push_style_color(StyleColor::Text, palette::STATUS_ERROR);
        ui.text_wrapped(error);
    }
    ui.separator();
    ui.set_next_item_width((width / 7.).floor());
    let first = ui.combo_simple_string("##firstRole", &mut view.prefs.roles[0], &POSITIONS);
    ui.same_line();
    ui.set_next_item_width((width / 7.).floor());
    let second = ui.combo_simple_string("##secondRole", &mut view.prefs.roles[1], &POSITIONS);
    if first || second {
        view.saves.record(view.prefs.save());
    }
    ui.same_line();
    if ui.button("Pick roles") {
        job = Some(Job::Game(Lobby::Roles(view.prefs.roles)));
    }
    help(
        ui,
        "Apply these roles to the current lobby or pick a mode above.",
    );
    ui.same_line();
    right_align(ui, 210.);
    ui.checkbox("Report review", &mut view.ready.report_review);
    help(
        ui,
        "Find conservative review candidates after a match. Reports are sent only after you select players and press the report button.",
    );
    if !m.reports.candidates.is_empty() {
        ui.same_line();
        if ui.small_button(format!("Reports {}", m.reports.candidates.len())) {
            view.report_selection.clear();
            view.report_game = m.reports.game_id;
            ui.open_popup("Report review");
        }
    }
    if std::mem::take(&mut view.preview_report) {
        view.report_game = m.reports.game_id;
        ui.open_popup("Report review");
    }
    ui.separator();
    let phase = m.draft.phase.as_str();
    ui.columns(3, "##roomCommands", false);
    for (label, action, enabled) in [
        ("Start queue", Lobby::Search(true), phase == "Lobby"),
        ("Stop queue", Lobby::Search(false), phase == "Matchmaking"),
        (
            "Close room",
            Lobby::Close,
            matches!(phase, "Lobby" | "Matchmaking"),
        ),
    ] {
        let _disabled = ui.begin_disabled(!enabled);
        if ui.button(label) {
            job = Some(Job::Game(action));
        }
    }
    ui.next_column();
    {
        let _disabled = ui.begin_disabled(phase != "ChampSelect");
        if ui.button("Dodge") {
            job = Some(Job::Draft(Draft::Dodge(m.draft.game)));
        }
    }
    help(ui, "Leave champion select using the client's dodge action.");
    if loading == Some("Dodging...") {
        ui.same_line();
        ui.text_disabled("Dodging...");
    }
    {
        let _disabled = ui.begin_disabled(phase != "ReadyCheck");
        for (label, accept) in [("Accept match", true), ("Reject match", false)] {
            if ui.button(label) {
                job = Some(Job::Game(Lobby::Ready(accept)));
            }
        }
    }
    ui.next_column();
    {
        if ui.button("Multi-Search") {
            job = Some(Job::MultiSearch(view.prefs.multi_search));
        }
        ui.same_line();
        ui.set_next_item_width((width / 6.).floor());
        if ui.combo_simple_string(
            "##searchSite",
            &mut view.prefs.multi_search,
            &crate::champ_select::SEARCH_SITES,
        ) {
            view.saves.record(view.prefs.save());
        }
    }
    {
        if ui.button("Pass match end") {
            job = Some(Job::Game(Lobby::Dismiss));
        }
        ui.same_line();
        ui.checkbox("Auto lobby", &mut view.ready.auto_lobby);
        help(
            ui,
            "After honor is complete, return to the lobby automatically. When Auto honor is off, finish honor in the client first.",
        );
    }
    {
        if ui.button("Scout team") {
            job = Some(Job::Scout);
        }
    }
    help(
        ui,
        "Read the most played champions of teammates visible in champion select.",
    );
    ui.columns(1, "##roomCommandsEnd", false);
    ui.separator();
    ui.checkbox("Auto accept", &mut view.ready.enabled);
    ui.same_line();
    inline_slider(
        ui,
        "Delay##accept",
        &mut view.ready.delay_ms,
        0..=10000,
        155.,
        "%d ms",
    );
    help(ui, "Delay before accepting a ready check.");
    ui.same_line();
    right_align(
        ui,
        ui.calc_text_size("Blue/Red Side notification")[0]
            + ui.frame_height()
            + ui.clone_style().item_inner_spacing[0],
    );
    ui.checkbox(
        "Blue/Red Side notification",
        &mut view.ready.draft.side_notification,
    );
    automation_status(ui, &m.draft, &view.automation);
    ui.separator();
    if let Some(draft_job) = draft_controls(ui, &m.draft, view) {
        job = Some(draft_job);
    }
    if let Some(counter_job) = counter_controls(ui, m, view)
        && job.is_none()
    {
        job = Some(counter_job);
    }
    ui.separator();
    let social_width = ui.content_region_avail()[0];
    ui.columns(3, "socialColumns", false);
    ui.set_column_width(0, social_width * 0.40);
    ui.set_column_width(1, social_width * 0.24);
    if let Some(swap_job) =
        swap_controls(ui, &m.draft, &mut view.ready.draft, &mut view.bench_status)
    {
        job = Some(swap_job);
    }
    ui.next_column();
    honor_controls(ui, &m.game, view);
    ui.next_column();
    if let Some(lobby_job) = lobby_invites(ui, &m.game) {
        job = Some(lobby_job);
    }
    ui.columns(1, "##lobbyHonorEnd", false);
    ui.separator();
    let chat = &mut view.ready.draft;
    ui.text("Instant message:");
    ui.same_line();
    ui.set_next_item_width((width / 6.).floor());
    ui.input_text("##instantMessage", &mut chat.message).build();
    ui.same_line();
    inline_slider(
        ui,
        "Delay##message",
        &mut chat.message_delay,
        0..=10000,
        125.,
        "%d ms",
    );
    ui.same_line();
    ui.set_next_item_width(48.);
    ui.input_scalar("Repeats", &mut chat.message_count).build();
    chat.message_count = chat.message_count.clamp(1, 10);
    ui.same_line();
    {
        let _disabled = ui.begin_disabled(chat.message_count <= 1);
        inline_slider(
            ui,
            "Between##message",
            &mut chat.message_interval,
            0..=4000,
            125.,
            "%d ms",
        );
    }
    if let Some(build_job) = view.builds(ui, m) {
        job = Some(build_job);
    }
    if let Some(report_job) = report_review(ui, m, view, loading.is_some()) {
        job = Some(report_job);
    }
    if let Some(loading) = loading {
        ui.text_disabled(loading);
    }
    let mut output = [
        if bot_error { "" } else { error },
        if bot_error {
            ""
        } else {
            m.game.notice.as_str()
        },
        view.honor_status.as_str(),
        view.postgame_status.as_str(),
    ]
    .into_iter()
    .filter(|message| !message.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    if !output.is_empty() {
        ui.input_text_multiline("##gameResult", &mut output, [600., 300.])
            .read_only(true)
            .build();
    }
    job
}

fn automation_status(ui: &Ui, panel: &DraftPanel, monitor: &crate::automation::Monitor) {
    use crate::automation::Outcome;
    if monitor.stopped {
        ui.text_colored(
            palette::STATUS_ERROR,
            "Automation worker unavailable. Check pending actions in the client.",
        );
        return;
    }
    let feedback = &monitor.feedback;
    if !feedback.visible(panel) {
        return;
    }
    if let Some(problem) = feedback.problem {
        ui.text_colored(palette::STATUS_ERROR, problem);
    }
    for line in &feedback.lines {
        if let Some((index, id)) = line.action
            && panel.local_actions[index].is_some_and(|active| active != id)
        {
            continue;
        }
        let color = match line.outcome {
            Outcome::Confirmed => palette::STATUS_SUCCESS,
            Outcome::Waiting | Outcome::Acknowledged => palette::STATUS,
            Outcome::Rejected(_) | Outcome::NotSent(_) => palette::STATUS_ERROR,
            Outcome::Unknown(_) | Outcome::HttpUnknown(_) => palette::PENDING,
        };
        ui.text_colored(color, line.text(&panel.champions));
    }
}

fn draft_controls(ui: &Ui, panel: &DraftPanel, view: &mut View) -> Option<Job> {
    let config = &mut view.ready.draft;
    let mut action = None;
    let turn = if panel.turn.is_empty() {
        String::new()
    } else {
        format!(" | your turn to {}", panel.turn)
    };
    if let Some(deadline) = panel.deadline {
        let left = deadline
            .saturating_duration_since(std::time::Instant::now())
            .as_secs_f32();
        ui.text_disabled(format!("timer: {} {left:.1}s{turn}", panel.timer_phase));
    } else if panel.active {
        ui.text_disabled(format!(
            "timer: {} (no countdown from client){turn}",
            panel.timer_phase
        ));
    } else if panel.phase == "ChampSelect" {
        ui.text_disabled("timer: waiting for champ select details");
    } else {
        ui.text_disabled(format!(
            "timer: no champ select (client phase: {})",
            if panel.phase.is_empty() {
                "unknown"
            } else {
                &panel.phase
            }
        ));
    }
    let width = ui.io().display_size[0] + 15.;
    for (index, (kind, auto, button, late)) in [
        ("pick", "Instalock", "Lock now", "Lock late"),
        ("ban", "Auto ban", "Ban now", "Ban late"),
    ]
    .into_iter()
    .enumerate()
    {
        let _id = ui.push_id_usize(index);
        if ui.checkbox(auto, &mut config.immediate[index]) && config.immediate[index] {
            config.late[index] = false;
        }
        ui.same_line();
        ui.set_next_item_width((width / 6.).floor());
        let options = if index == 0 {
            panel.owned.as_deref().unwrap_or(&[])
        } else {
            panel.champions.as_ref()
        };
        if let Some(choice) = champion_combo(
            ui,
            options,
            index == 0,
            config.chosen[index],
            &mut view.champion_pick_ui[index],
        ) {
            config.chosen[index] = choice;
        }
        ui.same_line();
        {
            let _disabled = ui.begin_disabled(panel.turn != kind);
            if ui.button(button) {
                action = Some(Draft::Complete(index == 1, config.chosen[index]));
            }
        }
        help(
            ui,
            "Confirm the hovered champion, or use the champion selected in this row.",
        );
        ui.same_line();
        if ui.checkbox(late, &mut config.late[index]) && config.late[index] {
            config.immediate[index] = false;
        }
        if index == 0 {
            ui.same_line();
            inline_slider(
                ui,
                "s left##late",
                &mut config.late_seconds,
                1..=25,
                125.,
                "%d",
            );
            help(
                ui,
                "Seconds remaining before Lock late or Ban late confirms the current choice.",
            );
        }
    }
    action.map(Job::Draft)
}

#[derive(Default)]
struct ChampionPicker {
    search: String,
    pending: Option<u64>,
    committed: bool,
}

fn counter_label(id: u64, name: &str, names: &[(u64, String)]) -> String {
    if name.trim().is_empty() || name.contains("##") || name.chars().any(char::is_control) {
        format!("#{id}")
    } else if names
        .iter()
        .any(|(other, label)| *other != id && label == name)
    {
        format!("{name} (#{id})")
    } else {
        name.to_owned()
    }
}

fn counter_controls(ui: &Ui, model: &Model, view: &mut View) -> Option<Job> {
    use crate::counter::Role;
    use crate::patch::State;
    let panel = &model.draft;
    if panel.phase != "ChampSelect" {
        return None;
    }
    if view.counter_enemy != 0
        && !panel
            .enemies
            .iter()
            .any(|(id, _)| *id == view.counter_enemy)
    {
        view.clear_counter();
    }
    let role = view
        .counter_role
        .or_else(|| Role::from_position(&panel.own_position))
        .or_else(|| Role::from_position(POSITIONS[view.prefs.roles[0]]));
    let enemy = panel
        .enemies
        .iter()
        .find(|(id, _)| *id == view.counter_enemy);
    let name = enemy.map_or_else(
        || "Select opponent".to_owned(),
        |(id, name)| counter_label(*id, name, &panel.enemies),
    );
    ui.same_line();
    right_align(ui, 370.);
    let button = compact_label(ui, &format!("Counter {name}"), 112.);
    if ui.button(format!("{button}###counterOpen")) {
        ui.open_popup("Counter matchup");
    }
    if ui.is_item_hovered() {
        ui.tooltip_text(format!("Counter suggestions against {name}. Your role is {}. Select a visible locked enemy champion.", role.map_or("not selected", Role::label)));
    }
    if let Some(_popup) = ui.begin_popup("Counter matchup") {
        ui.text("Your role");
        for (index, option) in Role::ALL.into_iter().enumerate() {
            if index != 0 {
                ui.same_line();
            }
            if ui.radio_button_bool(option.label(), role == Some(option)) {
                view.counter_role = Some(option);
            }
        }
        ui.separator();
        ui.text_disabled("Choose the enemy you expect to face in lane");
        if panel.enemies.is_empty() {
            ui.text_disabled("Waiting for locked enemy picks");
        }
        for (id, name) in &panel.enemies {
            let label = counter_label(*id, name, &panel.enemies);
            if ui
                .selectable_config(format!("{label}###opponent{id}"))
                .selected(*id == view.counter_enemy)
                .build()
            {
                view.counter_enemy = *id;
                ui.close_current_popup();
            }
        }
        if matches!(view.patch, State::Failed { .. }) {
            ui.separator();
            if ui.small_button("Retry patch") {
                view.patch.retry();
                ui.close_current_popup();
            }
        } else if view.can_retry_counter() {
            ui.separator();
            if ui.small_button("Retry") {
                view.retry_counter();
                ui.close_current_popup();
            }
        }
    }
    if view.patch.version().is_none() {
        view.clear_matchup();
        ui.same_line();
        match &view.patch {
            State::Failed {
                error, retry_at, ..
            } => {
                ui.text_colored(
                    palette::STATUS_ERROR,
                    if retry_at.is_some() {
                        "Patch failed, retry due"
                    } else {
                        "Patch failed"
                    },
                );
                if ui.is_item_hovered() {
                    ui.tooltip_text(error);
                }
                ui.same_line();
                if ui.small_button("Retry patch") {
                    view.patch.retry();
                }
            }
            State::Loading { .. } => ui.text_disabled("Loading patch..."),
            _ => ui.text_disabled("Waiting for patch..."),
        }
        return None;
    }
    let role = view.counter_role.or(role);
    if let Some((enemy, name)) = panel
        .enemies
        .iter()
        .find(|(id, _)| *id == view.counter_enemy)
        && let Some(role) = role
    {
        view.request_counter(model, *enemy, name, role);
    } else {
        view.clear_matchup();
    }
    ui.same_line();
    if let Some(problem) = view.counter_identity_error {
        ui.text_colored(palette::STATUS_ERROR, problem);
    } else if !view.counter_error.is_empty() || !view.counter_availability_error.is_empty() {
        ui.text_disabled("Counter unavailable (?)");
        if ui.is_item_hovered() {
            ui.tooltip_text(format!(
                "{}\n{}",
                view.counter_error, view.counter_availability_error
            ));
        }
    } else if view.counter_pending.is_some() {
        ui.text_disabled("Loading counters...");
    } else if let Some(result) = &view.counter_result {
        if !view.availability_ready(panel) {
            ui.text_disabled("Checking available champions...");
        } else {
            let suggestions = result.recommendations(panel);
            if suggestions.is_empty() {
                ui.text_disabled("No reliable matchup data");
            }
            for (index, suggestion) in suggestions.into_iter().enumerate() {
                if index != 0 {
                    ui.same_line();
                    ui.text_disabled("|");
                    ui.same_line();
                }
                let name = panel
                    .champions
                    .iter()
                    .find(|(id, _)| *id == suggestion.champion)
                    .map_or("", |(_, name)| name.as_str());
                let champion = counter_label(suggestion.champion, name, &panel.champions);
                ui.text_colored(palette::WIN, compact_label(ui, &champion, 68.));
                if ui.is_item_hovered() {
                    ui.tooltip_text(format!("{champion}\n{:.1}% win rate, {:+.1} normalized matchup advantage\n{} games | {} | patch {} | {}\n{}", suggestion.win_rate, suggestion.advantage, suggestion.games, result.request.role.label(), result.request.patch, result.tier, result.source_url));
                }
            }
        }
    } else if panel.invalid_enemy {
        ui.text_disabled("Invalid opponent ID");
    } else if role.is_none() {
        ui.text_disabled("Choose your role");
    } else {
        ui.text_disabled("Pick an opponent");
    }
    view.counter_pickable_needed.then_some(Job::CounterPickable(
        panel.game,
        view.session,
        view.counter_attempt,
    ))
}

fn report_review(ui: &Ui, model: &Model, view: &mut View, loading: bool) -> Option<Job> {
    let mut action = None;
    let _background = ui.push_style_color(StyleColor::WindowBg, [0.035, 0.045, 0.055, 0.98]);
    ui.modal_popup_config("Report review")
        .always_auto_resize(true)
        .resizable(false)
        .build(|| {
            let review = &model.reports;
            if view.report_game != review.game_id {
                view.report_selection.clear();
                ui.close_current_popup();
                return;
            }
            ui.text(format!("Match {}", review.game_id));
            ui.text("Select only players whose intentional feeding you observed.");
            let rows_height = review
                .candidates
                .iter()
                .map(|candidate| {
                    ui.frame_height_with_spacing()
                        + (candidate.observations.len()
                            + usize::from(candidate.sent || candidate.unconfirmed))
                            as f32
                            * ui.text_line_height_with_spacing()
                        + 6.
                })
                .sum::<f32>()
                .clamp(60., 240.);
            ui.child_window("##reportCandidates")
                .size([640., rows_height])
                .build(|| {
                    for candidate in &review.candidates {
                        let _id = ui.push_id(&candidate.puuid);
                        let available = !candidate.sent && !candidate.unconfirmed && !loading;
                        if !available {
                            view.report_selection.remove(&candidate.puuid);
                        }
                        let mut selected = view.report_selection.contains(&candidate.puuid);
                        {
                            let _disabled = ui.begin_disabled(!available);
                            if ui.checkbox(
                                format!(
                                    "{} | {} | {} | {} ({:.2})",
                                    candidate.name,
                                    candidate.champion,
                                    candidate.lane,
                                    candidate.kda,
                                    candidate.kda_ratio
                                ),
                                &mut selected,
                            ) {
                                if selected {
                                    view.report_selection.insert(candidate.puuid.clone());
                                } else {
                                    view.report_selection.remove(&candidate.puuid);
                                }
                            }
                        }
                        if candidate.sent {
                            ui.text_colored(palette::WIN, "Report sent");
                        } else if candidate.unconfirmed {
                            ui.text_disabled(
                                "Send not confirmed. Check report status before continuing.",
                            );
                        }
                        for observation in &candidate.observations {
                            ui.text_disabled(observation);
                        }
                        ui.separator();
                    }
                });
            ui.text_wrapped(&review.notice);
            {
                let _disabled = ui.begin_disabled(loading || view.report_selection.is_empty());
                if ui.button("Report selected for intentional feeding") {
                    action = Some(Job::Reports(crate::reports::Action::Send {
                        game_id: review.game_id,
                        selected: view.report_selection.iter().cloned().collect(),
                    }));
                }
            }
            if review
                .candidates
                .iter()
                .any(|candidate| candidate.unconfirmed)
            {
                ui.same_line();
                let _disabled = ui.begin_disabled(loading);
                if ui.button("Check status") {
                    action = Some(Job::Reports(crate::reports::Action::RefreshReported(
                        review.game_id,
                    )));
                }
            }
            ui.same_line();
            if ui.button("Close") {
                ui.close_current_popup();
            }
        });
    action
}

fn champion_combo(
    ui: &Ui,
    options: &[(u64, String)],
    random: bool,
    chosen: u64,
    picker: &mut ChampionPicker,
) -> Option<u64> {
    use crate::champ_select::RANDOM_PICK;
    let choices = std::iter::once((0, "None"))
        .chain(random.then_some((RANDOM_PICK, "Random")))
        .chain(options.iter().map(|(id, name)| (*id, name.as_str())));
    let preview = if picker.committed {
        choices
            .clone()
            .find(|(id, _)| *id == chosen)
            .map_or("Select champion", |(_, label)| label)
    } else {
        "Select champion"
    };
    // The popup is wider than the row's combo so long champion names and the search fit.
    unsafe {
        imgui::sys::igSetNextWindowSizeConstraints(
            imgui::sys::ImVec2 { x: 260., y: 0. },
            imgui::sys::ImVec2 { x: 420., y: 320. },
            None,
            std::ptr::null_mut(),
        );
    }
    let _combo = ui.begin_combo("##champion", preview)?;
    if ui.is_window_appearing() {
        picker.search.clear();
        picker.pending = picker.committed.then_some(chosen);
        ui.set_keyboard_focus_here();
    }
    ui.set_next_item_width(-1.);
    let edited = ui
        .input_text("##search", &mut picker.search)
        .hint("Search champion...")
        .build();
    let filter = picker.search.to_lowercase();
    let mut matches = Vec::new();
    for (id, label) in choices {
        let lower = label.to_lowercase();
        if lower == filter {
            matches.insert(0, (id, label));
        } else if lower.contains(&filter) {
            matches.push((id, label));
        }
    }
    let current = matches
        .iter()
        .position(|(id, _)| Some(*id) == picker.pending);
    let up = ui.is_key_pressed(imgui::Key::UpArrow);
    let down = ui.is_key_pressed(imgui::Key::DownArrow);
    if let Some(last) = matches.len().checked_sub(1) {
        let mut position = if edited { 0 } else { current.unwrap_or(0) };
        if up {
            position = position.saturating_sub(1);
        }
        if down {
            position = (position + 1).min(last);
        }
        picker.pending = Some(matches[position].0);
    } else {
        picker.pending = None;
    }
    if ui.is_key_pressed(imgui::Key::Escape) {
        ui.close_current_popup();
        return None;
    }
    let enter = ui.is_key_pressed(imgui::Key::Enter);
    let _child = ui.child_window("results").size([0., 220.]).begin()?;
    if matches.is_empty() {
        ui.text_disabled("No matching champions.");
    }
    for (id, label) in matches {
        let selected = Some(id) == picker.pending;
        if ui.selectable_config(label).selected(selected).build() || (enter && selected) {
            picker.committed = true;
            ui.close_current_popup();
            return Some(id);
        }
        if selected && (edited || up || down) {
            ui.set_scroll_here_y();
        }
    }
    None
}

fn swap_controls(
    ui: &Ui,
    panel: &DraftPanel,
    config: &mut crate::champ_select::Config,
    bench_status: &mut String,
) -> Option<Job> {
    use crate::champ_select::Reply;
    let mut action = None;
    ui.text("Swap requests:");
    ui.same_line();
    ui.set_next_item_width(ui.calc_text_size("Auto decline")[0] + ui.frame_height() + 8.);
    ui.combo_simple_string(
        "##comboAutoSwap",
        &mut config.swap_mode,
        &["Ignore", "Auto decline", "Auto accept"],
    );
    if config.swap_mode != 0 {
        let right = ui.cursor_screen_pos()[0] + ui.content_region_avail()[0];
        if ui.item_rect_max()[0] + ui.clone_style().item_spacing[0] + 125. <= right {
            ui.same_line();
        }
        inline_slider(
            ui,
            "##swapDelay",
            &mut config.swap_delay,
            0..=5000,
            125.,
            "%d ms",
        );
    }
    help(
        ui,
        "Answer incoming pick-order and position swaps automatically or use the two buttons below. Champion swaps have their own buttons per teammate.",
    );
    for (i, (label, accept)) in [("Accept##swapNow", true), ("Reject##swapNow", false)]
        .into_iter()
        .enumerate()
    {
        if i != 0 {
            ui.same_line();
        }
        if ui.small_button(label) {
            action = Some(Draft::ReplyAll(accept));
        }
    }
    ui.spacing();
    if panel.teammates.is_empty() {
        ui.text_disabled("Teammates: not in champ select");
    } else {
        ui.text("Teammates:");
        help(
            ui,
            "Champ trades champions, Lane trades positions, and Order trades pick order.",
        );
        for teammate in &panel.teammates {
            let _member = ui.push_id_usize(teammate.cell as usize);
            let label = format!("{} - {}", teammate.name, teammate.champion);
            let swaps: Vec<_> = panel
                .swaps
                .iter()
                .filter(|swap| swap.cell == teammate.cell)
                .collect();
            let compact = swaps.iter().all(|swap| swap.state == "AVAILABLE");
            let available = ui.content_region_avail()[0]
                - if compact && !swaps.is_empty() {
                    132.
                } else {
                    0.
                };
            ui.text(compact_label(ui, &label, available.max(60.)));
            if ui.is_item_hovered() {
                ui.tooltip_text(if teammate.position.is_empty() {
                    label
                } else {
                    format!("{label} ({})", teammate.position)
                });
            }
            let mut same_line = compact;
            for swap in swaps {
                let kind = swap.kind.label();
                let _kind = ui.push_id(kind);
                if same_line {
                    ui.same_line();
                }
                if swap.state == "RECEIVED" {
                    use crate::champ_select::SwapKind;
                    let request = match swap.kind {
                        SwapKind::Champion => "wants your champion",
                        SwapKind::Position => "wants your lane",
                        SwapKind::Order => "wants your pick order",
                    };
                    ui.text_colored(palette::PENDING, request);
                } else if swap.state == "SENT" {
                    ui.text_disabled(format!("{kind} asked"));
                    ui.same_line();
                } else if swap.replies().is_empty() {
                    ui.text_disabled(format!("{kind} {}", swap.state.to_ascii_lowercase()));
                }
                for (index, reply) in swap.replies().iter().enumerate() {
                    if index > 0 {
                        ui.same_line();
                    }
                    let label = if matches!(reply, Reply::Request) {
                        kind
                    } else {
                        reply.label()
                    };
                    if ui.small_button(label) {
                        action = Some(Draft::Swap(panel.game, swap.kind, swap.id, *reply));
                    }
                }
                same_line = swap.state != "RECEIVED";
            }
        }
    }
    if !panel.bench_enabled {
        ui.text_disabled("ARAM bench: not available");
    } else {
        ui.text("ARAM bench:");
        help(ui, "Take an available champion from the ARAM bench.");
        if let Some(champion) = &panel.local_champion {
            ui.same_line();
            ui.text_disabled(format!("(you have {champion})"));
        }
        if panel.bench.is_empty() {
            ui.text_disabled("Bench is empty - it fills up as people reroll.");
        }
        let available = ui.content_region_avail()[0];
        let mut used = 0.;
        for (id, name) in &panel.bench {
            let _id = ui.push_id_usize(*id as usize);
            let label = format!("Take {name}");
            let width = ui.calc_text_size(&label)[0] + 12.;
            if used > 0. && used + width < available {
                ui.same_line();
            } else {
                used = 0.;
            }
            let pending = config.bench.is_some_and(|choice| choice.champion == *id);
            let _color =
                pending.then(|| ui.push_style_color(StyleColor::Button, [0.25, 0.45, 0.25, 1.]));
            if ui.button(label) {
                config.bench = Some(crate::champ_select::BenchChoice {
                    game: panel.game,
                    champion: *id,
                    started: std::time::Instant::now(),
                });
                bench_status.clear();
            }
            used += width;
        }
        if config.bench.is_some() {
            if used > 0. && used + 52. < available {
                ui.same_line();
            }
            if ui.small_button("Cancel##benchCancel") {
                config.bench = None;
                bench_status.clear();
            }
        }
        if !bench_status.is_empty() {
            ui.text_disabled(bench_status);
        }
    }
    action.map(Job::Draft)
}

fn compact_label(ui: &Ui, text: &str, width: f32) -> String {
    if ui.calc_text_size(text)[0] <= width {
        return text.to_owned();
    }
    let mut label = text.to_owned();
    while !label.is_empty() && ui.calc_text_size(format!("{label}..."))[0] > width {
        label.pop();
    }
    format!("{label}...")
}

fn honor_controls(ui: &Ui, panel: &crate::game::Panel, view: &mut View) {
    ui.checkbox("Auto honor", &mut view.ready.honor);
    help(
        ui,
        "Honors eligible teammates when the post-game ballot appears.",
    );
    ui.spacing();
    if !view.ready.honor || (panel.honor_targets.is_empty() && view.ready.preferred.is_empty()) {
        return;
    }
    if panel.honor_targets.is_empty() {
        let armed = view
            .ready
            .preferred
            .iter()
            .enumerate()
            .map(|(i, (_, name))| format!("{}. {name}", i + 1))
            .collect::<Vec<_>>()
            .join(", ");
        ui.text(compact_label(
            ui,
            &format!("Honor targets: {armed}"),
            (ui.content_region_avail()[0] - 42.).max(60.),
        ));
    } else {
        ui.text("Honor targets:");
        help(
            ui,
            "The numbers show the order in which your selections receive honor votes.",
        );
    }
    if !view.ready.preferred.is_empty() {
        ui.same_line();
        if ui.small_button("Clear##honorTargets") {
            view.ready.preferred.clear();
        }
    }
    ui.indent();
    for (id, name) in &panel.honor_targets {
        let order = view
            .ready
            .preferred
            .iter()
            .position(|(selected, _)| selected == id);
        let label = order.map_or_else(|| name.clone(), |i| format!("{}. {name}", i + 1));
        let label = compact_label(
            ui,
            &label,
            ui.content_region_avail()[0] - ui.frame_height() - 4.,
        );
        let mut selected = order.is_some();
        if ui.checkbox(format!("{label}###honor_{id}"), &mut selected) {
            if selected {
                view.ready.preferred.push((id.clone(), name.clone()));
            } else {
                view.ready.preferred.retain(|(selected, _)| selected != id);
            }
        }
        if ui.is_item_hovered() {
            ui.tooltip_text(name);
        }
    }
    ui.unindent();
}

fn lobby_invites(ui: &Ui, panel: &crate::game::Panel) -> Option<Job> {
    use imgui::{TableColumnFlags as Column, TableColumnSetup};
    let mut action = None;
    ui.spacing();
    ui.text("Lobby invites:");
    help(
        ui,
        "Invite all sends one request to online League friends outside the lobby. Away and busy friends can still join. Hover a row to see their activity and status message.",
    );
    if ui.small_button("Invite all") {
        action = Some(Lobby::Invite(
            panel
                .friends
                .iter()
                .filter(|friend| !friend.in_lobby)
                .map(|friend| friend.puuid.clone())
                .collect(),
        ));
    }
    ui.same_line();
    if ui.small_button("Refresh##lobbyInvite") {
        action = Some(Lobby::RefreshInvites);
    }
    if panel.friends.is_empty() {
        ui.text_disabled("No friends online.");
    } else {
        let height =
            ((panel.friends.len() + 1) as f32 * ui.text_line_height_with_spacing()).min(80.);
        let flags =
            T::BORDERS | T::ROW_BG | T::SIZING_STRETCH_PROP | T::SCROLL_Y | T::NO_SAVED_SETTINGS;
        if let Some(_table) =
            ui.begin_table_with_sizing("##lobbyInviteFriends", 3, flags, [0., height], 0.)
        {
            ui.table_setup_scroll_freeze(0, 1);
            ui.table_setup_column("Friend");
            for (name, width) in [("Status", 78.), ("", 52.)] {
                ui.table_setup_column_with(TableColumnSetup {
                    name,
                    flags: Column::WIDTH_FIXED,
                    init_width_or_weight: width,
                    ..TableColumnSetup::new(name)
                });
            }
            ui.table_headers_row();
            for friend in &panel.friends {
                let _id = ui.push_id(&friend.puuid);
                ui.table_next_row();
                ui.table_next_column();
                ui.text(compact_label(
                    ui,
                    &friend.name,
                    ui.content_region_avail()[0],
                ));
                if ui.is_item_hovered() {
                    friend_tooltip(ui, friend);
                }
                ui.table_next_column();
                let color = match friend.presence.as_str() {
                    "Available" => [0.40, 0.80, 0.40, 1.],
                    "Away" | "Busy" => palette::PENDING,
                    _ => [1., 0.55, 0.30, 1.],
                };
                ui.text_colored(color, &friend.presence);
                if ui.is_item_hovered() {
                    friend_tooltip(ui, friend);
                }
                ui.table_next_column();
                if friend.in_lobby {
                    ui.text_disabled("In lobby");
                } else if ui.small_button("Invite") {
                    action = Some(Lobby::Invite(vec![friend.puuid.clone()]));
                }
            }
        }
    }
    if !panel.sent.is_empty() {
        ui.spacing();
        ui.text_disabled("Sent:");
        for (name, status) in &panel.sent {
            let color = match status.as_str() {
                "Accepted" => [0.40, 0.80, 0.40, 1.],
                "Declined" | "Kicked" => [0.90, 0.40, 0.40, 1.],
                _ => palette::PENDING,
            };
            ui.text(name);
            ui.same_line();
            ui.text_colored(
                color,
                format!("- {}", if status.is_empty() { "Pending" } else { status }),
            );
        }
    }
    if panel.received.is_empty() {
        ui.spacing();
        ui.text_disabled("No pending invites.");
    }
    for invite in &panel.received {
        let _id = ui.push_id(&invite.id);
        ui.text_colored(palette::PENDING, format!("{} invited you", invite.name));
        if invite.queue > 0 && ui.is_item_hovered() {
            ui.tooltip_text(format!("Queue {}", invite.queue));
        }
        if ui.small_button("Accept##recvInvite") {
            action = Some(Lobby::Answer(invite.id.clone(), true));
        }
        ui.same_line();
        if ui.small_button("Decline##recvInvite") {
            action = Some(Lobby::Answer(invite.id.clone(), false));
        }
    }
    action.map(Job::Game)
}

fn friend_tooltip(ui: &Ui, friend: &crate::game::Friend) {
    ui.tooltip(|| {
        ui.text(&friend.name);
        ui.text(&friend.presence);
        if !friend.note.is_empty() {
            ui.text_wrapped(&friend.note);
        }
    });
}

fn champion_distance(left: &str, right: &str) -> usize {
    let left: Vec<_> = left.chars().take(50).collect();
    let right: Vec<_> = right.chars().take(50).collect();
    let mut rows = [[0usize; 51]; 3];
    for (i, cell) in rows[0][..=right.len()].iter_mut().enumerate() {
        *cell = i;
    }
    for i in 1..=left.len() {
        rows[i % 3][0] = i;
        for j in 1..=right.len() {
            let cost = usize::from(left[i - 1] != right[j - 1]);
            let mut distance = (rows[(i - 1) % 3][j] + 1)
                .min(rows[i % 3][j - 1] + 1)
                .min(rows[(i - 1) % 3][j - 1] + cost);
            if i > 1 && j > 1 && left[i - 1] == right[j - 2] && left[i - 2] == right[j - 1] {
                distance = distance.min(rows[(i - 2) % 3][j - 2] + 1);
            }
            rows[i % 3][j] = distance;
        }
    }
    rows[left.len() % 3][right.len()]
}

#[derive(Default)]
pub struct View {
    pub preview_report: bool,
    pub ready: crate::ready::Config,
    pub game_visible: bool,
    pub misc_visible: bool,
    pub process_menu_open: bool,
    pub clients: Vec<(u32, String)>,
    pub honor_status: String,
    pub postgame_status: String,
    pub session: u64,
    pub patch: crate::patch::State,
    pub history: stats::presentation::State,
    pub display_patch: String,
    pub counter_request: Option<crate::counter::Request>,
    pub counter_pending: Option<crate::counter::Request>,
    pub counter_result: Option<crate::counter::Results>,
    pub counter_error: String,
    pub counter_availability_error: String,
    pub counter_pickable_needed: bool,
    pub counter_pickable_pending: bool,
    pub counter_identity_error: Option<&'static str>,
    counter_attempt: u64,
    counter_enemy: u64,
    counter_role: Option<crate::counter::Role>,
    counter_attempted: Option<crate::counter::Request>,
    report_selection: std::collections::HashSet<String>,
    report_game: u64,
    pub bench_status: String,
    pub automation: crate::automation::Monitor,
    queue: u64,
    pub bot_selection: BotSelection,
    modes_requested: bool,
    champion_pick_ui: [ChampionPicker; 2],
    set_selection: std::collections::HashSet<String>,
    rune_selection: std::collections::HashSet<u64>,
    delete_pending: Option<crate::builds::Action>,
    build_filter: String,
    builds_requested: bool,
    pub prefs: crate::preferences::Preferences,
    pub reset_window: bool,
    pub capture: crate::capture::State,
    pub local_status: String,
    pub saves: SaveState,
    pub client_request: Option<u32>,
    cleanup_pending: Option<crate::windows_ops::Maintenance>,
    import_pending: Option<(u64, String)>,
    install_initialized: bool,
    install_edit: String,
    install_status: String,
    status: String,
    profile_status: String,
    display_rank: [usize; 3],
    skin_search: String,
    friend_group: Option<u64>,
    friend_folder_search: String,
    groups_requested: bool,
    pub minimap_requested: bool,
    loot_kind: usize,
    new_name: String,
    champion_id_search: String,
    new_tag: String,
    misc_pending: Option<(crate::misc::Action, String)>,
    availability: usize,
    icon: i32,
    mastery_score: i32,
    challenge_points: String,
    skins_requested: Option<u64>,
    minimap_edit: f32,
    minimap_read: Option<f32>,
    pub filter: String,
    pub cleared: bool,
    lookup_type: usize,
    opened: bool,
    detail_scrollbar: bool,
}
impl View {
    // A full worker queue is an immediate refusal, not a request in flight.
    // Background Counter polling retains its existing scheduling policy.
    pub fn submit(
        &mut self,
        requests: &stats::worker::Requests,
        model: &Model,
        job: Job,
        loading: &mut Option<&'static str>,
        error: &mut String,
    ) -> bool {
        let background = matches!(&job, Job::CounterPickable(..));
        let bot_job = matches!(&job, Job::AddBot(_) | Job::LoadBots | Job::CreateRoom(_));
        let label = job.label();
        match requests.submit(model, &mut self.history, job) {
            Err(_) if background => return false,
            Err(message) => {
                self.bot_selection.foreground = bot_job;
                *error = if bot_job {
                    "Bot request not queued. Check the connection and retry.".into()
                } else {
                    message.into()
                };
            }
            Ok(()) if background => {
                self.counter_pickable_needed = false;
                self.counter_pickable_pending = true;
            }
            Ok(()) => {
                error.clear();
                self.bot_selection.foreground = bot_job;
                *loading = Some(label);
            }
        }
        true
    }

    pub fn reset_session(&mut self) {
        self.ready.clear_session();
        *self = Self {
            session: self.session,
            prefs: std::mem::take(&mut self.prefs),
            install_initialized: self.install_initialized,
            install_edit: std::mem::take(&mut self.install_edit),
            install_status: std::mem::take(&mut self.install_status),
            capture: std::mem::take(&mut self.capture),
            saves: std::mem::take(&mut self.saves),
            local_status: std::mem::take(&mut self.local_status),
            clients: std::mem::take(&mut self.clients),
            ready: std::mem::take(&mut self.ready),
            ..Self::default()
        };
    }

    pub fn sync_patch(&mut self, previous: &Model, next: &Model) {
        if crate::patch::context_changed(previous, next) {
            self.reset_patch();
        } else {
            self.sync_draft(&previous.draft, &next.draft);
        }
    }

    pub fn sync_draft(
        &mut self,
        previous: &crate::champ_select::Panel,
        next: &crate::champ_select::Panel,
    ) {
        if previous.game != next.game || next.phase != "ChampSelect" {
            self.bench_status.clear();
            self.clear_counter();
        } else if !next.active
            || (self.counter_enemy != 0
                && !next.enemies.iter().any(|(id, _)| *id == self.counter_enemy))
        {
            self.clear_counter();
        } else if previous.local_actions != next.local_actions
            || (self.counter_role.is_none() && previous.own_position != next.own_position)
        {
            self.clear_matchup();
        }
    }

    pub fn reset_patch(&mut self) {
        self.session += 1;
        self.counter_attempt = 0;
        self.patch = Default::default();
        self.display_patch.clear();
        self.clear_counter();
    }

    pub fn apply_display_patch(&mut self, session: u64, prefix: &str, version: String) {
        if self.session == session && self.patch.version() == Some(prefix) {
            self.display_patch = version;
        }
    }

    fn request_counter(
        &mut self,
        model: &Model,
        enemy: u64,
        name: &str,
        role: crate::counter::Role,
    ) {
        if !model.connected || model.draft.phase != "ChampSelect" {
            self.clear_matchup();
            return;
        }
        let Some(patch) = self.patch.version() else {
            self.clear_matchup();
            return;
        };
        if !self.locked_enemy(model, enemy) {
            self.clear_matchup();
            self.counter_identity_error = Some("Invalid opponent ID");
            return;
        }
        let mut request = match crate::counter::Request::new(
            model.generation,
            model.draft.game,
            enemy,
            name,
            role,
            patch,
        ) {
            Ok(request) => request,
            Err(error) => {
                self.clear_matchup();
                self.counter_identity_error = Some(error);
                return;
            }
        };
        request.attempt = self.counter_attempt;
        if self.counter_attempted.as_ref() == Some(&request) {
            return;
        }
        self.clear_matchup();
        self.counter_attempt += 1;
        request.attempt = self.counter_attempt;
        self.counter_pending = Some(request.clone());
        self.counter_request = Some(request.clone());
        self.counter_attempted = Some(request);
        self.counter_pickable_needed = true;
    }

    fn can_retry_counter(&self) -> bool {
        self.patch.version().is_some()
            && self.counter_identity_error.is_none()
            && (!self.counter_error.is_empty() || !self.counter_availability_error.is_empty())
    }

    fn locked_enemy(&self, model: &Model, enemy: u64) -> bool {
        enemy != 0
            && self.counter_enemy == enemy
            && model.draft.active
            && model.draft.enemies.iter().any(|(id, _)| *id == enemy)
    }

    pub fn availability_ready(&self, draft: &crate::champ_select::Panel) -> bool {
        self.counter_attempted.is_some()
            && !self.counter_pickable_needed
            && !self.counter_pickable_pending
            && self.counter_availability_error.is_empty()
            && draft.pickable.is_some()
    }

    fn retry_counter(&mut self) {
        if self.can_retry_counter() {
            if !self.counter_error.is_empty() {
                self.counter_attempted = None;
            }
            self.counter_pickable_needed = true;
            self.counter_availability_error.clear();
        }
    }

    fn current_counter(
        &self,
        model: &Model,
        session: u64,
        request: &crate::counter::Request,
    ) -> bool {
        model.connected
            && self.session == session
            && model.generation == request.generation
            && model.draft.game == request.game
            && model.draft.phase == "ChampSelect"
            && self.patch.version() == Some(&request.patch)
            && self.counter_attempted.as_ref() == Some(request)
            && self.locked_enemy(model, request.enemy)
            && self.counter_role.is_none_or(|role| role == request.role)
    }

    pub fn finish_availability(
        &mut self,
        model: &Model,
        session: u64,
        attempt: u64,
        message: String,
    ) -> bool {
        if !self.counter_pickable_pending
            || !self.counter_attempted.as_ref().is_some_and(|request| {
                request.attempt == attempt && self.current_counter(model, session, request)
            })
        {
            return false;
        }
        self.counter_pickable_pending = false;
        self.counter_availability_error = message;
        true
    }

    pub fn finish_counter(
        &mut self,
        model: &Model,
        session: u64,
        request: crate::counter::Request,
        result: Result<crate::counter::Results, String>,
    ) -> bool {
        if !self.current_counter(model, session, &request)
            || self.counter_pending.as_ref() != Some(&request)
            || result.as_ref().is_ok_and(|rows| rows.request != request)
        {
            return false;
        }
        self.counter_pending = None;
        match result {
            Ok(result) => {
                self.counter_result = Some(result);
                self.counter_error.clear();
            }
            Err(message) => {
                self.counter_result = None;
                self.counter_error = message;
            }
        }
        true
    }

    pub fn select_counter(&mut self, enemy: u64, role: crate::counter::Role) {
        self.counter_enemy = enemy;
        self.counter_role = Some(role);
    }

    pub fn preview_counter(
        &mut self,
        request: crate::counter::Request,
        result: crate::counter::Results,
    ) {
        self.select_counter(request.enemy, request.role);
        self.counter_attempted = Some(request);
        self.counter_result = Some(result);
    }
    pub fn clear_counter(&mut self) {
        self.clear_matchup();
        self.counter_enemy = 0;
        self.counter_role = None;
    }

    fn clear_matchup(&mut self) {
        self.counter_request = None;
        self.counter_pending = None;
        self.counter_result = None;
        self.counter_error.clear();
        self.counter_availability_error.clear();
        self.counter_pickable_needed = false;
        self.counter_pickable_pending = false;
        self.counter_identity_error = None;
        self.counter_attempted = None;
    }
    fn builds(&mut self, ui: &Ui, model: &Model) -> Option<Job> {
        use crate::builds::Action;
        unsafe {
            imgui::sys::igSetNextItemOpen(self.prefs.builds_open, imgui::Condition::Always as i32);
        }
        let open = ui.collapsing_header("Manage builds & runes", imgui::TreeNodeFlags::empty());
        if open != self.prefs.builds_open {
            self.prefs.builds_open = open;
            self.saves.record(self.prefs.save());
        }
        if !open {
            return None;
        }
        let lists = &model.builds;
        let mut action = if lists.account == 0 && !self.builds_requested {
            self.builds_requested = true;
            Some(Action::Refresh)
        } else {
            None
        };
        if ui.small_button("Refresh lists") {
            self.set_selection.clear();
            self.rune_selection.clear();
            action = Some(Action::Refresh);
        }
        ui.same_line();
        ui.text_disabled(format!(
            "{} item sets | {} rune pages",
            lists.sets.len(),
            lists.runes.len() + lists.builtin_runes.len()
        ));
        self.set_selection
            .retain(|id| lists.sets.iter().any(|(key, _)| key == id));
        self.rune_selection
            .retain(|id| lists.runes.iter().any(|(key, _)| key == id));
        let buttons = [
            (
                "Delete ALL sets",
                Action::DeleteSets(lists.sets.iter().map(|(id, _)| id.clone()).collect()),
            ),
            (
                "Delete ALL runes",
                Action::DeleteRunes(lists.runes.iter().map(|(id, _)| *id).collect()),
            ),
            (
                "Delete imported only",
                Action::DeleteImported(
                    lists
                        .sets
                        .iter()
                        .filter(|(id, _)| crate::builds::imported_set(id))
                        .map(|(id, _)| id.clone())
                        .collect(),
                    lists
                        .runes
                        .iter()
                        .filter(|(_, name)| crate::builds::imported_rune(name))
                        .map(|(id, _)| *id)
                        .collect(),
                ),
            ),
            (
                "Delete selected sets",
                Action::DeleteSets(self.set_selection.clone()),
            ),
            (
                "Delete selected runes",
                Action::DeleteRunes(self.rune_selection.clone()),
            ),
        ];
        for (i, (label, choice)) in buttons.into_iter().enumerate() {
            if i == 2 {
                ui.set_next_item_width(230.);
                ui.input_text("##buildSearch", &mut self.build_filter)
                    .hint("Search sets and runes...")
                    .build();
            }
            ui.same_line();
            let empty = match &choice {
                Action::DeleteSets(sets) => sets.is_empty(),
                Action::DeleteRunes(runes) => runes.is_empty(),
                Action::DeleteImported(sets, runes) => sets.is_empty() && runes.is_empty(),
                _ => false,
            };
            let _disabled = ui.begin_disabled(empty);
            if ui.button(label) {
                if i < 2 {
                    self.delete_pending = Some(choice);
                    ui.open_popup("Delete builds or runes");
                } else {
                    action = Some(choice);
                }
            }
        }
        ui.modal_popup("Delete builds or runes", || {
            ui.text("Delete the selected entries from the current account?");
            if ui.button("Delete entries") {
                action = self.delete_pending.take();
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                self.delete_pending = None;
                ui.close_current_popup();
            }
        });
        let filter = self.build_filter.trim().to_lowercase();
        let visible = |name: &str| filter.is_empty() || name.to_lowercase().contains(&filter);
        let list_height =
            if lists.sets.is_empty() && lists.runes.is_empty() && lists.builtin_runes.is_empty() {
                20.
            } else {
                54.
            };
        let stacked = ui.content_region_avail()[0] < 620.;
        if let Some(_table) = ui.begin_table_with_flags(
            "buildManagerColumns",
            if stacked { 1 } else { 2 },
            T::SIZING_STRETCH_SAME,
        ) {
            ui.table_next_column();
            ui.text(format!("Item sets ({} selected)", self.set_selection.len()));
            if ui.small_button("Select visible##sets") {
                self.set_selection.extend(
                    lists
                        .sets
                        .iter()
                        .filter(|(_, name)| visible(name))
                        .map(|(id, _)| id.clone()),
                );
            }
            ui.same_line();
            if ui.small_button("Clear selection##sets") {
                self.set_selection.clear();
            }
            ui.child_window("itemSetList")
                .size([0., list_height])
                .border(true)
                .build(|| {
                    if lists.sets.is_empty() {
                        ui.text_disabled("No item sets.");
                    }
                    for (id, name) in lists.sets.iter().filter(|(_, name)| visible(name)) {
                        let label = if crate::builds::imported_set(id) {
                            format!("{name} [imported]")
                        } else {
                            name.clone()
                        };
                        let mut selected = self.set_selection.contains(id);
                        if ui.checkbox(format!("{label}##{id}"), &mut selected) {
                            if selected {
                                self.set_selection.insert(id.clone());
                            } else {
                                self.set_selection.remove(id);
                            }
                        }
                        if ui.is_item_hovered() {
                            ui.tooltip_text(name);
                        }
                    }
                });
            ui.table_next_column();
            ui.text(format!(
                "Rune pages ({} selected)",
                self.rune_selection.len()
            ));
            if ui.small_button("Select visible##runes") {
                self.rune_selection.extend(
                    lists
                        .runes
                        .iter()
                        .filter(|(_, name)| visible(name))
                        .map(|(id, _)| *id),
                );
            }
            ui.same_line();
            if ui.small_button("Clear selection##runes") {
                self.rune_selection.clear();
            }
            ui.child_window("runePageList")
                .size([0., list_height])
                .border(true)
                .build(|| {
                    if lists.runes.is_empty() && lists.builtin_runes.is_empty() {
                        ui.text_disabled("No rune pages.");
                    }
                    for (id, name) in lists.runes.iter().filter(|(_, name)| visible(name)) {
                        let label = if crate::builds::imported_rune(name) {
                            format!("{name} [imported]")
                        } else {
                            name.clone()
                        };
                        let mut selected = self.rune_selection.contains(id);
                        if ui.checkbox(format!("{label}##{id}"), &mut selected) {
                            if selected {
                                self.rune_selection.insert(*id);
                            } else {
                                self.rune_selection.remove(id);
                            }
                        }
                        if ui.is_item_hovered() {
                            ui.tooltip_text(name);
                        }
                    }
                    for (i, name) in lists
                        .builtin_runes
                        .iter()
                        .enumerate()
                        .filter(|(_, name)| visible(name))
                    {
                        let _disabled = ui.begin_disabled(true);
                        ui.checkbox(format!("{name} [built-in]##{i}"), &mut false);
                    }
                });
        }
        status(ui, &lists.notice);
        action.map(Job::Builds)
    }
    fn message(&self, ui: &Ui, model: &Model, loading: Option<&str>, error: &str) {
        if let Some(label) = loading {
            ui.text_disabled(label);
        }
        if !error.is_empty() {
            status(ui, error);
        } else if loading.is_none() {
            status(ui, &model.controls.notice);
        }
    }

    fn profile(&mut self, ui: &Ui, model: &Model, loading: bool) -> Option<Job> {
        let mut action = None;
        ui.text("Status:");
        ui.input_text_multiline(
            "##inputStatus",
            &mut self.profile_status,
            [
                -1.,
                (ui.text_line_height() + ui.clone_style().frame_padding[1]) * 6.,
            ],
        )
        .allow_tab_input(true)
        .build();
        if ui.button("Submit status") {
            action = Some(Action::Status(self.profile_status.clone()));
        }
        for (i, (label, value)) in [
            ("Online", "online"),
            ("Mobile", "mobile"),
            ("Away", "away"),
            ("Offline", "offline"),
        ]
        .into_iter()
        .enumerate()
        {
            ui.same_line();
            if ui.radio_button(label, &mut self.availability, i) {
                action = Some(Action::Availability(value));
            }
        }
        for (label, resume) in [("Disconnect from chat", false), ("Reconnect to chat", true)] {
            ui.same_line();
            if ui.button(label) {
                action = Some(Action::ChatConnection(resume));
            }
        }
        ui.separator();
        use crate::controls::{Badges, DIVISIONS, QUEUES, RANKS};
        let queue_labels = QUEUES.map(|queue| queue.0);
        for (index, (label, options, width)) in [
            ("Rank", &RANKS[..], 170.),
            ("Division", &DIVISIONS[..], 90.),
            ("Queue", &queue_labels[..], 160.),
        ]
        .into_iter()
        .enumerate()
        {
            if index != 0 {
                ui.same_line();
            }
            ui.set_next_item_width(width);
            ui.combo_simple_string(label, &mut self.display_rank[index], options);
        }
        ui.columns(2, "##rankActions", false);
        if ui.button("Submit##rank") {
            action = Some(Action::RankDisplay(Some(self.display_rank)));
        }
        ui.same_line();
        if ui.button("Empty##rank") {
            action = Some(Action::RankDisplay(None));
        }
        help(ui, "Shown in the friends list.");
        ui.next_column();
        if ui.button("Invisible banner") {
            action = Some(Action::Banner);
        }
        help(ui, "Available when the previous season was unranked.");
        ui.columns(1, "##rankActionsEnd", false);
        ui.separator();
        ui.text("Challenge badges:");
        ui.same_line();
        if ui.button("Empty##badges") {
            action = Some(Action::Badges(Badges::Clear));
        }
        ui.same_line();
        if ui.button("Copy 1st to all 3") {
            action = Some(Action::Badges(Badges::CopyFirst));
        }
        ui.same_line();
        ui.text("Glitched:");
        for id in 0..=5 {
            ui.same_line();
            if ui.button(format!("{id}##badge")) {
                action = Some(Action::Badges(Badges::Repeat(id)));
            }
        }
        ui.separator();
        ui.text("Challenge Points Text:");
        ui.same_line();
        ui.set_next_item_width(((ui.io().display_size[0] + 15.) / 3.).floor());
        ui.input_text("##challengePoints", &mut self.challenge_points)
            .build();
        ui.same_line();
        if ui.button("Submit##challengePoints") {
            action = Some(Action::ChallengePoints(self.challenge_points.clone()));
        }
        ui.same_line();
        if ui.button("Set Challenges Rank") {
            action = Some(Action::ChallengeRank(self.display_rank[0]));
        }
        help(ui, "Uses the rank selected above.");
        ui.separator();
        ui.text("Mastery:");
        ui.input_int("##masteryScore", &mut self.mastery_score)
            .step(1)
            .step_fast(100)
            .build();
        ui.same_line();
        if ui.button("Submit##masteryScore") {
            action = Some(Action::MasteryScore(self.mastery_score));
        }
        help(
            ui,
            "Shown when hovering over the profile in the friends list.",
        );
        ui.separator();
        ui.text("Icon:");
        ui.input_int("##icon", &mut self.icon)
            .step(1)
            .step_fast(100)
            .build();
        ui.same_line();
        if ui.button("Set profile icon") {
            action = Some(Action::ProfileIcon(self.icon));
        }
        ui.same_line();
        if ui.button("Set chat icon") {
            action = Some(Action::ChatIcon(self.icon));
        }
        ui.set_next_item_width(-1.);
        ui.input_text("##backgroundSearch", &mut self.skin_search)
            .hint("Search champion or skin...")
            .build();
        if self.skin_search.trim().is_empty() {
            return action.map(Job::Control);
        }
        if model.controls.skins.is_empty() {
            if self.skins_requested != Some(model.generation) || loading {
                ui.text_disabled("Skin data is still being fetched");
            }
            let retry = self.skins_requested == Some(model.generation)
                && !loading
                && ui.button("Retry loading skins");
            if action.is_none()
                && model.connected
                && !loading
                && (self.skins_requested != Some(model.generation) || retry)
            {
                self.skins_requested = Some(model.generation);
                action = Some(Action::LoadSkins);
            }
        } else {
            let filter = self.skin_search.trim().to_lowercase();
            for group in model.controls.skins.iter() {
                let name = &group.champion;
                let name_matches = filter.is_empty() || name.to_lowercase().contains(&filter);
                if !name_matches
                    && !group
                        .skins
                        .iter()
                        .any(|(_, skin)| skin.to_lowercase().contains(&filter))
                {
                    continue;
                }
                let _champion = ui.push_id_usize(group.skins[0].0 as usize);
                let node = ui.tree_node_config(name);
                let node = if filter.is_empty() {
                    node
                } else {
                    node.opened(true, imgui::Condition::Always)
                };
                if let Some(_tree) = node.push() {
                    for (id, skin) in group
                        .skins
                        .iter()
                        .filter(|(_, skin)| name_matches || skin.to_lowercase().contains(&filter))
                    {
                        let _skin = ui.push_id_usize(*id as usize);
                        if ui.button(skin) {
                            action = Some(Action::Background(*id));
                        }
                    }
                }
            }
        }
        action.map(Job::Control)
    }

    fn misc(&mut self, ui: &Ui, model: &Model, loading: bool) -> Option<Job> {
        use crate::misc::{Action as Misc, LOOT};
        let mut action = None;
        let width = ui.io().display_size[0] + 15.;
        let active_client = crate::lcu::selected_process();
        let process_label = |(pid, name): &(u32, String)| format!("{pid} : {name}");
        ui.text("Selected process: ");
        ui.same_line();
        ui.set_next_item_width((width / 3.).floor());
        let label = self
            .clients
            .iter()
            .find(|(pid, _)| *pid == active_client)
            .or_else(|| self.clients.first())
            .map(process_label)
            .unwrap_or_default();
        if let Some(_combo) = ui.begin_combo("##selectedProcess", label) {
            self.process_menu_open = true;
            for (i, client @ (pid, _)) in self.clients.iter().enumerate() {
                let selected = *pid == active_client || (i == 0 && active_client == 0);
                if ui
                    .selectable_config(process_label(client))
                    .selected(selected)
                    .build()
                {
                    self.client_request = Some(*pid);
                }
                if selected {
                    ui.set_item_default_focus();
                }
            }
        }
        ui.separator();
        ui.columns(3, "##clientControls", false);
        if ui.button("Launch another client") {
            self.local_status = self
                .prefs
                .launch_another()
                .err()
                .unwrap_or_else(|| "Client launch requested".into());
        }
        ui.next_column();
        if ui.button("Show client") {
            action = Some(Action::ShowClient);
        }
        ui.next_column();
        if ui.button("Launch legacy client") {
            ui.open_popup("Confirm legacy client");
        }
        ui.next_column();
        for (label, command) in [
            ("Close client", Action::CloseClient),
            ("Hide client", Action::HideClient),
            ("Restart UX", Action::RestartUx),
            ("Reconnect to game", Action::Reconnect),
            ("Claim event rewards", Action::Misc(Misc::ClaimEvents)),
        ] {
            if ui.button(label) {
                action = Some(command);
            }
            if label == "Reconnect to game" {
                help(
                    ui,
                    "Rejoins a game in progress without restarting the client.",
                );
            }
            if label == "Claim event rewards" {
                help(
                    ui,
                    "Claims pending event pass rewards and reports how many missions are still open.",
                );
            }
            ui.next_column();
        }
        if ui.button("Performance") {
            action = Some(Action::ClientPerformance(false));
        }
        if ui.is_item_hovered() {
            ui.tooltip_text("Enable low spec mode; disable motion effects and ability previews. Changed settings are backed up. Game graphics and close-during-game preference are preserved.");
        }
        ui.same_line();
        if ui.button("Restore##clientPerformance") {
            action = Some(Action::ClientPerformance(true));
        }
        if ui.is_item_hovered() {
            ui.tooltip_text(
                "Restore only the client settings changed by Performance, for the current account.",
            );
        }
        ui.columns(1, "##clientControlsEnd", false);
        ui.modal_popup("Confirm legacy client", || {
            ui.text(
                "Close the current League client and launch using a separate legacy configuration?",
            );
            if ui.button("Launch") {
                action = Some(Action::LaunchLegacy);
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                ui.close_current_popup();
            }
        });
        ui.separator();
        ui.columns(2, "##friendRequests", false);
        for (i, (label, accept)) in [
            ("Accept all friend requests", true),
            ("Delete all friend requests", false),
        ]
        .into_iter()
        .enumerate()
        {
            if i != 0 {
                ui.next_column();
            }
            if ui.button(label) {
                self.misc_pending = Some((Misc::FriendRequests(accept), format!("{label}?")));
                ui.open_popup("Confirm account action");
            }
        }
        ui.columns(1, "##friendRequestsEnd", false);
        ui.text(" From folder: ");
        ui.same_line();
        ui.set_next_item_width(ui.calc_text_size("WWWWWWWWWWWWWWWWWWWW")[0]);
        let folder = model
            .controls
            .groups
            .iter()
            .find(|(id, _)| Some(*id) == self.friend_group)
            .or_else(|| model.controls.groups.first());
        let folder_label = folder.map_or("**Default", |(_, name)| name.as_str());
        if let Some(_combo) = ui.begin_combo("##friendFolder", folder_label) {
            ui.input_text("##groupSearch", &mut self.friend_folder_search)
                .hint("Search folders...")
                .build();
            let query = self.friend_folder_search.to_lowercase();
            if !loading && action.is_none() && !self.groups_requested {
                action = Some(Action::Misc(Misc::LoadGroups));
                self.groups_requested = true;
            }
            for (id, name) in model
                .controls
                .groups
                .iter()
                .filter(|(_, name)| name.to_lowercase().contains(&query))
            {
                let _id = ui.push_id_usize(*id as usize);
                let selected = folder.is_some_and(|(selected, _)| selected == id);
                if ui.selectable_config(name).selected(selected).build() {
                    self.friend_group = Some(*id);
                }
                if selected {
                    ui.set_item_default_focus();
                }
            }
        } else if !loading {
            self.groups_requested = false;
        }
        {
            let _disabled = ui.begin_disabled(folder.is_none());
            if ui.button("Remove friends in selected folder")
                && let Some((id, name)) = folder
            {
                self.misc_pending = Some((
                    Misc::RemoveGroup(*id),
                    format!("Remove friends in folder '{name}'?"),
                ));
                ui.open_popup("Confirm account action");
            }
        }
        ui.separator();
        if ui.button("Read current scale") {
            self.minimap_requested = true;
            self.minimap_edit = model.controls.minimap.unwrap_or_default();
            action = Some(Action::ReadMinimap);
        }
        if self.minimap_read != model.controls.minimap {
            self.minimap_read = model.controls.minimap;
            self.minimap_edit = model.controls.minimap.unwrap_or_default();
        }
        if self.minimap_read.is_none() && self.minimap_requested {
            ui.text_disabled("Current scale unavailable; use Read current scale to retry.");
        }
        {
            let _disabled = ui.begin_disabled(self.minimap_read.is_none());
            ui.set_next_item_width((ui.content_region_avail()[0] - 205.).max(160.));
            ui.slider_config("Client scale", 0.0, 10.5)
                .display_format("%.2f")
                .flags(imgui::SliderFlags::ALWAYS_CLAMP)
                .build(&mut self.minimap_edit);
            ui.same_line();
            ui.set_next_item_width(70.);
            ui.input_float("##minimapValue", &mut self.minimap_edit)
                .display_format("%.2f")
                .build();
            if ui.button("Apply minimap scale") {
                self.minimap_edit = (self.minimap_edit.clamp(0., 10.5) * 100.).round() / 100.;
                action = Some(Action::SetMinimap(self.minimap_edit));
            }
        }
        ui.columns(2, "##loot", false);
        ui.set_next_item_width(220_f32.min(ui.content_region_avail()[0]));
        ui.combo_simple_string("##lootType", &mut self.loot_kind, &LOOT.map(|kind| kind.0));
        if ui.button("Disenchant selected type") {
            self.misc_pending = Some((
                Misc::Disenchant(self.loot_kind),
                format!("Disenchant all {}?", LOOT[self.loot_kind].0),
            ));
            ui.open_popup("Confirm account action");
        }
        ui.next_column();
        if ui.button("Refund last purchase") {
            self.misc_pending = Some((
                Misc::Refund,
                "Send a refund request for the last purchase?".into(),
            ));
            ui.open_popup("Confirm account action");
        }
        help(ui, "Send a request to refund the most recent purchase.");
        ui.columns(1, "##lootEnd", false);
        ui.text("Champion name to ID");
        ui.set_next_item_width((width / 3.).floor());
        ui.input_text("##championNameToId", &mut self.champion_id_search)
            .build();
        let query = self.champion_id_search.trim().to_lowercase();
        ui.same_line();
        if !query.is_empty()
            && let Some((id, name)) = model
                .draft
                .champions
                .iter()
                .min_by_key(|(_, name)| champion_distance(&query, &name.to_lowercase()))
        {
            ui.text_wrapped(format!("{name} ID: {id}"));
        } else {
            ui.text(" ID:");
        }
        ui.separator();
        ui.text("Change your Riot ID:");
        ui.set_next_item_width((width / 4.).floor());
        ui.input_text("##newName", &mut self.new_name)
            .hint("Game name")
            .build();
        ui.same_line();
        ui.text("#");
        ui.same_line();
        ui.set_next_item_width((width / 5.).floor());
        ui.input_text("##newTag", &mut self.new_tag)
            .hint("Tag")
            .build();
        ui.same_line();
        {
            let _disabled = ui
                .begin_disabled(self.new_name.trim().is_empty() || self.new_tag.trim().is_empty());
            if ui.button("Change##riotId") {
                self.misc_pending = Some((
                    Misc::RiotId(self.new_name.clone(), self.new_tag.clone()),
                    format!(
                        "Change Riot ID to {}#{}?",
                        self.new_name.trim(),
                        self.new_tag.trim()
                    ),
                ));
                ui.open_popup("Confirm account action");
            }
        }
        if ui.button("Get email") {
            ui.open_popup("Get email instructions");
        }
        ui.modal_popup("Get email instructions", || {
            ui.text("Sign in to Riot Support and open My Tickets.");
            ui.text("Open browser developer tools with Ctrl+Shift+I, then search for 'email' with Ctrl+F.");
            if ui.button("Open Riot Support") {
                let support = "https://auth.riotgames.com/authorize?redirect_uri=https://login.playersupport.riotgames.com/login_callback&client_id=player-support-zendesk&ui_locales=en-us%20en-us&response_type=code&scope=openid%20email";
                self.local_status = reqwest::Url::parse(support)
                    .map_err(|_| "Invalid Riot Support address".to_owned())
                    .and_then(|url| crate::windows_ops::open_url(&url))
                    .err()
                    .unwrap_or_default();
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                ui.close_current_popup();
            }
        });
        if let Some(_modal) = ui.begin_modal_popup("Confirm account action") {
            if let Some((_, question)) = &self.misc_pending {
                ui.text(question);
            }
            if ui.button("Confirm") {
                action = self
                    .misc_pending
                    .take()
                    .map(|(action, _)| Action::Misc(action));
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                self.misc_pending = None;
                ui.close_current_popup();
            }
        }
        ui.separator();
        status(ui, &self.local_status);
        if !model.controls.misc_details.is_empty() {
            let mut details = model.controls.misc_details.clone();
            ui.input_text_multiline("##miscResult", &mut details, [-1., 180.])
                .read_only(true)
                .build();
        }
        action.map(Job::Control)
    }

    fn launch(&mut self, ui: &Ui) -> Option<Job> {
        if ui.button("Launch client") {
            self.status = self
                .prefs
                .launch()
                .err()
                .unwrap_or_else(|| "Client launch requested".into());
        }
        let locales = [
            ("en_US", "English (US)"),
            ("ja_JP", "Japanese"),
            ("ko_KR", "Korean"),
            ("zh_CN", "Chinese (Simplified)"),
            ("de_DE", "German"),
            ("es_ES", "Spanish"),
            ("pl_PL", "Polish"),
            ("ru_RU", "Russian"),
            ("fr_FR", "French"),
            ("tr_TR", "Turkce"),
            ("pt_BR", "Portuguese (Brazil)"),
            ("cs_CZ", "Czech"),
            ("el_GR", "Greek"),
            ("ro_RO", "Romanian"),
            ("hu_HU", "Hungarian"),
            ("en_GB", "English (UK)"),
            ("it_IT", "Italian"),
            ("es_MX", "Spanish (Mexico)"),
            ("es_AR", "Spanish (Argentina)"),
            ("en_AU", "English (Australia)"),
            ("ms_MY", "Malay"),
            ("en_PH", "English (Philippines)"),
            ("en_SG", "English (Singapore)"),
            ("th_TH", "Thai"),
            ("vi_VN", "Vietnamese"),
            ("id_ID", "Indonesian"),
            ("tl_PH", "Filipino"),
            ("zh_MY", "Chinese (Malaysia)"),
            ("zh_TW", "Chinese (Traditional)"),
        ];
        let language = locales
            .iter()
            .find(|(code, _)| *code == self.prefs.locale)
            .map_or(self.prefs.locale.as_str(), |(_, name)| *name);
        if let Some(_combo) =
            ui.begin_combo("Language", format!("{language} ({})", self.prefs.locale))
        {
            for (code, name) in locales {
                if ui
                    .selectable_config(format!("{name} ({code})"))
                    .selected(self.prefs.locale == code)
                    .build()
                {
                    self.prefs.set_locale(code);
                    self.saves.record(self.prefs.save());
                }
            }
        }
        ui.text("Client launch arguments:");
        ui.set_next_item_width(-1.);
        if ui
            .input_text("##launchArgs", &mut self.prefs.arguments)
            .enter_returns_true(true)
            .build()
            || ui.is_item_deactivated_after_edit()
        {
            self.saves.record(self.prefs.save());
        }
        let legacy = ui.button("Launch legacy client");
        status(ui, &self.status);
        legacy.then_some(Job::Control(Action::LaunchLegacy))
    }

    pub fn prepare_preview(&mut self) {
        // Synthetic Settings must never inspect the host installation.
        self.install_initialized = true;
    }

    fn players(
        &mut self,
        ui: &Ui,
        model: &Model,
        loading: Option<&str>,
        error: &str,
    ) -> Option<Job> {
        let mut action = None;
        if let Some(label) = loading {
            ui.text_disabled(label);
        }
        let _disabled = ui.begin_disabled(loading.is_some() || !model.connected);
        ui.set_next_item_width(130.);
        ui.combo_simple_string(
            "##lookupType",
            &mut self.lookup_type,
            &["Riot ID", "PUUID", "Summoner ID"],
        );
        ui.same_line();
        ui.set_next_item_width((ui.content_region_avail()[0] - 160.).max(180.));
        let entered = ui
            .input_text("##lookup", &mut self.prefs.player_name)
            .hint(["Name#TAG", "Player PUUID", "Summoner ID"][self.lookup_type])
            .enter_returns_true(true)
            .build();
        if ui.is_item_deactivated_after_edit() {
            self.saves.record(self.prefs.save());
        }
        ui.same_line();
        if ui.button("Search") || entered {
            action = Some(match self.lookup_type {
                0 => Job::Inspect(Some(self.prefs.player_name.clone())),
                mode => Job::InspectById(mode == 1, self.prefs.player_name.clone()),
            });
        }
        ui.same_line();
        if ui.button("Me") {
            action = Some(Job::Inspect(None));
        }
        if let Some((player, _)) = &model.inspected {
            section(ui, "Player");
            ui.text(&player.name);
            ui.text_disabled(format!("Summoner ID: {}", model.inspected_id));
        }
        {
            let _disabled = ui.begin_disabled(model.inspected.is_none());
            for (label, op) in [
                ("Invite to lobby", stats::Social::Lobby),
                ("Invite to friends", stats::Social::Friend),
                ("Add to block list", stats::Social::Block),
            ] {
                if ui.button(label) {
                    action = Some(Job::Social(op));
                }
                ui.same_line();
            }
            if ui.button("Rank") {
                action = Some(Job::InspectRank);
            }
            help(
                ui,
                "Real ranked stats of the looked-up player, read from /lol-ranked/v1/ranked-stats/{puuid}",
            );
        }
        if let Some((_, ranks)) = &model.inspected
            && !ranks.is_empty()
        {
            ui.text_wrapped(ranks.join("\n"));
        }
        if loading.is_none() {
            status(
                ui,
                if error.is_empty() {
                    model.inspected_notice
                } else {
                    error
                },
            );
        }
        if ui.button("Copy to clipboard") {
            ui.set_clipboard_text(model.inspected_json.as_ref());
        }
        if !model.inspected_json.is_empty() {
            let mut json = model.inspected_json.to_string();
            ui.input_text_multiline("##infoResult", &mut json, [-1., 350.])
                .read_only(true)
                .build();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::counter::Role;
    use crate::lcu::{Lcu, MockRequest};
    use serde_json::json;
    use std::{sync::mpsc, time::Instant};

    #[test]
    fn bot_selection_preserves_the_token_only_while_it_remains_supported() {
        let mut bots = Bots::default();
        let load = |bots: &mut Bots, levels| {
            bots.load(1, &Default::default(), None, &mut |method, path, _| {
                assert_eq!(method, reqwest::Method::GET);
                Ok(match path {
                    "/lol-lobby/v2/lobby" => {
                        json!({"gameConfig":{"isCustom":true,"customLobbyName":"Fixture"}})
                    }
                    "/lol-gameflow/v1/gameflow-phase" => json!("Lobby"),
                    "/lol-lobby/v2/lobby/custom/available-bots" => json!([
                        {"id":1,"botDifficulties":["EASY","MEDIUM"]},
                        {"id":2,"botDifficulties":levels},
                        {"id":3,"botDifficulties":[]}
                    ]),
                    _ => panic!("unexpected bot read"),
                })
            })
            .unwrap();
        };
        load(&mut bots, json!(["MEDIUM", "HARD"]));
        let mut selection = BotSelection {
            id: 1,
            level: Some("MEDIUM"),
            team: 1,
            ..Default::default()
        };
        selection.reconcile(&bots);
        selection.id = 2;
        selection.reconcile(&bots);
        assert_eq!(selection.level, Some("MEDIUM"));
        load(&mut bots, json!(["HARD", "MEDIUM"]));
        selection.reconcile(&bots);
        assert_eq!(selection.level, Some("MEDIUM"));
        load(&mut bots, json!(["HARD"]));
        selection.reconcile(&bots);
        assert_eq!(selection.level, None);
        selection.level = Some("HARD");
        selection.id = 1;
        selection.reconcile(&bots);
        assert_eq!(selection.level, None);
        selection.id = 3;
        assert!(selection.reconcile(&bots).unwrap().choices().is_empty());
        assert!(selection.reconcile(&Bots::default()).is_none());
        assert_eq!(
            (selection.id, selection.level, selection.team),
            (0, None, 1)
        );
    }

    fn get(endpoint: &'static str, result: crate::lcu::Result<serde_json::Value>) -> MockRequest {
        MockRequest {
            method: reqwest::Method::GET,
            endpoint,
            body: None,
            result,
        }
    }

    fn matchup() -> (Model, View) {
        let mut model = crate::fixture();
        model.draft.phase = "ChampSelect".into();
        model.draft.game = Some(42);
        model.draft.active = true;
        model.draft.enemies = vec![
            (22, "Ashe".into()),
            (11, "Maître Yi".into()),
            (9999, "Ashe".into()),
        ];
        model.draft.pickable = Some(vec![51].into());
        let mut view = View {
            patch: crate::patch::State::Ready("16.24".into()),
            ..Default::default()
        };
        view.select_counter(22, Role::Bottom);
        (model, view)
    }

    #[test]
    fn counter_uses_locked_ids_from_lcu_with_localized_or_missing_catalog_labels() {
        for (catalog, expected) in [
            (
                json!([{"id":11,"name":"Maître Yi","alias":"../other"}]),
                "Maître Yi",
            ),
            (json!([{"id":22,"name":"Ashe"}]), "#11"),
        ] {
            let mut client = Lcu::mocked([
                get(
                    "/lol-game-data/assets/v1/champion-summary.json",
                    Ok(catalog),
                ),
                get("/lol-gameflow/v1/gameflow-phase", Ok(json!("ChampSelect"))),
                get(
                    "/lol-champ-select/v1/session",
                    Ok(json!({
                        "gameId":42,"theirTeam":[{"cellId":5,"championId":"11"}],
                        "actions":[[{"actorCellId":5,"type":"pick","completed":true}]]
                    })),
                ),
                get("/lol-champions/v1/owned-champions-minimal", Ok(json!([]))),
                get(
                    "/lol-champ-select/v1/pickable-champion-ids",
                    Ok(json!([51, 15, 0])),
                ),
            ]);
            let mut stats = stats::Service::default();
            stats.reset(client.generation, true);
            let panel = stats.refresh_draft(&mut client).unwrap();
            assert_eq!(panel.enemies, [(11, expected.to_owned())]);
            let (_, mut view) = matchup();
            let (id, label) = &panel.enemies[0];
            view.select_counter(*id, Role::Jungle);
            view.request_counter(&stats.model, *id, label, Role::Jungle);
            let r = view.counter_request.take().unwrap();
            assert_eq!(
                r.source_url(),
                "https://lolalytics.com/lol/masteryi/counters/?lane=jungle&vslane=jungle&tier=all&patch=16.24"
            );
            stats
                .run(
                    &mut client,
                    Job::CounterPickable(panel.game, view.session, r.attempt),
                )
                .unwrap();
            assert_eq!(
                stats.model.draft.pickable.as_deref(),
                Some([51, 15].as_slice())
            );
            client.assert_mock_complete();
        }
    }

    #[test]
    fn unsupported_counter_clears_work_without_retrying_patch_and_reselection_recovers_once() {
        let (model, mut view) = matchup();
        let session = view.session;
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        let old = view.counter_request.take().unwrap();
        view.counter_pickable_pending = true;
        view.select_counter(9999, Role::Bottom);
        let (tx, rx) = mpsc::sync_channel(1);
        for _ in 0..10 {
            view.request_counter(&model, 9999, "Ashe", Role::Bottom);
            view.retry_counter();
            assert_eq!(view.counter_identity_error, Some("Unsupported champion ID"));
            assert!(!view.can_retry_counter());
            assert!(view.counter_request.is_none() && view.counter_pending.is_none());
            assert!(view.counter_result.is_none() && !view.counter_pickable_needed);
            assert!(!view.patch.poll(Instant::now(), &model, &tx));
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(view.patch.version(), Some("16.24"));
        assert!(!view.finish_availability(&model, session, old.attempt, "obsolete".into()));
        let late = crate::counter_fixture(&old);
        assert!(!view.finish_counter(&model, session, old.clone(), Ok(late.clone())));
        assert_eq!(view.counter_identity_error, Some("Unsupported champion ID"));
        view.select_counter(22, Role::Bottom);
        view.request_counter(&model, 22, "애쉬", Role::Bottom);
        let next = view.counter_request.take().unwrap();
        assert_ne!(old.attempt, next.attempt);
        assert_eq!(next.source_url(), old.source_url());
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        assert!(view.counter_request.is_none() && view.counter_identity_error.is_none());
        assert!(!view.finish_counter(&model, session, old, Err("late".into())));
        assert!(!view.finish_counter(&model, session, next.clone(), Ok(late)));
        let valid = crate::counter_fixture(&next);
        assert!(view.finish_counter(&model, session, next, Ok(valid)));
        assert_eq!(
            view.counter_result.unwrap().recommendations(&model.draft)[0].champion,
            51
        );
        assert_eq!(
            counter_label(22, "Ashe", &model.draft.enemies),
            "Ashe (#22)"
        );
        assert_eq!(counter_label(51, "##", &[]), "#51");
    }

    #[test]
    fn counter_rejects_late_jobs_after_draft_action_patch_or_connection_changes() {
        for change in [
            "enemy",
            "action",
            "game",
            "phase",
            "inactive",
            "patch",
            "generation",
            "role",
        ] {
            let (model, mut view) = matchup();
            let session = view.session;
            view.request_counter(&model, 22, "Ashe", Role::Bottom);
            let old = view.counter_request.take().unwrap();
            view.counter_pickable_pending = true;
            let mut next = model.clone();
            match change {
                "enemy" => next.draft.enemies.clear(),
                "action" => next.draft.local_actions[0] = Some(5),
                "game" => next.draft.game = Some(43),
                "phase" => next.draft.phase = "Lobby".into(),
                "inactive" => next.draft.active = false,
                "patch" => view.patch = crate::patch::State::Ready("16.25".into()),
                "generation" => next.generation += 1,
                "role" => view.select_counter(22, Role::Jungle),
                _ => {}
            }
            view.sync_patch(&model, &next);
            let result = crate::counter_fixture(&old);
            assert!(
                !view.finish_counter(&next, session, old.clone(), Ok(result)),
                "{change}"
            );
            assert!(
                !view.finish_availability(&next, session, old.attempt, "stale".into()),
                "{change}"
            );
            assert!(view.counter_result.is_none() && view.counter_availability_error.is_empty());
        }
    }

    #[test]
    fn counter_retry_distinguishes_availability_from_provider_failure() {
        let (model, mut view) = matchup();
        view.counter_enemy = 0;
        view.sync_draft(&model.draft, &model.draft);
        assert_eq!(view.counter_role, Some(Role::Bottom));
        view.select_counter(22, Role::Bottom);
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        let first = view.counter_request.take().unwrap();
        let session = view.session;
        view.counter_pickable_needed = false;
        view.counter_pickable_pending = true;
        assert!(view.finish_availability(&model, session, first.attempt, "failed".into()));
        view.retry_counter();
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        assert!(view.counter_request.is_none() && view.counter_pickable_needed);
        assert!(!view.availability_ready(&model.draft));
        view.counter_pickable_needed = false;
        view.counter_pickable_pending = true;
        assert!(view.finish_availability(&model, session, first.attempt, String::new()));
        assert!(view.availability_ready(&model.draft));
        assert!(view.finish_counter(&model, session, first.clone(), Err("timeout".into())));
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        assert!(view.counter_request.is_none() && view.can_retry_counter());
        view.retry_counter();
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        let second = view.counter_request.take().unwrap();
        assert_ne!(first.attempt, second.attempt);
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        assert!(view.counter_request.is_none() && !view.can_retry_counter());
    }

    #[test]
    fn counter_recovers_after_patch_timeout_without_reloading_player_or_statistics() {
        let mut client = Lcu::mocked([
            get(
                "/lol-summoner/v1/current-summoner",
                Ok(json!({"gameName":"Example","tagLine":"TEST","puuid":"first"})),
            ),
            get(
                "/lol-patch/v1/game-version",
                Err("Client request timed out".into()),
            ),
            get("/lol-patch/v1/game-version", Ok(json!("16.22.1"))),
        ]);
        let mut stats = stats::Service::default();
        stats.reset(client.generation, true);
        stats.identify(&mut client).unwrap();
        stats.model.ranks.push("fixture rank".into());
        stats.model.draft.phase = "ChampSelect".into();
        stats.model.draft.game = Some(42);
        stats.model.draft.active = true;
        stats.model.draft.enemies = vec![(22, "Ashe".into())];
        let model = &stats.model;
        let mut view = View::default();
        view.select_counter(22, Role::Bottom);
        let (tx, rx) = mpsc::sync_channel(1);
        let now = Instant::now();
        assert!(view.patch.poll(now, model, &tx));
        let first = rx.try_recv().unwrap();
        assert!(first.current(model));
        let response = first.read(&mut client);
        first.respond(response);
        view.patch.poll(view.patch.deadline().unwrap(), model, &tx);
        assert_eq!(model.player.name, "Example#TEST");
        assert!(matches!(view.patch, crate::patch::State::Failed { .. }));
        view.request_counter(model, 22, "Ashe", Role::Bottom);
        assert!(view.counter_request.is_none() && !view.counter_pickable_needed);
        view.patch.poll(view.patch.deadline().unwrap(), model, &tx);
        let retry = rx.try_recv().unwrap();
        let response = retry.read(&mut client);
        retry.respond(response);
        view.patch.poll(view.patch.deadline().unwrap(), model, &tx);
        assert_eq!(model.player.puuid, "first");
        assert_eq!(model.ranks, ["fixture rank"]);
        client.assert_mock_complete();
        view.request_counter(model, 22, "Ashe", Role::Bottom);
        let request = view.counter_request.take().unwrap();
        assert_eq!(request.patch, "16.22");
        assert!(view.counter_pickable_needed);
        view.request_counter(model, 22, "Ashe", Role::Bottom);
        assert!(view.counter_request.is_none());
        let result = crate::counter_fixture(&request);
        assert!(view.finish_counter(model, view.session, request, Ok(result)));
        assert!(view.counter_result.is_some());
    }

    #[test]
    fn patch_and_identity_can_finish_in_either_order() {
        for patch_first in [false, true] {
            let identity = "/lol-summoner/v1/current-summoner";
            let mut steps = vec![
                get(identity, Ok(json!({"gameName":"Example","puuid":"test"}))),
                get("/lol-patch/v1/game-version", Ok(json!("16.22.1"))),
            ];
            if patch_first {
                steps.reverse();
                steps.insert(0, get(identity, Err("Not ready".into())));
            }
            let mut client = Lcu::mocked(steps);
            let mut stats = stats::Service::default();
            stats.reset(1, true);
            let mut view = View::default();
            let (tx, rx) = mpsc::sync_channel(1);
            let now = Instant::now();
            assert_eq!(stats.identify(&mut client).is_err(), patch_first);
            view.patch.poll(now, &stats.model, &tx);
            let query = rx.try_recv().unwrap();
            let result = query.read(&mut client);
            if patch_first {
                let previous = stats.model.clone();
                stats.identify(&mut client).unwrap();
                view.sync_patch(&previous, &stats.model);
            }
            assert!(query.current(&stats.model));
            query.respond(result);
            view.patch
                .poll(view.patch.deadline().unwrap(), &stats.model, &tx);
            assert_eq!(view.patch.version(), Some("16.22"));
            assert_eq!(stats.model.player.name, "Example");
            client.assert_mock_complete();
        }
    }

    #[test]
    fn same_patch_and_matchup_cannot_accept_another_players_late_results() {
        let mut model = Model {
            connected: true,
            generation: 1,
            ..Model::default()
        };
        model.draft.phase = "ChampSelect".into();
        model.draft.game = Some(42);
        model.draft.active = true;
        model.draft.enemies = vec![(22, "Ashe".into())];
        model.player.puuid = "one".into();
        let mut view = View {
            patch: crate::patch::State::Ready("16.22".into()),
            ..View::default()
        };
        let old_session = view.session;
        view.select_counter(22, Role::Bottom);
        view.apply_display_patch(old_session, "16.22", "16.22.1".into());
        view.request_counter(&model, 22, "Ashe", Role::Bottom);
        let old_request = view.counter_request.take().unwrap();
        let mut next = model.clone();
        next.player.puuid = "two".into();
        view.sync_patch(&model, &next);
        assert!(view.display_patch.is_empty() && view.counter_pending.is_none());
        view.patch = crate::patch::State::Ready("16.22".into());
        view.select_counter(22, Role::Bottom);
        view.request_counter(&next, 22, "Ashe", Role::Bottom);
        view.apply_display_patch(old_session, "16.22", "16.22.1".into());
        assert!(view.display_patch.is_empty());
        let result = crate::counter_fixture(&old_request);
        assert!(!view.finish_counter(&next, old_session, old_request.clone(), Ok(result)));
        assert!(!view.finish_counter(&next, old_session, old_request.clone(), Err("Stale".into())));
        assert!(view.counter_result.is_none() && view.counter_error.is_empty());
        assert_eq!(view.counter_pending, Some(old_request));
    }

    #[test]
    fn idle_misc_draw_does_not_submit_a_foreground_job() {
        let _guard = crate::graphics::TEST_CONTEXT.lock().unwrap();
        let mut context = imgui::Context::create();
        context.set_ini_filename(None);
        context.io_mut().display_size = [785., 522.];
        context.fonts().build_rgba32_texture();
        let mut view = View::default();
        let model = Model {
            connected: true,
            ..Default::default()
        };
        for _ in 0..3 {
            let ui = context.frame();
            let job = ui
                .window("Misc test")
                .size([785., 522.], imgui::Condition::Always)
                .build(|| view.misc(ui, &model, false))
                .flatten();
            assert!(job.is_none());
            context.render();
        }
    }
}
