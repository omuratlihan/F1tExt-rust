//! Client processes, convenience lookups and account tools.
use super::{Action, Job, Model, View, cancel, champion_distance, help, section, status};
use crate::misc::{Action as Misc, LOOT};
use imgui::Ui;

pub(super) struct Confirmation {
    generation: u64,
    player: String,
    command: Action,
    question: String,
}

fn client_label(clients: &[(u32, String)], active: u32) -> String {
    if active == 0 {
        return "Default client".into();
    }
    clients.iter().find(|(pid, _)| *pid == active).map_or_else(
        || format!("Selected client {active} unavailable"),
        |(pid, name)| format!("{pid} · {name}"),
    )
}

impl View {
    pub(super) fn misc(&mut self, ui: &Ui, model: &Model, loading: bool) -> Option<Job> {
        let mut action = None;
        let mut confirm = None;
        let width = ui.content_region_avail()[0];
        let active_client = crate::lcu::selected_process();
        status(ui, &self.local_status);
        section(ui, "League client");
        ui.set_next_item_width((width * 0.38).min(380.));
        if let Some(_combo) = ui.begin_combo(
            "##selectedProcess",
            client_label(&self.clients, active_client),
        ) {
            self.process_menu_open = true;
            if ui
                .selectable_config("Default client")
                .selected(active_client == 0)
                .build()
            {
                self.client_request = Some(0);
            }
            for (pid, name) in &self.clients {
                let _id = ui.push_id_usize(*pid as usize);
                if ui
                    .selectable_config(format!("{pid} · {name}"))
                    .selected(*pid == active_client)
                    .build()
                {
                    self.client_request = Some(*pid);
                }
            }
            if self.clients.is_empty() {
                ui.text_disabled("No individual clients listed.");
            }
        }
        help(
            ui,
            "Choose which running League client to use. Opening this list refreshes the available clients.",
        );
        // The process picker must remain usable while identity is pending.
        let _identity = ui.begin_disabled(!model.identified());
        ui.same_line();
        if ui.button("Show") {
            action = Some(Action::ShowClient);
        }
        ui.same_line();
        if ui.button("Hide") {
            action = Some(Action::HideClient);
        }
        ui.same_line();
        if ui.button("Restart UI...") {
            confirm = Some((
                Action::RestartUx,
                "Restart the League client interface?".into(),
            ));
        }
        ui.same_line();
        if ui.button("Close client...") {
            confirm = Some((
                Action::CloseClient,
                "Ask the current League client to quit?".into(),
            ));
        }

        if ui.button("Launch another client") && self.live {
            self.local_status = self
                .prefs
                .launch_another()
                .err()
                .unwrap_or_else(|| "Client launch requested".into());
        }
        ui.same_line();
        if ui.button("Launch legacy client...") {
            confirm = Some((
                Action::LaunchLegacy,
                "Close the current client and launch a separate legacy configuration?".into(),
            ));
        }
        ui.same_line();
        if ui.button("Reconnect to game") {
            action = Some(Action::Reconnect);
        }
        help(
            ui,
            "Rejoin a game in progress without restarting the client.",
        );

        section(ui, "Client performance & minimap");
        if ui.button("Enable low-spec mode") {
            action = Some(Action::ClientPerformance(false));
        }
        help(
            ui,
            "Back up the current client options, enable low-spec mode and disable motion effects and ability previews. Game graphics and the close-during-game preference are preserved.",
        );
        ui.same_line();
        if ui.button("Restore client settings") {
            action = Some(Action::ClientPerformance(true));
        }
        help(
            ui,
            "Restore only the options changed by low-spec mode for this account.",
        );
        ui.same_line();
        if ui.button("Read minimap scale") {
            self.minimap_requested = true;
            self.minimap_edit = model.controls.minimap.unwrap_or_default();
            action = Some(Action::ReadMinimap);
        }
        if self.minimap_read != model.controls.minimap {
            self.minimap_read = model.controls.minimap;
            self.minimap_edit = model.controls.minimap.unwrap_or_default();
        }
        if self.minimap_read.is_none() {
            ui.text_disabled(if self.minimap_requested {
                "Minimap scale unavailable. Choose Read minimap scale to retry."
            } else {
                "Waiting for the current minimap scale."
            });
        }
        {
            let _disabled = ui.begin_disabled(self.minimap_read.is_none());
            ui.set_next_item_width((ui.content_region_avail()[0] - 355.).max(145.));
            ui.slider_config("Minimap scale", 0.0, 10.5)
                .display_format("%.2f")
                .flags(imgui::SliderFlags::ALWAYS_CLAMP)
                .build(&mut self.minimap_edit);
            ui.same_line();
            ui.set_next_item_width(75.);
            ui.input_float("##minimapValue", &mut self.minimap_edit)
                .display_format("%.2f")
                .build();
            ui.same_line();
            if ui.button("Apply scale") {
                self.minimap_edit = (self.minimap_edit.clamp(0., 10.5) * 100.).round() / 100.;
                action = Some(Action::SetMinimap(self.minimap_edit));
            }
        }

        section(ui, "Champion ID");
        ui.set_next_item_width((width / 3.).floor());
        ui.input_text("##championNameToId", &mut self.champion_id_search)
            .hint("Enter a champion name")
            .build();
        let query = self.champion_id_search.trim().to_lowercase();
        ui.same_line();
        if query.is_empty() {
            ui.text_disabled("Find the closest name in the client catalog.");
        } else if let Some((id, name)) = model
            .draft
            .champions
            .iter()
            .min_by_key(|(_, name)| champion_distance(&query, &name.to_lowercase()))
        {
            ui.text(format!("Closest match · {name} · ID {id}"));
        } else {
            ui.text_disabled("Champion catalog unavailable.");
        }

        section(ui, "Friends");
        for (label, accept) in [
            ("Accept all friend requests", true),
            ("Delete all friend requests", false),
        ] {
            if !accept {
                ui.same_line();
            }
            if ui.button(format!("{label}...")) {
                confirm = Some((
                    Action::Misc(Misc::FriendRequests(accept)),
                    format!("{label}?"),
                ));
            }
        }
        ui.set_next_item_width((width / 3.).floor());
        let folder = model
            .controls
            .groups
            .iter()
            .find(|(id, _)| Some(*id) == self.friend_group);
        let folder_label = folder.map_or("Choose a folder", |(_, name)| name.as_str());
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
                if ui
                    .selectable_config(name)
                    .selected(Some(*id) == self.friend_group)
                    .build()
                {
                    self.friend_group = Some(*id);
                }
            }
            if model.controls.groups.is_empty() {
                ui.text_disabled("No folders loaded.");
            }
        } else if !loading {
            self.groups_requested = false;
        }
        ui.same_line();
        {
            let _disabled = ui.begin_disabled(folder.is_none());
            if ui.button("Remove friends in folder...")
                && let Some((id, name)) = folder
            {
                confirm = Some((
                    Action::Misc(Misc::RemoveGroup(*id, name.clone())),
                    format!("Remove every friend in folder '{name}'?"),
                ));
            }
        }
        section(ui, "Loot & purchases");
        ui.set_next_item_width(165.);
        ui.combo_simple_string("##lootType", &mut self.loot_kind, &LOOT.map(|kind| kind.0));
        ui.same_line();
        if ui.button("Disenchant type...") {
            confirm = Some((
                Action::Misc(Misc::Disenchant(self.loot_kind)),
                format!(
                    "Disenchant all {}? This cannot be undone.",
                    LOOT[self.loot_kind].0
                ),
            ));
        }
        ui.same_line();
        if ui.button("Refund first listed...") {
            confirm = Some((
                Action::Misc(Misc::Refund(model.player.puuid.clone())),
                "Request a refund for the first purchase the store returns? The item and order \
                 are unknown until after confirmation. Cancel if you need to choose a specific purchase."
                    .into(),
            ));
        }
        ui.same_line();
        if ui.button("Claim event rewards") {
            action = Some(Action::Misc(Misc::ClaimEvents));
        }
        help(
            ui,
            "Request pending event rewards and check how many missions are still open.",
        );
        section(ui, "Account");
        ui.set_next_item_width((width * 0.27).floor());
        ui.input_text("##newName", &mut self.new_name)
            .hint("New game name")
            .build();
        ui.same_line();
        ui.text("#");
        ui.same_line();
        ui.set_next_item_width(105.);
        ui.input_text("##newTag", &mut self.new_tag)
            .hint("Tag")
            .build();
        ui.same_line();
        {
            let _disabled = ui
                .begin_disabled(self.new_name.trim().is_empty() || self.new_tag.trim().is_empty());
            if ui.button("Change Riot ID...") {
                confirm = Some((
                    Action::Misc(Misc::RiotId(self.new_name.clone(), self.new_tag.clone())),
                    format!(
                        "Change the connected account's Riot ID to {}#{}?",
                        self.new_name.trim(),
                        self.new_tag.trim()
                    ),
                ));
            }
        }
        ui.same_line();
        if ui.button("Account email help...") {
            ui.open_popup("Account email help");
        }
        ui.modal_popup("Account email help", || {
            ui.text("Use your Riot account settings or contact Riot Support about your email.");
            ui.text_disabled("F1tExt does not retrieve your email or sign in for you.");
            if ui.button("Open Riot Support") && self.live {
                let support = "https://auth.riotgames.com/authorize?redirect_uri=https://login.playersupport.riotgames.com/login_callback&client_id=player-support-zendesk&ui_locales=en-us%20en-us&response_type=code&scope=openid%20email";
                self.local_status = reqwest::Url::parse(support)
                    .map_err(|_| "Invalid Riot Support address".to_owned())
                    .and_then(|url| crate::windows_ops::open_url(&url))
                    .err()
                    .unwrap_or_default();
                ui.close_current_popup();
            }
            ui.same_line();
            if cancel(ui) {
                ui.close_current_popup();
            }
        });
        if let Some((command, question)) = confirm
            && model.identified()
        {
            self.misc_pending = Some(Confirmation {
                generation: model.generation,
                player: model.player.puuid.clone(),
                command,
                question,
            });
            ui.open_popup("Confirm client action");
        }
        if let Some(_modal) = ui.begin_modal_popup("Confirm client action") {
            if let Some(pending) = self.misc_pending.as_ref().filter(|p| {
                model.identified()
                    && p.generation == model.generation
                    && p.player == model.player.puuid
            }) {
                ui.text_disabled("Connected account");
                ui.same_line();
                ui.text(&model.player.name);
                {
                    let _wrap = ui.push_text_wrap_pos_with_pos(480.);
                    ui.text_wrapped(&pending.question);
                }
                let confirm = ui.button("Confirm");
                ui.same_line();
                if cancel(ui) {
                    self.misc_pending = None;
                    ui.close_current_popup();
                } else if confirm {
                    action = self.misc_pending.take().map(|p| p.command);
                    ui.close_current_popup();
                }
            } else {
                self.misc_pending = None;
                ui.close_current_popup();
            }
        }
        if !model.controls.misc_details.is_empty()
            && model.controls.misc_details != model.controls.misc_notice
        {
            section(ui, "Client response");
            let mut details = model.controls.misc_details.clone();
            ui.input_text_multiline("##miscResult", &mut details, [-1., 155.])
                .read_only(true)
                .build();
        }
        action.map(Job::Control)
    }
}

#[test]
fn missing_selected_client_is_never_labeled_as_another_process() {
    let clients = [(4, "Fixture".into())];
    assert_eq!(client_label(&clients, 0), "Default client");
    assert!(client_label(&clients, 4).contains("Fixture"));
    assert!(client_label(&clients, 5).contains("unavailable"));
    assert!(!client_label(&clients, 5).contains("Fixture"));
}
