//! Game controls share the same phase and worker as the desktop client.
//! Changing a panel changes presentation only.
use super::{
    Draft, Job, Lobby, Model, POSITIONS, RoomMode, View, automation_status, cancel,
    counter_controls, draft_controls, help, honor_controls, inline_slider, lobby_invites, palette,
    primary, report_review, right_align, section, status, swap_controls,
};
use imgui::{StyleColor, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Lobby,
    Draft,
    Postgame,
}

impl Panel {
    pub(super) fn for_phase(phase: &str) -> Self {
        match phase {
            "ChampSelect" => Self::Draft,
            "WaitingForStats" | "PreEndOfGame" | "EndOfGame" | "GameStart" | "InProgress"
            | "Reconnect" => Self::Postgame,
            _ => Self::Lobby,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Lobby => "Lobby & bots",
            Self::Draft => "Draft & Counter",
            Self::Postgame => "Postgame & reports",
        }
    }
}

fn phase_name(phase: &str) -> &str {
    match phase {
        "" => "Waiting for game state",
        "None" => "No active lobby",
        "ReadyCheck" => "Match found",
        "ChampSelect" => "Champion select",
        "Matchmaking" => "In queue",
        "GameStart" => "Starting game",
        "InProgress" => "In game",
        "EndOfGame" => "Postgame",
        "WaitingForStats" | "PreEndOfGame" => "Waiting for results",
        _ => phase,
    }
}

fn phase_actions(ui: &Ui, m: &Model, view: &mut View) -> Option<Job> {
    let phase = m.draft.phase.as_str();
    let mut job = None;
    ui.align_text_to_frame_padding();
    ui.text_colored(palette::ACCENT, phase_name(phase));
    match phase {
        "Lobby" | "Matchmaking" => {
            let lobby = phase == "Lobby";
            ui.same_line_with_spacing(0., 15.);
            if primary(ui, if lobby { "Start queue" } else { "Stop queue" }) {
                job = Some(Job::Game(Lobby::Search(lobby)));
            }
            ui.same_line();
            if ui.button("Close room") {
                job = Some(Job::Game(Lobby::Close));
            }
            help(ui, "Close the current lobby and leave its queue.");
        }
        "ReadyCheck" => {
            ui.same_line_with_spacing(0., 15.);
            if primary(ui, "Accept match") {
                job = Some(Job::Game(Lobby::Ready(true)));
            }
            ui.same_line();
            if ui.button("Decline match") {
                job = Some(Job::Game(Lobby::Ready(false)));
            }
        }
        "ChampSelect" => {
            ui.same_line_with_spacing(0., 15.);
            if ui.button("Dodge...") {
                view.dodge_pending = Some((m.generation, m.player.puuid.clone(), m.draft.game));
                ui.open_popup("Leave champion select?");
            }
            help(
                ui,
                "Leave this draft. The client may apply a queue penalty.",
            );
        }
        _ => {}
    }
    if let Some(_popup) = ui.begin_modal_popup("Leave champion select?") {
        let current = view
            .dodge_pending
            .as_ref()
            .is_some_and(|(generation, player, game)| {
                phase == "ChampSelect"
                    && *generation == m.generation
                    && *player == m.player.puuid
                    && *game == m.draft.game
            });
        ui.text("Dodging leaves the current draft and may incur a queue penalty.");
        ui.text("If the normal request fails, this may also close your custom lobby.");
        let confirm = ui.button("Leave draft");
        ui.same_line();
        if cancel(ui) || !current {
            view.dodge_pending = None;
            ui.close_current_popup();
        } else if confirm {
            view.dodge_pending = None;
            job = Some(Job::Draft(Draft::Dodge(m.draft.game)));
            ui.close_current_popup();
        }
    }
    ui.same_line();
    right_align(ui, 355.);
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
    help(
        ui,
        "Enables automatic ready-check responses after the selected delay. Watch for the client response below.",
    );
    job
}

fn responses(ui: &Ui, m: &Model, view: &View, loading: Option<&str>, error: &str) {
    let notice = if m.draft.lookup_roster().is_some() && !m.draft.scout_result.is_empty() {
        &m.draft.scout_result
    } else {
        &m.game.notice
    };
    if let Some(label) = loading {
        ui.text_colored(palette::PENDING, label);
    } else if !error.is_empty() {
        status(ui, error);
    } else if !notice.is_empty() {
        if notice.contains('\n') || ui.calc_text_size(notice)[0] > ui.content_region_avail()[0] {
            let mut text = notice.clone();
            let h = ui.text_line_height_with_spacing() * 4.;
            ui.input_text_multiline("##gameResult", &mut text, [-1., h])
                .read_only(true)
                .build();
        } else {
            status(ui, notice);
            if ui.is_item_clicked_with_button(imgui::MouseButton::Right) {
                ui.set_clipboard_text(notice);
            }
            if ui.is_item_hovered() {
                ui.tooltip_text("Right-click to copy the client response.");
            }
        }
    }
    automation_status(ui, &m.draft, &view.automation);
    status(ui, &view.honor_status);
    status(ui, &view.postgame_status);
}

fn choose_panel(ui: &Ui, model: &Model, view: &mut View) -> Panel {
    let suggested = Panel::for_phase(&model.draft.phase);
    let mut current = view.game_panel.unwrap_or(suggested);
    let width = (ui.content_region_avail()[0] - 2. * ui.clone_style().item_spacing[0]) / 3.;
    ui.spacing();
    for option in [Panel::Lobby, Panel::Draft, Panel::Postgame] {
        if option != Panel::Lobby {
            ui.same_line();
        }
        let active = current == option;
        let _bg = ui.push_style_color(
            StyleColor::Button,
            if active {
                [0.11, 0.32, 0.35, 1.]
            } else {
                palette::PANEL
            },
        );
        let _outline = active.then(|| ui.push_style_color(StyleColor::Border, palette::ACCENT));
        let count = model.reports.candidates.len();
        let label = if option == Panel::Postgame && count > 0 {
            format!("{}  ({count})###postgame", option.label())
        } else {
            option.label().to_owned()
        };
        if ui.button_with_size(label, [width, 28.]) {
            view.game_panel = Some(option);
            current = option;
        }
    }
    current
}

pub(super) fn game(
    ui: &Ui,
    m: &Model,
    view: &mut View,
    loading: Option<&str>,
    error: &str,
) -> Option<Job> {
    let mut job = {
        let _busy = ui.begin_disabled(loading.is_some());
        phase_actions(ui, m, view)
    };
    responses(ui, m, view, loading, error);
    let panel = choose_panel(ui, m, view);
    let _busy = ui.begin_disabled(loading.is_some());
    let selected = match panel {
        Panel::Lobby => lobby(ui, m, view, loading),
        Panel::Draft => draft(ui, m, view),
        Panel::Postgame => postgame(ui, m, view),
    };
    job = job.or(selected);
    if std::mem::take(&mut view.preview_report) {
        view.report_game = m.reports.game_id;
        ui.open_popup("Report review");
    }
    let report = report_review(ui, m, view, loading.is_some());
    job = report.or(job);
    ui.spacing();
    let builds = view.builds(ui, m, m.identified() && job.is_none() && loading.is_none());
    // Counter availability is a background read. A deliberate button press
    // must win this frame, leaving the read pending for the next one.
    if matches!(job, Some(Job::CounterPickable(..))) {
        builds.or(job)
    } else {
        job.or(builds)
    }
}

fn lobby(ui: &Ui, m: &Model, view: &mut View, loading: Option<&str>) -> Option<Job> {
    let mut job = None;
    section(ui, "Create a lobby");
    for (i, (name, id)) in [
        ("Quickplay", 490),
        ("Draft pick", 400),
        ("Solo/Duo", 420),
        ("Flex", 440),
        ("ARAM", 450),
        ("ARURF", 900),
        ("ARAM Mayhem", 0),
        ("Clash", 700),
    ]
    .into_iter()
    .enumerate()
    {
        let width = ui.calc_text_size(name)[0] + 16.;
        if i > 0
            && ui.item_rect_max()[0] + width + 8.
                < ui.cursor_screen_pos()[0] + ui.content_region_avail()[0]
        {
            ui.same_line();
        }
        if ui.button(name) {
            job = Some(Job::Game(Lobby::Create(id, view.prefs.roles)));
        }
    }
    let selected_mode = m.game.queues.iter().find(|q| q.0 == view.queue);
    ui.set_next_item_width(245.);
    if let Some(_combo) = ui.begin_combo(
        "##modes",
        selected_mode.map_or_else(
            || "Other game modes".to_owned(),
            |(id, name)| format!("{name} ({id})"),
        ),
    ) {
        if m.game.queues.is_empty() {
            if !view.modes_requested {
                view.modes_requested = true;
                job = Some(Job::Game(Lobby::Queues));
            }
            ui.text_disabled("Waiting for modes from the client.");
        }
        for (id, name) in &m.game.queues {
            if ui
                .selectable_config(format!("{name} ({id})"))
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
        if ui.button("Create lobby") {
            job = Some(Job::Game(Lobby::Create(view.queue, view.prefs.roles)));
        }
    }
    ui.same_line();
    if ui.button("Refresh modes") {
        job = Some(Job::Game(Lobby::Queues));
    }
    // Labels follow the existing persisted positions and wire codes.
    const ROLES: [&str; POSITIONS.len()] = [
        "No preference",
        "Top",
        "Jungle",
        "Mid",
        "Bottom",
        "Support",
        "Fill",
    ];
    ui.set_next_item_width(140.);
    let first = ui.combo_simple_string("Primary", &mut view.prefs.roles[0], &ROLES);
    ui.same_line();
    ui.set_next_item_width(140.);
    let second = ui.combo_simple_string("Secondary", &mut view.prefs.roles[1], &ROLES);
    if first || second {
        view.saves.record(view.prefs.save());
    }
    ui.same_line();
    if ui.button("Apply roles") {
        job = Some(Job::Game(Lobby::Roles(view.prefs.roles)));
    }
    help(
        ui,
        "Apply these roles to the current lobby. Supported modes also use them when creating a lobby.",
    );

    ui.columns(2, "##lobbyPanels", false);
    section(ui, "Private games");
    for (index, (label, mode)) in [
        ("Practice Tool", RoomMode::Practice),
        ("Custom Blind", RoomMode::Blind),
        ("Custom ARAM", RoomMode::Aram),
    ]
    .into_iter()
    .enumerate()
    {
        if index != 0 {
            ui.same_line();
        }
        if ui.button(label) {
            job = Some(Job::CreateRoom(mode));
        }
    }
    ui.spacing();
    ui.text_disabled("Load eligible bots in a private room.");
    if let Some(bot_job) = view.bot_selection.draw(ui, &m.game.bots, loading) {
        job = Some(bot_job);
    }
    ui.next_column();
    section(ui, "Invitations");
    if let Some(invite) = lobby_invites(ui, &m.game) {
        job = Some(invite);
    }
    ui.columns(1, "##lobbyPanelsEnd", false);
    job
}

fn draft(ui: &Ui, m: &Model, view: &mut View) -> Option<Job> {
    section(ui, "Champion select");
    let mut job = draft_controls(ui, &m.draft, view);
    if m.draft.phase == "ChampSelect" {
        if let Some(read) = counter_controls(ui, m, view, false) {
            job = job.or(Some(read));
        }
    } else {
        ui.text_disabled("Counter suggestions become available when an opponent locks in.");
    }
    ui.spacing();
    ui.columns(2, "##draftPanels", false);
    section(ui, "Swaps & teammates");
    let swap = swap_controls(ui, &m.draft, &mut view.ready.draft, &mut view.bench_status);
    ui.next_column();
    section(ui, "Team lookup");
    let roster = m.draft.lookup_roster();
    {
        let _disabled = ui.begin_disabled(roster.is_none());
        if ui.button("Scout team")
            && let Some(team) = roster
        {
            job = Some(Job::Scout(team.clone()));
        }
        help(
            ui,
            if roster.is_none() {
                "Team lookup needs an identified draft with explicitly visible players."
            } else {
                "Read the most played champions of visible teammates."
            },
        );
        if ui.button("Multi-search")
            && let Some(team) = roster
        {
            job = Some(Job::MultiSearch(view.prefs.multi_search, team.clone()));
        }
    }
    ui.same_line();
    ui.set_next_item_width(145.);
    if ui.combo_simple_string(
        "##searchSite",
        &mut view.prefs.multi_search,
        &crate::champ_select::SEARCH_SITES,
    ) {
        view.saves.record(view.prefs.save());
    }
    help(
        ui,
        "Send visible Riot IDs and the region to the selected site in your browser. The URL may stay in browser history.",
    );
    section(ui, "Champion select chat");
    let chat = &mut view.ready.draft;
    ui.set_next_item_width(-1.);
    ui.input_text("##instantMessage", &mut chat.message)
        .hint("Auto-message · leave blank to disable")
        .build();
    inline_slider(
        ui,
        "Delay##message",
        &mut chat.message_delay,
        0..=10000,
        150.,
        "%d ms",
    );
    ui.same_line();
    ui.set_next_item_width(44.);
    ui.input_scalar("Repeats", &mut chat.message_count).build();
    chat.message_count = chat.message_count.clamp(1, 10);
    {
        let _disabled = ui.begin_disabled(chat.message_count <= 1);
        inline_slider(
            ui,
            "Between messages",
            &mut chat.message_interval,
            0..=4000,
            150.,
            "%d ms",
        );
    }
    ui.columns(1, "##draftPanelsEnd", false);
    swap.or(job)
}

fn postgame(ui: &Ui, m: &Model, view: &mut View) -> Option<Job> {
    let mut job = None;
    section(ui, "Return to lobby");
    ui.checkbox("Auto lobby", &mut view.ready.auto_lobby);
    help(
        ui,
        "Wait for honor before returning automatically. If Auto honor is off, finish the ballot in the client.",
    );
    ui.same_line_with_spacing(0., 24.);
    if ui.button("Dismiss postgame stats") {
        job = Some(Job::Game(Lobby::Dismiss));
    }
    help(
        ui,
        "Ask the client to dismiss the end-of-game stats screen now.",
    );
    section(ui, "Honor");
    honor_controls(ui, &m.game, view);
    if view.ready.honor && m.game.honor_targets.is_empty() && view.ready.preferred.is_empty() {
        ui.text_disabled(
            "No preferred teammates selected. Eligibility depends on the client ballot.",
        );
    }
    section(ui, "Report review");
    ui.checkbox(
        "Review candidates after each match",
        &mut view.ready.report_review,
    );
    help(
        ui,
        "Shows possible cases for manual review. Only report behavior you witnessed.",
    );
    let count = m.reports.candidates.len();
    if count > 0 {
        ui.same_line();
        if ui.button(format!("Review players ({count})")) {
            view.report_selection.clear();
            view.report_game = m.reports.game_id;
            ui.open_popup("Report review");
        }
    } else if view.ready.report_review {
        ui.text_disabled("No candidates to review.");
    }
    ui.text_disabled("Reports require manual selection and submission.");
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_game_phase_surfaces_relevant_controls_without_changing_preferences() {
        let mut view = View::default();
        let saved = view.ready.saved();
        let mut before = crate::champ_select::Panel::default();
        for (phase, section) in [
            ("Lobby", Panel::Lobby),
            ("ChampSelect", Panel::Draft),
            ("EndOfGame", Panel::Postgame),
            ("Lobby", Panel::Lobby),
        ] {
            let mut after = before.clone();
            after.phase = phase.into();
            view.sync_draft(&before, &after);
            assert_eq!(
                view.game_panel.unwrap_or_else(|| Panel::for_phase(phase)),
                section
            );
            view.game_panel = Some(Panel::Postgame);
            assert!(view.ready.saved() == saved);
            before = after;
        }
    }
}
