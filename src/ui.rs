mod account;
#[cfg(test)]
mod interaction;
mod navigation;
mod play;
mod settings;
mod statistics;
mod tools;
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
        "client returned http",
        "timed out",
        "invalid ",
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

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[derive(Debug, PartialEq)]
struct ReviewedEntry {
    kind: &'static str,
    id: String,
    name: String,
    hidden: bool,
}

impl ReviewedEntry {
    fn label(&self) -> String {
        // Keep raw IDs and names in the snapshot. Only the rendered label
        // may replace a newline or tab with a space.
        let suffix = if self.hidden { " (hidden)" } else { "" };
        let name = self.name.replace(char::is_control, " ");
        format!("{} · {name}{suffix}", self.kind)
    }
}

#[derive(Debug, PartialEq)]
struct DeletionPreview {
    target: String,
    hidden: usize,
    entries: Vec<ReviewedEntry>,
}

struct PendingDeletion {
    account: u64,
    action: crate::builds::Action,
    review: Option<DeletionPreview>,
}

fn review_targets<T: Eq + std::hash::Hash + ToString>(
    targets: &std::collections::HashSet<T>,
    rows: &[(T, String)],
    filter: &str,
    kind: &'static str,
    review: &mut DeletionPreview,
) -> Option<()> {
    // Use list order, including hidden rows. Never silently collapse two
    // different entries into the single ID a write would address.
    let mut seen = std::collections::HashSet::new();
    for (key, name) in rows.iter().filter(|(key, _)| targets.contains(key)) {
        if !seen.insert(key) {
            return None;
        }
        let hidden = !filter.is_empty() && !name.to_lowercase().contains(filter);
        review.hidden += usize::from(hidden);
        review.entries.push(ReviewedEntry {
            kind,
            id: key.to_string(),
            name: name.clone(),
            hidden,
        });
    }
    (seen.len() == targets.len()).then_some(())
}

fn deletion_summary(
    action: &crate::builds::Action,
    lists: &crate::builds::Lists,
    filter: &str,
) -> Option<DeletionPreview> {
    use crate::builds::Action::*;
    let (sets, runes) = action.deletion_counts();
    let items = counted(sets, "item set", "item sets");
    let pages = counted(runes, "rune page", "rune pages");
    let target = match (sets, runes) {
        (0, 0) => return None,
        (0, _) => pages,
        (_, 0) => items,
        _ => format!("{items} and {pages}"),
    };
    let filter = filter.trim().to_lowercase();
    let mut review = DeletionPreview {
        target,
        hidden: 0,
        entries: Vec::with_capacity(sets + runes),
    };
    if let DeleteSets(ids) | DeleteImported(ids, _) = action {
        review_targets(ids, &lists.sets, &filter, "Item set", &mut review)?;
    }
    if let DeleteRunes(ids) | DeleteImported(_, ids) = action {
        review_targets(ids, &lists.runes, &filter, "Rune page", &mut review)?;
    }
    Some(review)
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
        format!(" · Your turn to {}", panel.turn)
    };
    ui.align_text_to_frame_padding();
    if let Some(deadline) = panel.deadline {
        let left = deadline
            .saturating_duration_since(std::time::Instant::now())
            .as_secs_f32();
        ui.text_colored(
            palette::PENDING,
            format!("{} {left:.1}s{turn}", panel.timer_phase),
        );
    } else if panel.active {
        ui.text_disabled(format!("{} Countdown unavailable{turn}", panel.timer_phase));
    } else if panel.phase == "ChampSelect" {
        ui.text_disabled("Waiting for champion select details...");
    } else {
        ui.text_disabled("Set your choices for the next draft.");
    }
    ui.same_line();
    right_align(ui, 216.);
    ui.checkbox("Blue/red side notification", &mut config.side_notification);
    for (index, (kind, auto, button, late)) in [
        ("pick", "Auto pick", "Lock now", "Lock late"),
        ("ban", "Auto ban", "Ban now", "Ban late"),
    ]
    .into_iter()
    .enumerate()
    {
        let _id = ui.push_id_usize(index);
        if ui.checkbox(auto, &mut config.immediate[index]) && config.immediate[index] {
            config.late[index] = false;
        }
        ui.same_line_with_pos(111.);
        ui.set_next_item_width(177.);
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
        ui.same_line_with_pos(398.);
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

fn counter_controls(ui: &Ui, model: &Model, view: &mut View, compact: bool) -> Option<Job> {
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
    let label = if compact {
        ui.same_line();
        right_align(ui, 370.);
        format!("Counter {name}")
    } else {
        ui.align_text_to_frame_padding();
        ui.text("Counter");
        ui.same_line_with_pos(111.);
        name.clone()
    };
    let button = compact_label(ui, &label, if compact { 112. } else { 160. });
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
        ui.text_colored(palette::STATUS_ERROR, "Counter unavailable (?)");
        if ui.is_item_hovered() {
            ui.tooltip_text(format!(
                "{}\n{}",
                view.counter_error, view.counter_availability_error
            ));
        }
        if !compact && view.can_retry_counter() {
            ui.same_line();
            if ui.small_button("Retry Counter") {
                view.retry_counter();
            }
        }
    } else if view.counter_pending.is_some() {
        ui.text_colored(palette::PENDING, "Loading counters...");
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
            let close = ui.button("Close");
            ui.set_item_default_focus();
            if close || ui.is_key_pressed_no_repeat(imgui::Key::Escape) {
                view.report_selection.clear();
                ui.close_current_popup();
                action = None;
            }
        });
    action
}

fn champion_preview(
    chosen: u64,
    committed: bool,
    random: bool,
    options: &[(u64, String)],
) -> String {
    match chosen {
        0 if !committed => "Select champion".into(),
        0 => "None".into(),
        crate::champ_select::RANDOM_PICK if random => "Random".into(),
        id => options
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, name)| counter_label(id, name, options))
            .unwrap_or_else(|| format!("Champion #{id}")),
    }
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
    let preview = champion_preview(chosen, picker.committed, random, options);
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
        picker.pending = (picker.committed || chosen != 0).then_some(chosen);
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
        ui.text_disabled(if panel.phase == "ChampSelect" {
            "No teammates listed yet."
        } else {
            "Teammates appear during champion select."
        });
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
    let eligible = panel
        .friends
        .iter()
        .filter(|friend| !friend.in_lobby)
        .count();
    let can_invite = {
        let _disabled = ui.begin_disabled(eligible == 0);
        ui.button(format!("Invite all ({eligible})"))
    };
    help(
        ui,
        "Send one request to invite all online League friends outside the lobby, including away and busy friends.",
    );
    if can_invite {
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
        ui.text_disabled("No online friends listed. Refresh to check.");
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
                    ui.text_disabled("Joined");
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
    #[cfg(test)]
    page_scroll: (f32, f32),
    // Only the normal application may launch an external process from the UI.
    pub live: bool,
    pub preview_report: bool,
    pub preview_build_review: bool,
    pub ready: crate::ready::Config,
    pub game_visible: bool,
    game_panel: Option<play::Panel>,
    dodge_pending: Option<(u64, String, Option<u64>)>,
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
    set_selection: std::collections::HashMap<String, String>,
    rune_selection: std::collections::HashMap<u64, String>,
    delete_pending: Option<PendingDeletion>,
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
    check_import: bool,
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
    misc_pending: Option<tools::Confirmation>,
    icon: i32,
    mastery_score: i32,
    challenge_points: String,
    skins_requested: Option<u64>,
    minimap_edit: f32,
    minimap_read: Option<f32>,
    pub filter: String,
    pub cleared: bool,
    lookup_type: usize,
    lookup_dirty: bool,
    social_pending: Option<account::SocialConfirmation>,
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
        let lookup = matches!(&job, Job::Inspect(_) | Job::InspectById(..));
        let bot_job = matches!(&job, Job::AddBot(_) | Job::LoadBots | Job::CreateRoom(_));
        let import = matches!(&job, Job::Control(Action::ImportSettings(..)));
        let label = job.label();
        match requests.submit(model, &mut self.history, job) {
            Err("Request not queued") if background => return false,
            Err(message) if background => self.stop_availability(message),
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
                self.check_import |= import;
                if lookup {
                    self.lookup_dirty = false;
                }
                self.bot_selection.foreground = bot_job;
                *loading = Some(label);
            }
        }
        true
    }

    pub fn reset_session(&mut self) {
        self.ready.clear_session();
        *self = Self {
            live: self.live,
            session: self.session,
            prefs: std::mem::take(&mut self.prefs),
            install_initialized: self.install_initialized,
            install_edit: std::mem::take(&mut self.install_edit),
            install_status: std::mem::take(&mut self.install_status),
            capture: std::mem::take(&mut self.capture),
            saves: std::mem::take(&mut self.saves),
            local_status: std::mem::take(&mut self.local_status),
            // A session change can replace a reply before the user sees it.
            // Retain the reminder alone, never the player or the response.
            check_import: self.check_import,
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
        if play::Panel::for_phase(&previous.phase) != play::Panel::for_phase(&next.phase) {
            self.game_panel = None;
        }
        if previous.game != next.game || next.phase != "ChampSelect" {
            self.dodge_pending = None;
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

    pub fn stop_availability(&mut self, message: &str) {
        if self.counter_pickable_needed || self.counter_pickable_pending {
            self.counter_pickable_needed = false;
            self.counter_pickable_pending = false;
            self.counter_availability_error = message.into();
        }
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
    fn retain_build_selection(&mut self, lists: &crate::builds::Lists) {
        // A refreshed ID alone cannot identify the entry the user selected.
        self.set_selection.retain(|id, name| {
            lists
                .sets
                .iter()
                .any(|(key, title)| key == id && title == name)
        });
        self.rune_selection.retain(|id, name| {
            lists
                .runes
                .iter()
                .any(|(key, title)| key == id && title == name)
        });
    }

    fn builds(&mut self, ui: &Ui, model: &Model, allow_refresh: bool) -> Option<Job> {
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
        let mut action = if allow_refresh && lists.account == 0 && !self.builds_requested {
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
            "{} | {}",
            counted(lists.sets.len(), "item set", "item sets"),
            counted(
                lists.runes.len() + lists.builtin_runes.len(),
                "rune page",
                "rune pages"
            )
        ));
        self.retain_build_selection(lists);
        let preview = !self.live && std::mem::take(&mut self.preview_build_review);
        if preview {
            self.build_filter = "Practice".into();
        }
        let buttons = [
            (
                "Delete all sets...",
                Action::DeleteSets(lists.sets.iter().map(|(id, _)| id.clone()).collect()),
            ),
            (
                "Delete all runes...",
                Action::DeleteRunes(lists.runes.iter().map(|(id, _)| *id).collect()),
            ),
            (
                "Delete imported...",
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
                "Delete selected sets...",
                Action::DeleteSets(self.set_selection.keys().cloned().collect()),
            ),
            (
                "Delete selected runes...",
                Action::DeleteRunes(self.rune_selection.keys().copied().collect()),
            ),
        ];
        for (i, (label, choice)) in buttons.into_iter().enumerate() {
            if i == 2 {
                ui.set_next_item_width(180.);
                ui.input_text("##buildSearch", &mut self.build_filter)
                    .hint("Search sets and runes...")
                    .build();
            }
            ui.same_line();
            let _disabled =
                ui.begin_disabled(lists.account == 0 || choice.deletion_counts() == (0, 0));
            if ui.button(label) || (preview && matches!(choice, Action::DeleteImported(..))) {
                self.delete_pending = Some(PendingDeletion {
                    account: lists.account,
                    review: deletion_summary(&choice, lists, &self.build_filter),
                    action: choice,
                });
                ui.open_popup("Delete builds or runes");
            }
        }
        ui.modal_popup("Delete builds or runes", || {
            let valid = self.delete_pending.as_ref().and_then(|pending| {
                let review = pending.review.as_ref()?;
                (pending.account == lists.account
                    && lists.account != 0
                    && deletion_summary(&pending.action, lists, &self.build_filter).as_ref()
                        == Some(review))
                .then_some((&pending.action, review))
            });
            let Some((
                pending,
                DeletionPreview {
                    target,
                    hidden,
                    entries,
                },
            )) = valid
            else {
                self.delete_pending = None;
                ui.text_colored(
                    palette::PENDING,
                    "Changed or ambiguous entries. Refresh the lists before deleting.",
                );
                if cancel(ui) {
                    ui.close_current_popup();
                }
                return;
            };
            ui.text_disabled("Connected account");
            ui.same_line();
            ui.text(&model.player.name);
            ui.text(format!("Delete {target} from this account?"));
            if matches!(pending, Action::DeleteImported(..)) {
                ui.text("Matches set IDs starting with 'F1tExt-' and page names");
                ui.text("starting with 'F1tExt ' or 'F1t Rust ' (including the space).");
                ui.text_colored(
                    palette::PENDING,
                    "Manually named pages can match. Check each entry.",
                );
            }
            if *hidden != 0 {
                ui.text_colored(
                    palette::PENDING,
                    format!(
                        "Includes {} hidden by your search.",
                        counted(*hidden, "entry", "entries")
                    ),
                );
            }
            let height = (entries.len().min(5) as f32 + 1.) * ui.text_line_height_with_spacing();
            ui.child_window("Deletion targets")
                .size([460., height])
                .border(true)
                .build(|| {
                    for entry in entries {
                        ui.text_wrapped(entry.label());
                    }
                });
            ui.text_colored(
                palette::PENDING,
                "This cannot be undone. Built-in pages are kept.",
            );
            let delete = ui.button("Delete entries");
            ui.same_line();
            if cancel(ui) {
                self.delete_pending = None;
                ui.close_current_popup();
            } else if delete {
                action = self.delete_pending.take().map(|pending| pending.action);
                self.set_selection.clear();
                self.rune_selection.clear();
                ui.close_current_popup();
            }
        });
        let filter = self.build_filter.trim().to_lowercase();
        if !filter.is_empty() {
            ui.text_disabled("Search filters the list only. Hidden entries can still be selected.");
        }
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
                self.set_selection
                    .extend(lists.sets.iter().filter(|(_, name)| visible(name)).cloned());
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
                        let mut selected = self.set_selection.contains_key(id);
                        if ui.checkbox(format!("{label}##{id}"), &mut selected) {
                            if selected {
                                self.set_selection.insert(id.clone(), name.clone());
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
                        .cloned(),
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
                        let mut selected = self.rune_selection.contains_key(id);
                        if ui.checkbox(format!("{label}##{id}"), &mut selected) {
                            if selected {
                                self.rune_selection.insert(*id, name.clone());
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

    fn launch(&mut self, ui: &Ui) -> Option<Job> {
        section(ui, "Connect to League");
        ui.text_wrapped("F1tExt connects automatically when the League client is ready. If League is open, sign in and wait for your player name.");
        ui.spacing();
        if primary(ui, "Launch client") && self.live {
            self.status = self
                .prefs
                .launch()
                .err()
                .unwrap_or_else(|| "Client launch requested".into());
        }
        ui.same_line();
        ui.text_disabled(
            "If the client cannot be found, check the installation folder in Settings.",
        );
        status(ui, &self.status);
        section(ui, "Launch options");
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
            ("tr_TR", "Türkçe"),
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
        ui.set_next_item_width(260.);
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
        ui.text("Client launch arguments");
        help(
            ui,
            "Advanced options for the next launch. Only use arguments you understand.",
        );
        ui.set_next_item_width(-1.);
        if ui
            .input_text("##launchArgs", &mut self.prefs.arguments)
            .enter_returns_true(true)
            .build()
            || ui.is_item_deactivated_after_edit()
        {
            self.saves.record(self.prefs.save());
        }
        section(ui, "Legacy client");
        ui.text_disabled(
            "Use a separate legacy configuration. This can close a running League client.",
        );
        if ui.button("Launch legacy client...") {
            ui.open_popup("Confirm legacy launch");
        }
        if let Some(_popup) = ui.begin_modal_popup("Confirm legacy launch") {
            ui.text("Close the current League client if needed and use the legacy configuration?");
            let launch = ui.button("Launch legacy client");
            ui.same_line();
            if cancel(ui) {
                ui.close_current_popup();
            } else if launch {
                ui.close_current_popup();
                return Some(Job::Control(Action::LaunchLegacy));
            }
        }
        None
    }

    pub fn prepare_preview(&mut self) {
        // Synthetic Settings must never inspect the host installation.
        self.install_initialized = true;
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
    fn build_confirmation_counts_hidden_targets_and_rejects_ambiguous_or_missing_ids() {
        use crate::builds::{Action, Lists};
        let mut lists = Lists {
            sets: vec![
                ("a".into(), "Practice".into()),
                ("b".into(), "Other".into()),
            ],
            runes: vec![(5, "Practice page".into())],
            builtin_runes: vec!["Built in".into()],
            ..Default::default()
        };
        let single = Action::DeleteSets(["b".into()].into());
        let all = Action::DeleteImported(["a".into(), "b".into()].into(), [5].into());
        let review = deletion_summary(&single, &lists, "").unwrap();
        assert_eq!(review.target, "1 item set");
        assert_eq!(review.hidden, 0);
        assert_eq!(review.entries[0].label(), "Item set · Other");
        let review = deletion_summary(&all, &lists, " PracTice ").unwrap();
        assert_eq!(review.target, "2 item sets and 1 rune page");
        assert_eq!(review.hidden, 1);
        assert_eq!(
            review
                .entries
                .iter()
                .map(ReviewedEntry::label)
                .collect::<Vec<_>>(),
            [
                "Item set · Practice",
                "Item set · Other (hidden)",
                "Rune page · Practice page"
            ]
        );
        lists.runes[0].1 = "Practice\tpage".into();
        let changed = deletion_summary(&all, &lists, "Practice").unwrap();
        assert_eq!(review.entries[2].label(), changed.entries[2].label());
        assert_ne!(review, changed);
        lists.sets.push(("b".into(), "Duplicate".into()));
        assert_eq!(deletion_summary(&single, &lists, "Practice"), None);
        lists.sets.clear();
        assert_eq!(deletion_summary(&single, &lists, ""), None);
    }

    #[test]
    fn skipped_renamed_entries_stay_unselected_after_refresh_and_retry() {
        use crate::builds::{Action, Lists};
        let mut lists = Lists {
            account: 7,
            sets: vec![
                ("a".into(), "Shown".into()),
                ("b".into(), "Unchanged".into()),
            ],
            runes: vec![(2, "Shown".into())],
            ..Default::default()
        };
        let mut view = View {
            build_filter: "Shown".into(),
            set_selection: lists.sets.iter().cloned().collect(),
            rune_selection: lists.runes.iter().cloned().collect(),
            ..Default::default()
        };
        let pages = json!([{"id":2,"name":"Replacement","isDeletable":true}]);
        let get = |endpoint, value| MockRequest {
            method: reqwest::Method::GET,
            endpoint,
            body: None,
            result: Ok(value),
        };
        let mut client = Lcu::mocked([
            get("/lol-login/v1/session", json!({"summonerId":7})),
            get("/lol-perks/v1/pages", pages.clone()),
            get(
                "/lol-item-sets/v1/item-sets/7/sets",
                json!({"itemSets":[
                    {"uid":"a","title":"Replacement"},{"uid":"b","title":"Unchanged"}
                ]}),
            ),
            get("/lol-perks/v1/pages", pages),
        ]);
        crate::builds::run(&mut client, 1, &mut lists, Action::DeleteRunes([2].into())).unwrap();
        client.assert_mock_complete();
        assert!(lists.notice.contains("skipped"));
        view.retain_build_selection(&lists);
        assert_eq!(
            view.set_selection,
            [("b".into(), "Unchanged".into())].into()
        );
        let retry = Action::DeleteRunes(view.rune_selection.keys().copied().collect());
        assert_eq!(retry.deletion_counts(), (0, 0));
        assert_eq!(deletion_summary(&retry, &lists, &view.build_filter), None);
    }

    #[test]
    fn saved_champion_is_visible_before_opening_the_picker_or_receiving_the_catalog() {
        let options = [(22, "Ashe".to_owned())];
        assert_eq!(champion_preview(22, false, true, &[]), "Champion #22");
        assert_eq!(champion_preview(22, false, true, &options), "Ashe");
        assert_eq!(
            champion_preview(crate::champ_select::RANDOM_PICK, false, true, &[]),
            "Random"
        );
        assert_eq!(champion_preview(0, false, true, &[]), "Select champion");
        assert_eq!(champion_preview(0, true, true, &[]), "None");
    }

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
