//! The catalog: which apps show and in what order, the card grid, the table, each app's actions
//! and its "More actions" menu.
//!
//! For a screen reader the grid is a list of apps (one list item per card) and the table is a
//! real table with column headers; both read in the order they're drawn.

use egui::accesskit::Role;
use egui::{RichText, Ui, UiBuilder};

use blindcraft_core::release::human_size;
use blindcraft_native::github::AppRelease;

use crate::a11y;
use crate::app::{FocusTarget, Job, LauncherApp, Screen, Status};
use crate::settings::{Sort, View};
use crate::theme;

/// Where an app's actions are drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Card,
    Row,
    Details,
}

impl LauncherApp {
    /// The ids of the apps the catalog shows, in order: pinned apps first (in their own order),
    /// then the rest in the chosen order, after the search and the hidden filter.
    pub(crate) fn visible_ids(&self) -> Vec<String> {
        let needle = self.search.trim().to_lowercase();
        let mut rest: Vec<&AppRelease> = self
            .catalog
            .apps
            .iter()
            .filter(|e| self.settings.hidden.contains(&e.app.id) == self.settings.showing_hidden)
            .filter(|e| {
                needle.is_empty()
                    || e.app.name.to_lowercase().contains(&needle)
                    || e.app.description.to_lowercase().contains(&needle)
                    || e.app.id.contains(&needle)
            })
            .collect();
        let installed = |e: &AppRelease| self.installed.contains_key(&e.app.id);
        let released = |e: &AppRelease| e.release.as_ref().map(|r| r.published_at.clone()).unwrap_or_default();
        let launches = |e: &AppRelease| self.settings.launches.get(&e.app.id).copied().unwrap_or(0);
        let by_name = |a: &&AppRelease, b: &&AppRelease| a.app.name.to_lowercase().cmp(&b.app.name.to_lowercase());
        match self.settings.sort {
            Sort::NameAsc => rest.sort_by(by_name),
            Sort::NameDesc => rest.sort_by(|a, b| by_name(b, a)),
            Sort::RecentlyUpdated => rest.sort_by(|a, b| released(b).cmp(&released(a)).then(by_name(a, b))),
            Sort::FrequentlyUsed => rest.sort_by(|a, b| launches(b).cmp(&launches(a)).then(by_name(a, b))),
            Sort::Installed => rest.sort_by(|a, b| installed(b).cmp(&installed(a)).then(by_name(a, b))),
            Sort::NotInstalled => rest.sort_by(|a, b| installed(a).cmp(&installed(b)).then(by_name(a, b))),
            Sort::Custom => {
                let rank = |e: &AppRelease| self.settings.custom_order.iter().position(|c| *c == e.app.id).unwrap_or(usize::MAX);
                rest.sort_by(|a, b| rank(a).cmp(&rank(b)).then(by_name(a, b)));
            }
        }
        let mut out: Vec<String> = Vec::new();
        if !self.settings.showing_hidden {
            for id in &self.settings.pinned {
                if rest.iter().any(|e| e.app.id == *id) {
                    out.push(id.clone());
                }
            }
        }
        for e in rest {
            if !out.contains(&e.app.id) {
                out.push(e.app.id.clone());
            }
        }
        out
    }

    pub(crate) fn catalog_view(&mut self, ui: &mut Ui) {
        let ids = self.visible_ids();
        if ids.is_empty() {
            let text = if self.checking && self.catalog.apps.is_empty() {
                "Looking for BlindCraft apps on GitHub…".to_string()
            } else if !self.search.trim().is_empty() {
                format!("No apps match “{}”. Clear the search to see every app.", self.search.trim())
            } else if self.settings.showing_hidden {
                "No apps are hidden.".to_string()
            } else {
                "No BlindCraft apps were found. Use Check for updates to try again.".to_string()
            };
            a11y::text(ui, text);
            return;
        }
        let pinned: Vec<String> = ids.iter().filter(|id| self.settings.is_pinned(id) && !self.settings.showing_hidden).cloned().collect();
        let rest: Vec<String> = ids.iter().filter(|id| !pinned.contains(id)).cloned().collect();
        // A table needs room for its columns; in a narrow window the cards stack instead.
        let table = self.settings.view == View::Table && ui.available_width() >= 640.0;
        if !pinned.is_empty() {
            a11y::heading(ui, "Pinned", 2);
            self.group(ui, &pinned, table, "Pinned apps");
            ui.add_space(10.0);
            a11y::heading(ui, if self.settings.showing_hidden { "Hidden apps" } else { "All apps" }, 2);
        } else {
            a11y::heading(ui, if self.settings.showing_hidden { "Hidden apps" } else { "All apps" }, 2);
        }
        if !rest.is_empty() {
            let name = if self.settings.showing_hidden { "Hidden apps" } else { "BlindCraft apps" };
            self.group(ui, &rest, table, name);
        }
    }

    fn group(&mut self, ui: &mut Ui, ids: &[String], table: bool, name: &str) {
        if table {
            self.table(ui, ids, name);
        } else {
            self.grid(ui, ids, name);
        }
    }

    // ---- cards ----

    fn grid(&mut self, ui: &mut Ui, ids: &[String], name: &str) {
        let card_w = match self.settings.view {
            View::Small => 250.0,
            View::Medium | View::Table => 320.0,
            View::Large => 420.0,
        };
        let gap = 12.0;
        let avail = ui.available_width();
        let columns = (((avail + gap) / (card_w + gap)).floor() as usize).max(1);
        let width = ((avail - gap * (columns as f32 - 1.0)) / columns as f32).max(200.0_f32.min(avail));
        let list_name = format!("{name}, {}", ids.len());
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::List).accessibility_label(list_name), |ui| {
            for row in ids.chunks(columns) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for id in row {
                        let Some(entry) = self.entry(id).cloned() else { continue };
                        ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(width);
                            ui.push_id(id, |ui| {
                                ui.scope_builder(
                                    UiBuilder::new().accessibility_role(Role::ListItem).accessibility_label(entry.app.name.clone()),
                                    |ui| self.card(ui, &entry),
                                );
                            });
                        });
                    }
                });
                ui.add_space(gap);
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, entry: &AppRelease) {
        let p = theme::palette(ui.ctx().theme());
        let id = entry.app.id.clone();
        egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.button_border))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let icon = match self.settings.view {
                    View::Small => 40.0,
                    View::Large => 72.0,
                    _ => 56.0,
                };
                ui.horizontal(|ui| {
                    self.app_icon(ui, entry, icon);
                    ui.vertical(|ui| {
                        a11y::heading(ui, &entry.app.name, 3);
                        a11y::secondary(ui, &format!("by {}", entry.app.publisher));
                    });
                });
                if !entry.app.description.is_empty() {
                    let lines = if self.settings.view == View::Small { 2 } else { 3 };
                    a11y::text_lines(ui, &entry.app.description, lines);
                }
                let line = self.version_line(entry);
                a11y::text(ui, &line);
                self.job_and_notes(ui, entry, Place::Card);
                self.actions(ui, entry, Place::Card);
                let r = a11y::link(ui, &format!("{} details", entry.app.name));
                self.take_focus(&FocusTarget::Details(id.clone()), &r);
                if r.clicked() {
                    self.open_details(&id);
                }
            });
    }

    /// The app's icon, beside its name. Decorative: the name next to it says what it is, so it
    /// has no node of its own for a screen reader.
    pub(crate) fn app_icon(&mut self, ui: &mut Ui, entry: &AppRelease, size: f32) {
        let Some(url) = entry.app.icon_url.clone() else {
            ui.add_space(0.0);
            return;
        };
        self.ensure_picture(ui.ctx(), &url);
        match self.pictures.get(&url) {
            Some(crate::details::PictureState::Ready(texture)) => {
                let r = ui.add(egui::Image::new((texture.id(), egui::vec2(size, size))).corner_radius(egui::CornerRadius::same((size * 0.2) as u8)));
                ui.ctx().accesskit_node_builder(r.id, |node| node.set_hidden());
            }
            _ => {
                ui.allocate_space(egui::vec2(size, size));
            }
        }
    }

    pub(crate) fn open_details(&mut self, id: &str) {
        self.screen = Screen::Details { id: id.to_string(), tab: crate::details::Tab::Overview };
        self.focus = Some(FocusTarget::Named("details-top".into()));
        self.set_status(format!("{} details. Overview.", self.app_name(id)));
    }

    // ---- table ----

    fn table(&mut self, ui: &mut Ui, ids: &[String], name: &str) {
        let avail = ui.available_width();
        // App, Description, Publisher, Version, Actions.
        let widths = [avail * 0.17, avail * 0.27, avail * 0.12, avail * 0.16, avail * 0.28];
        let table_name = format!("{name}, {} rows", ids.len());
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::Table).accessibility_label(table_name), |ui| {
            // Header row: the App and Version headers sort the table.
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::Row), |ui| {
                ui.horizontal(|ui| {
                    let headers = ["App", "Description", "Publisher", "Version", "Actions"];
                    for (i, header) in headers.iter().enumerate() {
                        ui.allocate_ui_with_layout(egui::vec2(widths[i], theme::TARGET), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_width(widths[i] - 8.0);
                            ui.scope_builder(UiBuilder::new().accessibility_role(Role::ColumnHeader).accessibility_label(*header), |ui| {
                                match *header {
                                    "App" => self.sort_header(ui, "App", Sort::NameAsc, Sort::NameDesc),
                                    "Version" => self.sort_header(ui, "Version", Sort::RecentlyUpdated, Sort::RecentlyUpdated),
                                    _ => {
                                        ui.label(RichText::new(*header).strong());
                                    }
                                }
                            });
                        });
                    }
                });
            });
            ui.separator();
            for id in ids {
                let Some(entry) = self.entry(id).cloned() else { continue };
                ui.push_id(id, |ui| {
                    ui.scope_builder(UiBuilder::new().accessibility_role(Role::Row).accessibility_label(entry.app.name.clone()), |ui| {
                        ui.horizontal_top(|ui| {
                            let cell = |ui: &mut Ui, i: usize, f: &mut dyn FnMut(&mut Ui)| {
                                ui.allocate_ui_with_layout(egui::vec2(widths[i], 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                    ui.set_width(widths[i] - 8.0);
                                    ui.scope_builder(UiBuilder::new().accessibility_role(Role::Cell), |ui| f(ui));
                                });
                            };
                            cell(ui, 0, &mut |ui| {
                                self.app_icon(ui, &entry, 32.0);
                                let r = a11y::link(ui, &entry.app.name);
                                a11y::describe(ui, &r, &format!("Opens the details of {}.", entry.app.name));
                                self.take_focus(&FocusTarget::Details(entry.app.id.clone()), &r);
                                if r.clicked() {
                                    self.open_details(&entry.app.id);
                                }
                            });
                            cell(ui, 1, &mut |ui| {
                                a11y::text(ui, &entry.app.description);
                            });
                            cell(ui, 2, &mut |ui| {
                                a11y::text(ui, &entry.app.publisher);
                            });
                            cell(ui, 3, &mut |ui| {
                                let line = self.version_line(&entry);
                                a11y::text(ui, &line);
                            });
                            cell(ui, 4, &mut |ui| {
                                self.job_and_notes(ui, &entry, Place::Row);
                                self.actions(ui, &entry, Place::Row);
                            });
                        });
                    });
                });
                ui.separator();
            }
        });
    }

    fn sort_header(&mut self, ui: &mut Ui, label: &str, first: Sort, second: Sort) {
        let active = self.settings.sort == first || self.settings.sort == second;
        let direction = match self.settings.sort {
            s if s == first && first != second => ", sorted A to Z",
            s if s == second && first != second => ", sorted Z to A",
            s if s == first => ", sorted newest first",
            _ => "",
        };
        let text = format!("{label}{}", if active { direction } else { "" });
        let r = a11y::button(ui, &text, &format!("Sorts the table by {}.", label.to_lowercase()));
        if r.clicked() {
            self.settings.sort = if self.settings.sort == first && first != second { second } else { first };
            self.save_settings();
            self.set_status(format!("Sorted by {}.", self.settings.sort.label().to_lowercase()));
        }
    }

    // ---- what's happening, and the buttons ----

    pub(crate) fn job_and_notes(&mut self, ui: &mut Ui, entry: &AppRelease, _place: Place) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let mut cancel = false;
        match self.jobs.get(&id) {
            Some(Job::Queued) => {
                a11y::text(ui, &format!("{name} is waiting for another download to finish."));
                let r = a11y::button(ui, &format!("Remove {name} from the queue"), "");
                self.take_focus(&FocusTarget::Cancel(id.clone()), &r);
                cancel = r.clicked();
            }
            Some(Job::Downloading { done, total, started, .. }) => {
                let (done, total, started) = (*done, *total, *started);
                let percent = if total > 0 { (done as f64 / total as f64 * 100.0).floor() } else { 0.0 };
                a11y::text(
                    ui,
                    &format!("Downloading {name}: {percent:.0} percent, {} of {} (started {}).", human_size(done), human_size(total), started.format("%H:%M")),
                );
                a11y::progress(ui, &format!("Downloading {name}"), if total > 0 { done as f32 / total as f32 } else { 0.0 });
                let mut pause = false;
                ui.horizontal_wrapped(|ui| {
                    pause = a11y::button(ui, &format!("Pause download of {name}"), "Keeps what's downloaded; Resume continues from there.").clicked();
                    let r = a11y::button(ui, &format!("Cancel download of {name}"), "");
                    self.take_focus(&FocusTarget::Cancel(id.clone()), &r);
                    cancel = r.clicked();
                });
                if pause {
                    self.pause(&id);
                }
            }
            Some(Job::Paused { done, total, .. }) => {
                let (done, total) = (*done, *total);
                a11y::text(ui, &format!("The download of {name} is paused at {} of {}.", human_size(done), human_size(total)));
                a11y::progress(ui, &format!("Download of {name}, paused"), if total > 0 { done as f32 / total as f32 } else { 0.0 });
                let (mut resume, mut discard) = (false, false);
                ui.horizontal_wrapped(|ui| {
                    let r = a11y::button(ui, &format!("Resume download of {name}"), "");
                    self.take_focus(&FocusTarget::Cancel(id.clone()), &r);
                    resume = r.clicked();
                    discard = a11y::button(ui, &format!("Discard download of {name}"), "Throws away what was downloaded.").clicked();
                });
                if resume {
                    let ctx = ui.ctx().clone();
                    self.resume(&ctx, &id);
                }
                if discard {
                    self.discard(&id);
                }
            }
            Some(Job::Installing { started }) => {
                a11y::text(ui, &format!("Installing {name} (started {}). This can take a minute.", started.format("%H:%M")));
            }
            Some(Job::Removing) => {
                a11y::text(ui, &format!("Removing {name}."));
            }
            None => {}
        }
        if cancel {
            self.cancel(&id);
        }
        if let Some((text, is_error)) = self.notes.get(&id).cloned() {
            if is_error {
                a11y::error(ui, &text);
            } else {
                a11y::text(ui, &text);
            }
        }
    }

    /// The main button (Install, Update, Open…), Open beside a waiting update, the pin toggle and
    /// the More actions menu.
    pub(crate) fn actions(&mut self, ui: &mut Ui, entry: &AppRelease, place: Place) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        if self.jobs.contains_key(&id) {
            return;
        }
        let status = self.status_of(entry);
        let ctx = ui.ctx().clone();
        let latest = entry.release.as_ref().map(|r| r.version_text()).unwrap_or_default();
        let installed_version = self.installed.get(&id).and_then(|r| r.version.clone());
        // An app held at a version it doesn't have yet installs that version.
        let held = self.settings.pinned_versions.get(&id).cloned().filter(|tag| {
            let want = blindcraft_core::Version::parse(tag);
            want.is_some() && installed_version.as_deref().and_then(blindcraft_core::Version::parse) != want
        });
        if held.is_some() {
            self.ensure_releases(&ctx, &id);
        }
        ui.horizontal_wrapped(|ui| {
            let primary = FocusTarget::Primary(id.clone());
            if let Some(tag) = &held {
                let version = blindcraft_core::Version::parse(tag).map_or_else(|| tag.clone(), |v| v.to_string());
                let r = a11y::primary_button(ui, &format!("Install {name} version {version}"), &format!("{name} is held at {version}."));
                self.take_focus(&primary, &r);
                if r.clicked() {
                    self.install(&ctx, &id);
                }
                if status.is_installed() && a11y::button(ui, &format!("Open {name}"), "").clicked() {
                    self.open_app(&id);
                }
            } else {
            match status {
                Status::Available => {
                    let size = self.choice(entry).map(|(a, info)| format!("{} ({})", info.kind, human_size(a.size))).unwrap_or_default();
                    let r = a11y::primary_button(ui, &format!("Install {name} {latest}"), &format!("Downloads the {size}, checks it and installs it."));
                    self.take_focus(&primary, &r);
                    if r.clicked() {
                        self.install(&ctx, &id);
                    }
                }
                Status::UpdateAvailable => {
                    let r = a11y::primary_button(ui, &format!("Update {name} to {latest}"), &self.version_line(entry));
                    self.take_focus(&primary, &r);
                    if r.clicked() {
                        self.install(&ctx, &id);
                    }
                    let open_label = match &installed_version {
                        Some(v) => format!("Open {name} {v}"),
                        None => format!("Open {name}"),
                    };
                    let about = format!("Opens {} without updating. {latest} stays available.", installed_version.clone().unwrap_or_default());
                    if a11y::button(ui, &open_label, &about).clicked() {
                        self.open_app(&id);
                    }
                }
                Status::UpToDate | Status::Installed => {
                    let r = a11y::primary_button(ui, &format!("Open {name}"), &self.version_line(entry));
                    self.take_focus(&primary, &r);
                    if r.clicked() {
                        self.open_app(&id);
                    }
                }
                Status::NotAvailable => {
                    let r = a11y::button(ui, &format!("Download {name}"), "Opens the release page, which lists every download.");
                    self.take_focus(&primary, &r);
                    if r.clicked() {
                        let url = entry.release.as_ref().map(|r| r.page_url.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| entry.app.releases_url());
                        self.open_target(&url);
                    }
                }
                Status::Checking | Status::Offline | Status::ComingSoon => {
                    ui.add_enabled_ui(false, |ui| a11y::button(ui, &format!("{name}: {}", status.words()), ""));
                }
            }
            }
            if place != Place::Details {
                let pinned = self.settings.is_pinned(&id);
                let label = if pinned { format!("Unpin {name}") } else { format!("Pin {name} to top") };
                if !self.settings.hidden.contains(&id) && a11y::toggle_button(ui, &label, pinned, "").clicked() {
                    self.toggle_pin(&id);
                }
            }
            self.more_menu(ui, entry, place);
        });
    }

    pub(crate) fn toggle_pin(&mut self, id: &str) {
        let name = self.app_name(id);
        if self.settings.is_pinned(id) {
            self.settings.unpin(id);
            self.set_status(format!("{name} unpinned."));
        } else {
            self.settings.pin(id);
            self.set_status(format!("{name} pinned to the top."));
        }
        self.save_settings();
    }

    fn toggle_hidden(&mut self, id: &str) {
        let name = self.app_name(id);
        if self.settings.hidden.contains(id) {
            self.settings.unhide(id);
            self.set_status(format!("{name} is shown again."));
        } else {
            self.settings.hide(id);
            self.set_status(format!("{name} is hidden. Hidden apps are listed with the Hidden apps button."));
        }
        self.save_settings();
    }

    /// The "More actions for <app>" menu: everything that isn't the main button.
    fn more_menu(&mut self, ui: &mut Ui, entry: &AppRelease, place: Place) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let button = a11y::button(ui, "More…", "");
        a11y::name(ui, &button, &format!("More actions for {name}"));
        self.take_focus(&FocusTarget::Menu(id.clone()), &button);
        let status = self.status_of(entry);
        let ctx = ui.ctx().clone();
        let popup_id = ui.make_persistent_id(("more-menu", &id));
        let was_open = egui::Popup::is_id_open(&ctx, popup_id);
        let mut chosen: Option<MenuAction> = None;
        egui::Popup::menu(&button).id(popup_id).show(|ui| {
            ui.set_min_width(220.0);
            a11y::region(ui, Role::Menu, &format!("More actions for {name}"));
            let mut item = |ui: &mut Ui, label: &str, action: MenuAction| {
                let r = a11y::menu_item(ui, label);
                if !was_open && chosen.is_none() && matches!(action, MenuAction::First(_)) {
                    r.request_focus();
                }
                if r.clicked() {
                    chosen = Some(action.inner());
                }
            };
            let mut first = true;
            let mut add = |ui: &mut Ui, label: &str, action: MenuAction| {
                let action = if first { MenuAction::First(Box::new(action)) } else { action };
                first = false;
                item(ui, label, action);
            };
            if status.is_installed() {
                add(ui, &format!("Open {name}"), MenuAction::Open);
            }
            if place != Place::Details {
                add(ui, "Details", MenuAction::Details);
            }
            if entry.release.is_some() {
                add(ui, "Release notes", MenuAction::Notes);
            }
            if !id.ends_with(crate::app::NIGHTLY_SUFFIX) {
                add(ui, "Choose version…", MenuAction::Versions);
                if let Some(tag) = self.settings.pinned_versions.get(&id) {
                    add(ui, &format!("Follow the latest release (held at {tag})"), MenuAction::Unhold);
                }
            }
            if self.settings.is_pinned(&id) {
                add(ui, "Unpin", MenuAction::Pin);
                if self.settings.pinned.first() != Some(&id) {
                    add(ui, "Move up", MenuAction::MovePinned(-1));
                }
                if self.settings.pinned.last() != Some(&id) {
                    add(ui, "Move down", MenuAction::MovePinned(1));
                }
            } else if !self.settings.hidden.contains(&id) {
                add(ui, "Pin to top", MenuAction::Pin);
                if self.settings.sort == Sort::Custom {
                    add(ui, "Move earlier", MenuAction::MoveCustom(-1));
                    add(ui, "Move later", MenuAction::MoveCustom(1));
                }
            }
            if status.is_installed() && self.choice(entry).is_some() {
                add(ui, "Download again and reinstall", MenuAction::Reinstall);
            }
            if status.is_installed() {
                add(ui, "Launch options…", MenuAction::LaunchOptions);
                if matches!(self.os, Some(blindcraft_core::Os::Linux | blindcraft_core::Os::Windows)) {
                    add(ui, "Add desktop shortcut", MenuAction::Shortcut);
                }
                add(ui, "Uninstall…", MenuAction::Uninstall);
            }
            ui.separator();
            add(ui, "GitHub repository", MenuAction::Url(entry.app.repo_url()));
            add(ui, "All releases", MenuAction::Url(entry.app.releases_url()));
            ui.separator();
            add(ui, if self.settings.hidden.contains(&id) { "Unhide app" } else { "Hide app" }, MenuAction::Hide);
        });
        let Some(action) = chosen else { return };
        egui::Popup::close_id(&ctx, popup_id);
        let dialog_before = self.dialog.clone();
        let screen_before = self.screen.clone();
        match action {
            MenuAction::Open => self.open_app(&id),
            MenuAction::Details => self.open_details(&id),
            MenuAction::Notes => {
                self.dialog = Some(crate::app::Dialog::ReleaseNotes(id.clone()));
                self.dialog_opened = false;
            }
            MenuAction::Pin => self.toggle_pin(&id),
            MenuAction::MovePinned(by) => {
                self.settings.move_pinned(&id, by);
                self.save_settings();
                self.set_status(format!("{name} moved {}.", if by < 0 { "up" } else { "down" }));
            }
            MenuAction::MoveCustom(by) => {
                let shown = self.visible_ids();
                self.settings.move_custom(&shown, &id, by);
                self.save_settings();
                self.set_status(format!("{name} moved {}.", if by < 0 { "earlier" } else { "later" }));
            }
            MenuAction::Reinstall => self.install(&ctx, &id),
            MenuAction::Uninstall => {
                self.dialog = Some(crate::app::Dialog::ConfirmUninstall(id.clone()));
                self.dialog_opened = false;
            }
            MenuAction::Url(url) => self.open_target(&url),
            MenuAction::Versions => {
                self.ensure_releases(&ctx, &id);
                self.dialog = Some(crate::app::Dialog::Versions(id.clone()));
                self.dialog_opened = false;
            }
            MenuAction::Unhold => {
                self.settings.pinned_versions.remove(&id);
                self.save_settings();
                self.set_status(format!("{name} follows the latest release again."));
            }
            MenuAction::LaunchOptions => {
                self.field_launch = self.settings.launch_options.get(&id).cloned().unwrap_or_default();
                self.dialog = Some(crate::app::Dialog::LaunchOptions(id.clone()));
                self.dialog_opened = false;
            }
            MenuAction::Shortcut => {
                if let Some(record) = self.installed.get(&id).cloned() {
                    match blindcraft_native::system::add_desktop_shortcut(&name, &entry.app.description, &record) {
                        Ok(path) => self.set_status(format!("Desktop shortcut made: {}", path.display())),
                        Err(e) => self.set_status(format!("The shortcut could not be made: {e}")),
                    }
                }
            }
            MenuAction::Hide => {
                self.toggle_hidden(&id);
                self.focus = Some(FocusTarget::Named("Check for updates".into()));
            }
            MenuAction::First(_) => {}
        }
        // Focus goes back to the menu button, unless the item opened a dialog (which gives focus
        // back when it closes) or another page (which takes focus itself), or removed the card.
        if self.dialog == dialog_before && self.screen == screen_before && self.focus.is_none() && self.entry(&id).is_some() {
            self.focus = Some(FocusTarget::Menu(id));
        }
    }
}

enum MenuAction {
    /// The menu's first item: focus moves to it when the menu opens.
    First(Box<MenuAction>),
    Open,
    Details,
    Notes,
    Pin,
    MovePinned(i32),
    MoveCustom(i32),
    Reinstall,
    Uninstall,
    Url(String),
    Hide,
    Versions,
    Unhold,
    LaunchOptions,
    Shortcut,
}

impl MenuAction {
    fn inner(self) -> Self {
        match self {
            Self::First(inner) => *inner,
            other => other,
        }
    }
}
