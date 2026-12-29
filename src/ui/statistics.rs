//! Stats reads are explicit. The worker owns admission, identity and completion.
use super::{
    Job, Model, SCROLL_TABLE, T, View, cells, counted, help, palette, primary, section, stats,
    status, table,
};
use crate::stats::presentation::{Snapshot, Status};
use imgui::{StyleColor, Ui};

fn result(ui: &Ui, win: bool) {
    ui.text_colored(
        if win { palette::WIN } else { palette::LOSS },
        if win { "Win" } else { "Loss" },
    );
}

fn short_number(value: u64) -> String {
    if value >= 1000 {
        format!("{:.1}k", value as f64 / 1000.)
    } else {
        value.to_string()
    }
}

// SORT_TRISTATE can return zero specs and a null Specs pointer. imgui 0.12
// builds a Rust slice even then, which violates from_raw_parts' contract.
pub(super) fn detail_sort(_table: &imgui::TableToken<'_>) -> Option<(usize, bool)> {
    use imgui::sys;
    // SAFETY: the sortable table is open and no other ImGui call intervenes.
    // ImGui owns these pointers until the table changes. Read one column
    // only when present, acknowledge the sort and return only copied values.
    unsafe {
        let specs = sys::igTableGetSortSpecs().as_mut()?;
        specs.SpecsDirty = false;
        if specs.SpecsCount <= 0 {
            return None;
        }
        let column = specs.Specs.as_ref()?;
        Some((
            usize::try_from(column.ColumnIndex).ok()?,
            column.SortDirection() as u32 == sys::ImGuiSortDirection_Descending,
        ))
    }
}

fn history_action(history: &Snapshot<'_>) -> (&'static str, bool) {
    let label = match history.history {
        Status::Failed => "Retry history",
        Status::Ready | Status::Empty => "Refresh history",
        Status::Loading => "Loading history...",
        Status::Unrequested | Status::NoContext => "Load last 20 matches",
    };
    let enabled = !matches!(history.history, Status::NoContext | Status::Loading)
        && history.detail != Status::Loading;
    (label, enabled)
}

fn history_toolbar(ui: &Ui, history: &Snapshot<'_>) -> Option<Job> {
    let (label, enabled) = history_action(history);
    let load = {
        let _disabled = ui.begin_disabled(!enabled);
        primary(ui, label)
    };
    help(
        ui,
        "Read up to 20 recent matches. Refreshing clears the selected match and its details.",
    );
    ui.same_line();
    let count = history.matches.len();
    match history.history {
        Status::NoContext => ui.text_disabled("Waiting for your League player identity."),
        Status::Unrequested => {
            ui.text_disabled("Load recent games to compare champions and inspect a match.")
        }
        Status::Failed => ui.text_colored(
            palette::STATUS_ERROR,
            if count == 0 {
                "History unavailable. Retry when the client is ready."
            } else {
                "Refresh failed. Previous results are still shown."
            },
        ),
        Status::Empty => ui.text_disabled("No matches returned for this player."),
        Status::Loading => ui.text_disabled("Waiting for the client to return recent games."),
        Status::Ready => {
            let wins = history.matches.iter().filter(|m| m.won).count();
            ui.text(counted(count, "game", "games"));
            ui.same_line();
            ui.text_colored(palette::WIN, counted(wins, "win", "wins"));
            ui.same_line();
            ui.text_colored(palette::LOSS, counted(count - wins, "loss", "losses"));
            ui.same_line_with_spacing(0., 16.);
            if let Some((row, _)) = selected_match(history) {
                ui.text_disabled(format!("Match #{row} selected"));
            } else {
                ui.text_disabled("Select a match for team stats.");
            }
        }
    }
    load.then_some(Job::History)
}

fn selected_match(history: &Snapshot<'_>) -> Option<(usize, u64)> {
    let id = history.selected?;
    history
        .matches
        .iter()
        .position(|row| row.id == id)
        .map(|i| (i + 1, id))
}

fn detail_retry(history: &Snapshot<'_>) -> Option<(usize, u64)> {
    selected_match(history)
        .filter(|_| history.detail == Status::Failed && history.history != Status::Loading)
}

impl View {
    // Use the same layout and job allowlist in the native and in-memory fixtures.
    pub fn offline_stats_page(
        &mut self,
        ui: &Ui,
        model: &Model,
        loading: Option<&str>,
        error: &str,
        history: bool,
    ) -> Option<Job> {
        ui.window("Offline Stats")
            .position([0., 0.], imgui::Condition::Always)
            .size(ui.io().display_size, imgui::Condition::Always)
            .build(|| {
                let action = if history {
                    "Load history or select a row"
                } else {
                    "Load ranked"
                };
                ui.text(format!(
                    "{} | {action}, then press Enter",
                    model.player.name
                ));
                self.stats_page(ui, model, loading, error)
            })
            .flatten()
            .filter(|job| {
                if history {
                    matches!(job, Job::History | Job::Detail(_))
                } else {
                    matches!(job, Job::Rank) && model.ranks.is_empty()
                }
            })
    }

    pub fn stats_page(
        &mut self,
        ui: &Ui,
        m: &Model,
        loading: Option<&str>,
        error: &str,
    ) -> Option<Job> {
        if let Some(label) = loading {
            ui.text_colored(palette::PENDING, label);
        }
        status(ui, error);
        let _disabled =
            ui.begin_disabled(loading.is_some() || !m.connected || m.player.puuid.is_empty());
        let mut job = None;
        let style = ui.clone_style();
        let width = ui.content_region_avail()[0];
        let line = ui.text_line_height() + style.cell_padding[1] * 2.;
        section(ui, "Account");
        ui.columns(3, "##account", false);
        ui.set_column_width(0, width * 0.34);
        ui.set_column_width(1, width * 0.28);
        if ui.button(if m.ranks.is_empty() {
            "Load ranked"
        } else {
            "Refresh ranked"
        }) {
            job = Some(Job::Rank);
        }
        help(ui, "Reads ranked stats from the connected client.");
        if !m.ranks.is_empty() {
            ui.text_wrapped(m.ranks.join("\n"));
        }
        ui.next_column();
        if ui.button("Restrictions") {
            job = Some(Job::Restrictions);
        }
        help(ui, "Reads chat restrictions, ban status and reform cards.");
        if !m.restrictions.is_empty() {
            ui.text_wrapped(m.restrictions.join("\n"));
        }
        ui.next_column();
        if ui.button(if !m.mastery_loaded {
            "Load mastery"
        } else {
            "Refresh mastery"
        }) {
            job = Some(Job::Mastery);
        }
        help(ui, "Reads mastery level, points and tokens per champion.");
        if m.mastery_loaded && m.mastery.is_empty() {
            ui.text_disabled("No mastery data for this player.");
        } else if !m.mastery.is_empty()
            && let Some(_table) =
                ui.begin_table_with_sizing("##mastery", 4, SCROLL_TABLE, [0., line * 6.], 0.)
        {
            ui.table_setup_scroll_freeze(0, 1);
            for header in ["Champion", "Level", "Points", "Tokens"] {
                ui.table_setup_column(header);
            }
            ui.table_headers_row();
            for (name, level, points, tokens) in &m.mastery {
                ui.table_next_row();
                ui.table_next_column();
                ui.text(name);
                cells(
                    ui,
                    &[level.to_string(), points.to_string(), tokens.to_string()],
                );
            }
        }
        ui.columns(1, "##account_end", false);
        section(ui, "Match history");
        let history = self.history.snapshot(m);
        job = history_toolbar(ui, &history).or(job);
        if !history.matches.is_empty() {
            let width = ui.content_region_avail()[0];
            let table_height = if history.game.is_some() {
                line * 5. + 2.
            } else {
                ui.text_line_height_with_spacing() * 9.
            };
            let summary = stats::summary(history.matches);
            let kda = |r: &stats::Summary| {
                format!(
                    "{:.1} / {:.1} / {:.1}",
                    r.kills as f64 / r.games as f64,
                    r.deaths as f64 / r.games as f64,
                    r.assists as f64 / r.games as f64
                )
            };
            let summary_headers = ["Champion", "G", "W/L", "Win %", "Avg KDA"];
            let history_headers = ["#", "Champion", "Result", "KDA", "Queue", "Time", "Date"];
            // Both tables retain horizontal scrolling for long localized names.
            let available = width - style.item_spacing[0];
            let summary_width = (available * 0.42).floor();
            let history_width = available - summary_width;
            if let Some(_table) = ui.begin_table_with_sizing(
                "##history",
                history_headers.len(),
                SCROLL_TABLE,
                [history_width, table_height],
                0.,
            ) {
                ui.table_setup_column_with(imgui::TableColumnSetup {
                    flags: imgui::TableColumnFlags::WIDTH_FIXED,
                    init_width_or_weight: ui.calc_text_size("20")[0].max(18.),
                    ..imgui::TableColumnSetup::new(history_headers[0])
                });
                for header in &history_headers[1..] {
                    ui.table_setup_column(header);
                }
                ui.table_setup_scroll_freeze(0, 1);
                ui.table_headers_row();
                for (i, row) in history.matches.iter().enumerate() {
                    ui.table_next_row();
                    ui.table_next_column();
                    let _id = ui.push_id(row.id.to_string());
                    let number_position = ui.cursor_pos();
                    let selected = history.selected == Some(row.id);
                    if ui
                        .selectable_config("##matchRow")
                        .selected(selected)
                        .flags(
                            imgui::SelectableFlags::SPAN_ALL_COLUMNS
                                | imgui::SelectableFlags::ALLOW_ITEM_OVERLAP,
                        )
                        .build()
                    {
                        job = Some(Job::Detail(row.id));
                    }
                    ui.set_cursor_pos(number_position);
                    ui.text((i + 1).to_string());
                    ui.table_next_column();
                    ui.text(&row.champion);
                    ui.table_next_column();
                    result(ui, row.won);
                    cells(
                        ui,
                        &[
                            format!("{}/{}/{}", row.kills, row.deaths, row.assists),
                            row.queue.clone(),
                            row.time.clone(),
                            row.date.clone(),
                        ],
                    );
                }
            }
            ui.same_line();
            table(
                ui,
                "##summary",
                &summary_headers,
                [summary_width, table_height],
                || {
                    for r in &summary {
                        ui.table_next_row();
                        cells(
                            ui,
                            &[
                                r.champion.clone(),
                                r.games.to_string(),
                                format!("{}/{}", r.wins, r.games - r.wins),
                            ],
                        );
                        ui.table_next_column();
                        let rate = r.wins * 100 / r.games;
                        let color = if rate >= 50 {
                            palette::WIN
                        } else {
                            palette::LOSS
                        };
                        ui.text_colored(color, format!("{rate}%"));
                        ui.table_next_column();
                        ui.text(kda(r));
                    }
                },
            );
        }
        if let Some((row, id)) = detail_retry(&history) {
            if ui.button("Retry match details") {
                job = Some(Job::Detail(id));
            }
            ui.same_line();
            ui.text_colored(
                palette::STATUS_ERROR,
                format!("Match #{row} unavailable. Retry or choose another match."),
            );
        } else if history.detail == Status::Loading {
            ui.text_colored(palette::PENDING, "Waiting for the selected match...");
        }
        if let Some((index, game, rows)) = history.game {
            section(
                ui,
                &format!("Match #{index} - {} on {}", game.queue, game.champion),
            );
            let friends = rows.iter().filter(|row| row.person.friend).count();
            ui.text_disabled(format!(
                "{}, {friends} on your friend list",
                counted(rows.len(), "player", "players")
            ));
            help(
                ui,
                "Click to copy a name or right-click to copy a PUUID. Paste either in Player search.",
            );
            let totals = |team| {
                rows.iter()
                    .filter(|p| p.team == team)
                    .fold((0, 0), |(kills, gold), p| (kills + p.kills, gold + p.gold))
            };
            let (blue_kills, blue_gold) = totals(100);
            let (red_kills, red_gold) = totals(200);
            ui.same_line_with_spacing(0., 20.);
            ui.text_colored(
                palette::BLUE_TEAM,
                format!("Blue {blue_kills} kills, {} gold", short_number(blue_gold)),
            );
            ui.same_line();
            ui.text_disabled("vs");
            ui.same_line();
            ui.text_colored(
                palette::RED_TEAM,
                format!("Red {red_kills} kills, {} gold", short_number(red_gold)),
            );
            let headers = [
                "Team", "Player", "Lane", "Champion", "KDA", "KP", "DMG", "CS", "Gold", "VS", "Lv",
                "Rank", "Res",
            ];
            let header_help = [
                None,
                None,
                None,
                None,
                Some("Kills / Deaths / Assists"),
                Some("Kill participation - share of the team's kills this player was in on"),
                Some("Damage dealt to champions"),
                Some("Creep score - minions and jungle camps"),
                Some("Gold earned"),
                Some("Vision score"),
                Some("Champion level at the end of the game"),
                None,
                Some("Result"),
            ];
            let scrollbar = if self.detail_scrollbar {
                style.scrollbar_size
            } else {
                0.
            };
            let height = (rows.len() + 1) as f32 * line + scrollbar + 2.;
            let flags = SCROLL_TABLE | T::SORTABLE | T::SORT_TRISTATE;
            if let Some(table) =
                ui.begin_table_with_sizing("##detail", headers.len(), flags, [0., height], 0.)
            {
                ui.table_setup_scroll_freeze(2, 1);
                for header in headers {
                    ui.table_setup_column(header);
                }
                ui.table_next_row_with_flags(imgui::TableRowFlags::HEADERS);
                for (column, (header, explanation)) in
                    headers.into_iter().zip(header_help).enumerate()
                {
                    if ui.table_set_column_index(column) {
                        ui.table_header(header);
                        if let Some(explanation) = explanation
                            && ui.is_item_hovered()
                        {
                            ui.tooltip_text(explanation);
                        }
                    }
                }
                self.detail_scrollbar = ui.scroll_max_x() > 0.;
                let mut order: Vec<_> = rows.iter().enumerate().collect();
                let participation = |p: &stats::Participant| {
                    let kills = match p.team {
                        100 => blue_kills,
                        200 => red_kills,
                        _ => 0,
                    };
                    (100 * (p.kills + p.assists))
                        .checked_div(kills)
                        .unwrap_or(0)
                };
                if let Some((column, descending)) = detail_sort(&table) {
                    order.sort_by(|(_, a), (_, b)| {
                        let comparison = match column {
                            0 => a.team.cmp(&b.team),
                            1 => a
                                .person
                                .name
                                .to_lowercase()
                                .cmp(&b.person.name.to_lowercase()),
                            2 => a.lane.cmp(b.lane),
                            3 => a.champion.cmp(&b.champion),
                            4 => a.kills.cmp(&b.kills),
                            5 => participation(a).cmp(&participation(b)),
                            6 => a.damage.cmp(&b.damage),
                            7 => a.cs.cmp(&b.cs),
                            8 => a.gold.cmp(&b.gold),
                            9 => a.vision.cmp(&b.vision),
                            10 => a.level.cmp(&b.level),
                            11 => a.match_rank(game).cmp(b.match_rank(game)),
                            12 => a.won.cmp(&b.won),
                            _ => std::cmp::Ordering::Equal,
                        };
                        if descending {
                            comparison.reverse()
                        } else {
                            comparison
                        }
                    });
                }
                for (index, p) in order {
                    let _row = ui.push_id_usize(index);
                    let (team, color) = match p.team {
                        100 => ("Blue", palette::BLUE_TEAM),
                        200 => ("Red", palette::RED_TEAM),
                        _ => ("-", palette::BLUE_TEAM),
                    };
                    ui.table_next_row();
                    ui.table_next_column();
                    if p.team == 100 || p.team == 200 {
                        ui.text_colored(color, team);
                    } else {
                        ui.text_disabled(team);
                    }
                    ui.table_next_column();
                    {
                        let color = if p.person.friend {
                            palette::FRIEND
                        } else {
                            color
                        };
                        let _color = ui.push_style_color(StyleColor::Text, color);
                        if ui.selectable(&p.person.name) {
                            ui.set_clipboard_text(&p.person.name);
                        }
                        if ui.is_item_clicked_with_button(imgui::MouseButton::Right)
                            && !p.person.puuid.is_empty()
                        {
                            ui.set_clipboard_text(&p.person.puuid);
                        }
                    }
                    if ui.is_item_hovered() {
                        let id = if p.person.puuid.is_empty() {
                            "(no puuid)"
                        } else {
                            &p.person.puuid
                        };
                        ui.tooltip_text(format!(
                            "{}\n{id}\n\nleft click: copy name\nright click: copy puuid",
                            p.person.name,
                        ));
                    }
                    ui.table_next_column();
                    ui.text_disabled(if p.lane.is_empty() { "-" } else { p.lane });
                    ui.table_next_column();
                    ui.text(&p.champion);
                    ui.table_next_column();
                    ui.text(&p.kda);
                    ui.table_next_column();
                    ui.text(format!("{}%", participation(p)));
                    ui.table_next_column();
                    ui.text(short_number(p.damage));
                    if ui.is_item_hovered() {
                        ui.tooltip_text(p.damage.to_string());
                    }
                    ui.table_next_column();
                    ui.text(p.cs.to_string());
                    if ui.is_item_hovered()
                        && let Some(rate) = game.cs_per_minute(p.cs)
                    {
                        ui.tooltip_text(format!("{rate:.1} per minute"));
                    }
                    ui.table_next_column();
                    ui.text(short_number(p.gold));
                    ui.table_next_column();
                    ui.text_disabled(p.vision.to_string());
                    ui.table_next_column();
                    ui.text_disabled(p.level.to_string());
                    ui.table_next_column();
                    ui.text_disabled(p.match_rank(game));
                    if ui.is_item_hovered() {
                        let (solo, flex) = p.rank_labels();
                        ui.tooltip_text(format!("Solo/Duo: {solo}\nFlex: {flex}"));
                    }
                    ui.table_next_column();
                    result(ui, p.won);
                }
            }
        } else {
            self.detail_scrollbar = false;
        }
        section(ui, "Recent players");
        if ui.button(if m.people.is_empty() {
            "Load players"
        } else {
            "Refresh players"
        }) {
            job = Some(Job::People);
        }
        ui.same_line();
        ui.set_next_item_width(160.);
        ui.input_text("##playerFilter", &mut self.filter)
            .hint("Filter by name")
            .build();
        help(
            ui,
            "Click a player to see which of your last 20 matches you played together.",
        );
        if m.people.is_empty() {
            ui.same_line();
            ui.text_disabled("Load recent players to look for shared games.");
        } else {
            ui.same_line();
            let friends = m.people.iter().filter(|p| p.friend).count();
            ui.text_disabled(format!(
                "{}, {friends} on your friend list",
                counted(m.people.len(), "player", "players")
            ));
            let height = line * 13. + 2.;
            let left = (ui.content_region_avail()[0] * 0.27).clamp(180., 240.);
            let filter = self.filter.to_lowercase();
            table(ui, "##players", &["Player"], [left, height], || {
                let mut found = false;
                for (i, p) in m
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.name.to_lowercase().contains(&filter))
                {
                    found = true;
                    ui.table_next_row();
                    ui.table_next_column();
                    let _color = p
                        .friend
                        .then(|| ui.push_style_color(StyleColor::Text, palette::FRIEND));
                    let selected =
                        !self.cleared && m.shared.as_ref().is_some_and(|v| v.0 == p.name);
                    if ui
                        .selectable_config(format!("{}##player{i}", p.name))
                        .disabled(history.matches.is_empty())
                        .selected(selected)
                        .build()
                    {
                        self.cleared = false;
                        job = Some(Job::Shared(p.clone()));
                    }
                }
                if !found {
                    ui.table_next_row();
                    ui.table_next_column();
                    ui.text_disabled(format!("No player matches \"{}\"", self.filter));
                }
            });
            ui.same_line();
            ui.child_window("##sharedPane")
                .size([0., height])
                .build(|| {
                    if let Some((name, rows, failed)) = m.shared.as_ref().filter(|_| !self.cleared)
                    {
                        ui.text_wrapped(format!("Matches with {name}"));
                        let wins = rows.iter().filter(|(_, m, _)| m.won).count();
                        let total = history.matches.len();
                        let games = counted(total, "match", "matches");
                        let summary = if total == 0 {
                            "Load the match history first".to_owned()
                        } else if rows.is_empty() && *failed == 0 {
                            format!("No shared games in your last {games}")
                        } else if rows.is_empty() {
                            format!("Not found in the last {games} ({failed} could not be read)")
                        } else {
                            let mut summary = format!(
                                "{} of your last {games} - {wins}W {}L",
                                rows.len(),
                                rows.len() - wins
                            );
                            if *failed > 0 {
                                summary.push_str(&format!(
                                    " ({} could not be read)",
                                    counted(*failed, "game", "games")
                                ));
                            }
                            summary
                        };
                        ui.text_wrapped(summary);
                        if !rows.is_empty() {
                            let h = (line * (rows.len() as f32 + 1.) + 2.).min(
                                (ui.content_region_avail()[1] - ui.frame_height_with_spacing())
                                    .max(line * 3.),
                            );
                            table(
                                ui,
                                "##shared",
                                &[
                                    "#",
                                    "Your champion",
                                    "Their champion",
                                    "Side",
                                    "Result",
                                    "Date",
                                ],
                                [0., h],
                                || {
                                    for (i, m, p) in rows {
                                        ui.table_next_row();
                                        cells(
                                            ui,
                                            &[
                                                i.to_string(),
                                                m.champion.clone(),
                                                p.champion.clone(),
                                            ],
                                        );
                                        ui.table_next_column();
                                        ui.text_disabled(if p.won == m.won {
                                            "with you"
                                        } else {
                                            "against"
                                        });
                                        ui.table_next_column();
                                        result(ui, m.won);
                                        ui.table_next_column();
                                        ui.text(&m.date);
                                    }
                                },
                            );
                        }
                        if ui.small_button("Clear") {
                            self.cleared = true;
                        }
                    } else {
                        ui.text_disabled(if history.matches.is_empty() {
                            "Load match history to find shared games."
                        } else {
                            "Select a player to see shared matches."
                        });
                    }
                });
        }
        job
    }
}
