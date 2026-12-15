//! The catalog: which apps show and in what order, the card grid, the table, each app's actions
//! and its "More actions" menu.
//!
//! For a screen reader the grid is a list of apps (one list item per card) and the table is a
//! real table with column headers; both read in the order they're drawn.

use egui::accesskit::Role;
use egui::Ui;

use blindcraft_core::release::human_size;
use blindcraft_native::github::AppRelease;

use crate::a11y;
use crate::app::{FocusTarget, Job, LauncherApp, Screen};
use crate::settings::{Sort, View};
use crate::theme;

/// Where an app's actions are drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Card,
    Row,
    Details,
}

/// Whether `app` is one of the BlindCraft Team's own (not a project listed in apps.md).
pub(crate) fn is_team_app(app: &blindcraft_core::App) -> bool {
    app.repo.split('/').next().is_some_and(|owner| owner.eq_ignore_ascii_case(blindcraft_core::catalog::GITHUB_OWNER))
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
            .filter(|e| match self.origin {
                crate::chrome::Origin::All => true,
                crate::chrome::Origin::Team => is_team_app(&e.app),
                crate::chrome::Origin::Community => !is_team_app(&e.app),
            })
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
        let t = theme::Tokens::get(ui.ctx());
        if !pinned.is_empty() {
            let r = crate::widgets::hud(ui, "Pinned", t.faint);
            ui.ctx().accesskit_node_builder(r.id, |node| {
                node.set_role(Role::Heading);
                node.set_level(2);
            });
            ui.add_space(12.0);
            self.group(ui, &pinned, table, "Pinned apps");
            if !rest.is_empty() {
                ui.add_space(28.0);
            }
        }
        if !rest.is_empty() {
            let name = if self.settings.showing_hidden { "Hidden apps" } else { "Apps" };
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

    pub(crate) fn open_details(&mut self, id: &str) {
        self.screen = Screen::Details { id: id.to_string(), tab: crate::details::Tab::Overview };
        self.focus = Some(FocusTarget::Named("details-top".into()));
        self.set_status(format!("{} details. Overview.", self.app_name(id)));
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
    pub(crate) fn more_menu(&mut self, ui: &mut Ui, entry: &AppRelease, place: Place, size: f32) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let button = crate::widgets::menu_square(ui, &name, size);
        self.take_focus(&FocusTarget::Menu(id.clone()), &button);
        let status = self.status_of(entry);
        let ctx = ui.ctx().clone();
        let popup_id = ui.make_persistent_id(("more-menu", &id));
        let was_open = egui::Popup::is_id_open(&ctx, popup_id);
        let mut chosen: Option<MenuAction> = None;
        crate::widgets::menu_popup_id(&button, popup_id, |ui| {
            a11y::region(ui, Role::Menu, &format!("More actions for {name}"));
            let mut item = |ui: &mut Ui, label: &str, action: MenuAction| {
                let danger = matches!(action, MenuAction::Uninstall);
                let r = crate::widgets::menu_item(ui, label, danger);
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
            crate::widgets::menu_separator(ui);
            add(ui, "GitHub repository", MenuAction::Url(entry.app.repo_url()));
            add(ui, "All releases", MenuAction::Url(entry.app.releases_url()));
            crate::widgets::menu_separator(ui);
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
