//! Local preferences and explicit, confirmed client maintenance.
use super::{Action, Job, Model, View, cancel, help, palette, section, status};
use imgui::{StyleColor, Ui, WindowFlags};

impl View {
    pub fn apply_install_on_close(&mut self) {
        if self.install_initialized && self.install_edit != self.prefs.install {
            // A close event may arrive before the text field loses focus.
            // Reject invalid edits without replacing the working preference.
            if let Err(reason) = self.prefs.set_install(&self.install_edit) {
                self.install_status = reason.into();
            }
        }
    }

    pub(super) fn capture_warning(&self, ui: &Ui) {
        if let Some(warning) = self.capture.warning() {
            ui.text_colored(palette::STATUS_ERROR, warning);
        }
    }

    fn capture_setting(&mut self, ui: &Ui) {
        let preference = self.prefs.stream_proof;
        let mut requested = preference;
        if ui.checkbox("Windows capture preference", &mut requested) {
            self.capture.pending = Some(requested);
        }
        if !preference && self.capture.may_need_removal() {
            ui.same_line();
            if ui.small_button("Request removal") {
                self.capture.pending = Some(false);
            }
        }
        {
            let color = if self.capture.warning().is_some() {
                palette::STATUS_ERROR
            } else {
                palette::STATUS
            };
            let _color = ui.push_style_color(StyleColor::Text, color);
            ui.text_wrapped(self.capture.status(preference));
        }
        ui.text_disabled(
            "Windows can exclude this window from supported captures. Recording is still possible.",
        );
    }

    pub fn capture_fixture(&mut self, ui: &Ui) {
        ui.window("Settings | Offline simulation")
            .position([0., 0.], imgui::Condition::Always)
            .size(ui.io().display_size, imgui::Condition::Always)
            .flags(WindowFlags::NO_SAVED_SETTINGS | WindowFlags::NO_MOVE | WindowFlags::NO_RESIZE)
            .build(|| {
                ui.text("Simulated Windows responses. No system setting or preferences file is changed.");
                ui.separator();
                self.capture_warning(ui);
                self.capture_setting(ui);
            });
    }

    pub(super) fn settings(
        &mut self,
        ui: &Ui,
        model: &Model,
        loading: Option<&str>,
    ) -> Option<Job> {
        if self.local_status != model.controls.notice {
            status(ui, &self.local_status);
        }
        section(ui, "General");
        if ui.checkbox("Auto-rename", &mut self.prefs.auto_rename) {
            self.saves.record(self.prefs.save());
        }
        help(ui, "Automatically renames the program on launch.");
        ui.same_line_with_spacing(0., 24.);
        if ui.checkbox("Launch client without admin", &mut self.prefs.no_admin) {
            self.saves.record(self.prefs.save());
        }
        ui.same_line_with_spacing(0., 24.);
        if ui.button("Reset window size") {
            self.reset_window = true;
        }
        ui.same_line();
        let [width, height] = ui.io().display_size;
        ui.text_disabled(format!("{width:.0} × {height:.0}"));

        section(ui, "Capture privacy");
        self.capture_setting(ui);

        section(ui, "League installation");
        self.installation(ui);
        if crate::lcu::selected_process() != 0 && ui.button("Use default client") {
            self.client_request = Some(0);
        }

        let mut action = self.backup(ui, model, loading);

        section(ui, "Client maintenance");
        ui.text_colored(
            palette::PENDING,
            "Both actions close the League and Riot clients. Finish your session first.",
        );
        {
            let _disabled = ui.begin_disabled(
                loading.is_some()
                    || self.install_edit != self.prefs.install
                    || !self.saves.error.is_empty(),
            );
            for (label, clean) in [("Clean logs...", true), ("Force close client...", false)] {
                if !clean {
                    ui.same_line();
                }
                if ui.button(label) {
                    match crate::windows_ops::Maintenance::prepare(clean, &self.install_edit) {
                        Ok(approved) => {
                            self.cleanup_pending = Some(approved);
                            ui.open_popup("Confirm client maintenance");
                        }
                        Err(message) => self.install_status = message,
                    }
                }
            }
        }
        if let Some(_modal) = ui.begin_modal_popup("Confirm client maintenance") {
            let clean = self.cleanup_pending.as_ref().is_some_and(|p| p.clean);
            ui.text(if clean {
                "Close both clients and clear logs, crashes and cached files?"
            } else {
                "Force close League and the adjacent Riot client?"
            });
            if let Some(approved) = &self.cleanup_pending {
                let _wrap = ui.push_text_wrap_pos_with_pos(490.);
                ui.text_wrapped(approved.target().to_string_lossy());
                if let Some(riot) = approved.riot() {
                    ui.text_wrapped(riot.to_string_lossy());
                }
                if clean {
                    ui.text_wrapped("This also clears local League and Riot client logs and cache for this Windows user.");
                }
            }
            let confirm = {
                let _disabled = ui.begin_disabled(loading.is_some());
                ui.button(if clean {
                    "Close and clean"
                } else {
                    "Force close"
                })
            };
            ui.same_line();
            if cancel(ui) || self.cleanup_pending.is_none() {
                self.cleanup_pending = None;
                ui.close_current_popup();
            } else if confirm {
                action = self
                    .cleanup_pending
                    .take()
                    .map(|approved| Job::Control(Action::Cleanup(approved)));
                ui.close_current_popup();
            }
        }
        section(ui, concat!("About F1tExt · v", env!("CARGO_PKG_VERSION")));
        ui.text_disabled("Original developer · omur    © 2026 F1tExt-rust contributors");
        ui.text_wrapped(
            "Independent software. Riot Games does not endorse F1tExt. The views here belong to \
             the contributors and do not represent Riot Games or its partners. Riot Games and its \
             properties are trademarks of Riot Games, Inc.",
        );
        ui.text_wrapped(
            "You can modify and redistribute F1tExt under GPL version 3. It comes without warranty. \
             See LICENSE for the terms and THIRD-PARTY-NOTICES.txt in the package for credits.",
        );
        action
    }

    pub(super) fn import_reminder(&mut self, ui: &Ui) {
        if self.check_import {
            {
                let _color = ui.push_style_color(StyleColor::Text, palette::PENDING);
                ui.text_wrapped(
                    "If the import was interrupted, check game settings and keybinds on the original account before retrying.",
                );
            }
            if ui.small_button("Dismiss reminder") {
                self.check_import = false;
            }
        }
    }

    pub(super) fn backup(&mut self, ui: &Ui, model: &Model, loading: Option<&str>) -> Option<Job> {
        section(ui, "In-game settings backup");
        if loading.is_none() {
            self.import_reminder(ui);
        }
        let mut action = None;
        let identified = model.connected && !model.player.puuid.is_empty();
        {
            let _disabled = ui.begin_disabled(!identified || loading.is_some());
            if ui.button("Export backup") {
                action = Some(Job::Control(Action::ExportSettings));
            }
            ui.same_line();
            if ui.button("Import backup...") {
                self.import_pending = Some((model.generation, model.player.puuid.clone()));
                ui.open_popup("Import settings");
            }
        }
        ui.same_line();
        ui.text_disabled(if identified {
            "Includes keybinds, HUD scale and other in-game options."
        } else {
            "Wait for player identity to export or restore a backup."
        });
        help(
            ui,
            "Export writes F1tExt/game_settings_backup.JSON. Import also accepts an older F1tRust backup when the shared backup is absent.",
        );
        if let Some(_modal) = ui.begin_modal_popup("Import settings") {
            let current = identified
                && self
                    .import_pending
                    .as_ref()
                    .is_some_and(|(generation, player)| {
                        *generation == model.generation && *player == model.player.puuid
                    });
            ui.text("Replace current game and input settings with the backup?");
            ui.text("League handles these separately. Check both afterward.");
            let import = {
                let _disabled = ui.begin_disabled(!current || loading.is_some());
                ui.button("Import backup")
            };
            ui.same_line();
            if cancel(ui) || !current {
                self.import_pending = None;
                ui.close_current_popup();
            } else if import {
                action = self.import_pending.take().map(|(generation, player)| {
                    Job::Control(Action::ImportSettings(generation, player))
                });
                ui.close_current_popup();
            }
        }
        action
    }

    fn installation(&mut self, ui: &Ui) {
        if !self.install_initialized {
            self.install_initialized = true;
            if self.prefs.install.is_empty()
                && let Some(path) = crate::lcu::detect_league_installation()
            {
                let _ = self.prefs.set_install(&path.to_string_lossy());
            }
            self.install_edit.clone_from(&self.prefs.install);
        }
        ui.set_next_item_width((ui.content_region_avail()[0] - 112.).max(160.));
        let entered = ui
            .input_text("##leaguePath", &mut self.install_edit)
            .hint("Folder containing LeagueClient.exe")
            .enter_returns_true(true)
            .build();
        if ui.is_item_edited() {
            self.install_status =
                "Editing folder. Press Enter or leave this field to apply.".into();
        }
        let mut save_path = entered || ui.is_item_deactivated_after_edit();
        ui.same_line();
        if ui.button("Auto-detect") {
            if let Some(path) = crate::lcu::detect_league_installation() {
                self.install_edit = path.to_string_lossy().into();
                save_path = true;
            } else {
                self.install_status =
                    "Could not find League. Enter its installation folder above.".into();
                save_path = false;
            }
        }
        if save_path {
            self.install_status = match self.prefs.set_install(&self.install_edit) {
                Ok(()) => {
                    self.install_edit.clone_from(&self.prefs.install);
                    self.saves.record(self.prefs.save());
                    if self.saves.error.is_empty() {
                        "Path saved. Restart F1tExt to reconnect.".into()
                    } else {
                        String::new()
                    }
                }
                Err(reason) => reason.into(),
            };
        }
        status(ui, &self.install_status);
    }
}
