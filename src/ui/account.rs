//! Player lookup keeps the query, the displayed result and the target of an
//! account action distinct. Typing a new query never retargets a button.
use super::{
    Action, Job, Model, View, cancel, compact_label, help, palette, primary, section, stats, status,
};
use imgui::Ui;

pub(super) struct SocialConfirmation {
    owner: String,
    generation: u64,
    id: u64,
    name: String,
    puuid: String,
    action: stats::Social,
}

impl SocialConfirmation {
    fn for_result(model: &Model, action: stats::Social) -> Option<Self> {
        let (player, _) = model.inspected.as_ref()?;
        if !model.connected || model.player.puuid.is_empty() || player.name.is_empty() {
            return None;
        }
        match action {
            stats::Social::Friend
                if !player
                    .name
                    .rsplit_once('#')
                    .is_some_and(|(n, t)| !n.is_empty() && !t.is_empty()) =>
            {
                return None;
            }
            stats::Social::Block | stats::Social::Lobby if model.inspected_id == 0 => return None,
            _ => {}
        }
        Some(Self {
            owner: model.player.puuid.clone(),
            generation: model.generation,
            id: model.inspected_id,
            name: player.name.clone(),
            puuid: player.puuid.clone(),
            action,
        })
    }

    fn current(&self, model: &Model) -> bool {
        model.connected
            && self.generation == model.generation
            && self.owner == model.player.puuid
            && self.id == model.inspected_id
            && model
                .inspected
                .as_ref()
                .is_some_and(|(p, _)| p.name == self.name && p.puuid == self.puuid)
    }

    fn label(&self) -> &'static str {
        match self.action {
            stats::Social::Lobby => "Invite to lobby",
            stats::Social::Friend => "Send friend request",
            stats::Social::Block => "Block player",
        }
    }
}

fn show_value(ui: &Ui, label: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    let _id = ui.push_id(label);
    ui.align_text_to_frame_padding();
    ui.text_disabled(label);
    ui.same_line_with_pos(110.);
    if ui.small_button("Copy") {
        ui.set_clipboard_text(value);
    }
    ui.same_line();
    ui.text(compact_label(ui, value, ui.content_region_avail()[0]));
    if ui.is_item_hovered() {
        ui.tooltip_text(value);
    }
}

impl View {
    pub(super) fn players(
        &mut self,
        ui: &Ui,
        model: &Model,
        loading: Option<&str>,
        error: &str,
    ) -> Option<Job> {
        let mut action = None;
        if let Some(label) = loading {
            ui.text_colored(palette::PENDING, label);
        } else if !error.is_empty() {
            status(ui, error);
        } else if model.inspected_notice != "Lookup success." {
            status(ui, model.inspected_notice);
        }
        section(ui, "Find a player");
        {
            let _busy = ui.begin_disabled(loading.is_some() || !model.connected);
            ui.set_next_item_width(143.);
            self.lookup_dirty |= ui.combo_simple_string(
                "##lookupType",
                &mut self.lookup_type,
                &["Riot ID", "PUUID", "Summoner ID"],
            );
            ui.same_line();
            ui.set_next_item_width((ui.content_region_avail()[0] - 135.).max(180.));
            let entered = ui
                .input_text("##lookup", &mut self.prefs.player_name)
                .hint(
                    [
                        "Name#TAG or player name",
                        "Player PUUID",
                        "Numeric summoner ID",
                    ][self.lookup_type],
                )
                .enter_returns_true(true)
                .build();
            self.lookup_dirty |= ui.is_item_edited();
            if ui.is_item_deactivated_after_edit() {
                self.saves.record(self.prefs.save());
            }
            ui.same_line();
            let blank = self.prefs.player_name.trim().is_empty();
            {
                let _disabled = ui.begin_disabled(blank);
                if (primary(ui, "Search") || entered) && !blank {
                    action = Some(match self.lookup_type {
                        0 => Job::Inspect(Some(self.prefs.player_name.clone())),
                        mode => Job::InspectById(mode == 1, self.prefs.player_name.clone()),
                    });
                }
            }
            ui.same_line();
            if ui.button("Me") {
                action = Some(Job::Inspect(None));
            }
            help(ui, "Load your own profile from the connected client.");
        }
        if let Some((player, ranks)) = &model.inspected {
            section(
                ui,
                if self.lookup_dirty {
                    "Previous result"
                } else {
                    "Player details"
                },
            );
            if self.lookup_dirty {
                ui.text_colored(
                    palette::PENDING,
                    "Search again or choose Me before using the player actions.",
                );
            }
            show_value(ui, "Riot ID", &player.name);
            if model.inspected_id != 0 {
                show_value(ui, "Summoner ID", &model.inspected_id.to_string());
            }
            show_value(ui, "PUUID", &player.puuid);
            {
                let _disabled = ui.begin_disabled(loading.is_some() || self.lookup_dirty);
                {
                    let _rank = ui.begin_disabled(player.puuid.is_empty());
                    if primary(
                        ui,
                        if ranks.is_empty() {
                            "Load ranked"
                        } else {
                            "Refresh ranked"
                        },
                    ) {
                        action = Some(Job::InspectRank);
                    }
                }
                help(ui, "Reads ranked queues for this player. Requires a PUUID.");
                for (label, op) in [
                    ("Invite to lobby...", stats::Social::Lobby),
                    ("Add friend...", stats::Social::Friend),
                    ("Block player...", stats::Social::Block),
                ] {
                    ui.same_line();
                    let pending = SocialConfirmation::for_result(model, op);
                    let _disabled = ui.begin_disabled(pending.is_none());
                    if ui.button(label) {
                        self.social_pending = pending;
                        ui.open_popup("Confirm player action");
                    }
                }
            }
            if !ranks.is_empty() {
                ui.text_wrapped(ranks.join("\n"));
            }
            if !model.inspected_json.is_empty() {
                ui.spacing();
                if ui.collapsing_header("Raw profile data", imgui::TreeNodeFlags::empty()) {
                    if ui.button("Copy JSON") {
                        ui.set_clipboard_text(model.inspected_json.as_ref());
                    }
                    ui.same_line();
                    ui.text_disabled("Contains account identifiers. Keep this data private.");
                    let mut json = model.inspected_json.to_string();
                    ui.input_text_multiline("##infoResult", &mut json, [-1., 230.])
                        .read_only(true)
                        .build();
                }
            }
        } else if loading.is_none() {
            ui.text_disabled("Press Enter to search or choose Me to load your profile.");
            ui.spacing();
            section(ui, "Looking up a recent teammate?");
            ui.text_wrapped("In Stats, open a match and click a player name to copy it. Right-click to copy their PUUID instead.");
        }
        if let Some(_modal) = ui.begin_modal_popup("Confirm player action") {
            if let Some(pending) = self
                .social_pending
                .as_ref()
                .filter(|p| p.current(model) && !self.lookup_dirty)
            {
                ui.text("This sends a request from your connected account.");
                ui.text_colored(palette::ACCENT, &pending.name);
                if pending.id > 0 {
                    ui.text_disabled(format!("Summoner ID {}", pending.id));
                }
                let send = {
                    let _disabled = ui.begin_disabled(loading.is_some());
                    ui.button(pending.label())
                };
                ui.same_line();
                if cancel(ui) {
                    self.social_pending = None;
                    ui.close_current_popup();
                } else if send {
                    action = self.social_pending.take().map(|p| Job::Social(p.action));
                    ui.close_current_popup();
                }
            } else {
                self.social_pending = None;
                ui.close_current_popup();
            }
        }
        action
    }

    pub(super) fn profile(&mut self, ui: &Ui, model: &Model, loading: bool) -> Option<Job> {
        let mut action = None;
        section(ui, "Status & chat");
        ui.input_text_multiline(
            "##inputStatus",
            &mut self.profile_status,
            [-1., ui.text_line_height_with_spacing() * 3.],
        )
        .allow_tab_input(true)
        .build();
        if primary(ui, "Set status") {
            action = Some(Action::Status(self.profile_status.clone()));
        }
        help(
            ui,
            "Set your public status. Sending an empty message clears it.",
        );
        ui.same_line_with_spacing(0., 22.);
        ui.text_disabled("Set presence");
        for (label, value) in [
            ("Online", "online"),
            ("Mobile", "mobile"),
            ("Away", "away"),
            ("Offline", "offline"),
        ] {
            ui.same_line();
            if ui.button(label) {
                action = Some(Action::Availability(value));
            }
        }
        for (label, resume) in [("Disconnect chat", false), ("Reconnect chat", true)] {
            ui.same_line();
            if ui.button(label) {
                action = Some(Action::ChatConnection(resume));
            }
        }
        section(ui, "Friends list display");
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
        if ui.button("Set displayed rank") {
            action = Some(Action::RankDisplay(Some(self.display_rank)));
        }
        ui.same_line();
        if ui.button("Clear rank") {
            action = Some(Action::RankDisplay(None));
        }
        help(
            ui,
            "Requests a display change in the friends list. See Stats for ranked results.",
        );
        ui.next_column();
        if ui.button("Hide banner") {
            action = Some(Action::Banner);
        }
        help(ui, "Available when the previous season was unranked.");
        ui.columns(1, "##rankActionsEnd", false);
        section(ui, "Challenges");
        ui.align_text_to_frame_padding();
        ui.text("Badges");
        ui.same_line();
        if ui.button("Clear badges") {
            action = Some(Action::Badges(Badges::Clear));
        }
        ui.same_line();
        if ui.button("Copy first badge to all slots") {
            action = Some(Action::Badges(Badges::CopyFirst));
        }
        ui.same_line();
        ui.text_disabled("Repeat badge ID");
        for id in 0..=5 {
            ui.same_line();
            if ui.button(format!("{id}##badge")) {
                action = Some(Action::Badges(Badges::Repeat(id)));
            }
        }
        ui.align_text_to_frame_padding();
        ui.text("Points text");
        ui.same_line();
        ui.set_next_item_width(((ui.io().display_size[0] + 15.) / 3.).floor());
        ui.input_text("##challengePoints", &mut self.challenge_points)
            .build();
        ui.same_line();
        if ui.button("Set points text") {
            action = Some(Action::ChallengePoints(self.challenge_points.clone()));
        }
        ui.same_line();
        if ui.button("Set challenge rank") {
            action = Some(Action::ChallengeRank(self.display_rank[0]));
        }
        help(ui, "Uses the rank selected above.");
        section(ui, "Mastery, icons & background");
        ui.align_text_to_frame_padding();
        ui.text("Mastery score");
        ui.same_line_with_pos(112.);
        ui.set_next_item_width(190.);
        ui.input_int("##masteryScore", &mut self.mastery_score)
            .step(1)
            .step_fast(100)
            .build();
        ui.same_line();
        if ui.button("Set display score") {
            action = Some(Action::MasteryScore(self.mastery_score));
        }
        help(
            ui,
            "Shown when hovering over the profile in the friends list.",
        );
        ui.align_text_to_frame_padding();
        ui.text("Icon ID");
        ui.same_line_with_pos(112.);
        ui.set_next_item_width(190.);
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
        ui.align_text_to_frame_padding();
        ui.text("Background");
        ui.same_line_with_pos(112.);
        ui.set_next_item_width(-1.);
        ui.input_text("##backgroundSearch", &mut self.skin_search)
            .hint("Search a champion or skin to change the profile background")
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
                && model.identified()
                && !loading
                && (self.skins_requested != Some(model.generation) || retry)
            {
                self.skins_requested = Some(model.generation);
                action = Some(Action::LoadSkins);
            }
        } else {
            let filter = self.skin_search.trim().to_lowercase();
            let mut shown = false;
            for group in model.controls.skins.iter().filter(|g| !g.skins.is_empty()) {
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
                shown = true;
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
            if !shown {
                ui.text_disabled("No matching skins. Try another name.");
            }
        }
        action.map(Job::Control)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_actions_require_a_usable_target_and_expire_on_result_or_account_changes() {
        let mut model = crate::fixture();
        assert!(SocialConfirmation::for_result(&model, stats::Social::Block).is_none());
        model.inspected = Some((model.people[0].clone(), vec![]));
        assert!(SocialConfirmation::for_result(&model, stats::Social::Block).is_none());
        assert!(SocialConfirmation::for_result(&model, stats::Social::Lobby).is_none());
        model.inspected_id = 42;
        let action = SocialConfirmation::for_result(&model, stats::Social::Block).unwrap();
        assert!(action.current(&model));
        model.inspected_id = 43;
        assert!(!action.current(&model));
        model.inspected_id = 42;
        model.inspected = Some((model.people[1].clone(), vec![]));
        assert!(!action.current(&model));
        model.inspected = Some((model.people[0].clone(), vec![]));
        model.player.puuid = "new".into();
        assert!(!action.current(&model));
        model.player = crate::fixture().player;
        model.generation += 1;
        assert!(!action.current(&model));
    }
}
