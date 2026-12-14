//! The header, the launcher-update banner, the Apps toolbar and the footer.

use egui::accesskit::Role;
use egui::{RichText, Ui, UiBuilder};

use blindcraft_core::catalog;
use blindcraft_native::{log, paths};

use crate::a11y;
use crate::app::{FocusTarget, LauncherApp, Page, Screen};
use crate::settings::{Sort, View};
use crate::theme;

impl LauncherApp {
    pub(crate) fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            a11y::heading(ui, catalog::LAUNCHER_NAME, 1);
            ui.add_space(12.0);
            // The pages, as tabs.
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label("Pages"), |ui| {
                ui.horizontal(|ui| {
                    let mut pages = vec![(Page::Apps, "Apps"), (Page::Fonts, "Fonts")];
                    if self.settings.nightly {
                        pages.push((Page::Nightly, "Nightly"));
                    } else if self.page == Page::Nightly {
                        self.page = Page::Apps;
                    }
                    for (page, label) in pages {
                        let selected = self.page == page && self.screen == Screen::Catalog;
                        if a11y::tab(ui, label, selected).clicked() && !selected {
                            self.page = page;
                            self.screen = Screen::Catalog;
                            self.set_status(format!("{label} page."));
                        }
                    }
                });
            });
        });
        ui.horizontal_wrapped(|ui| {
            if self.page == Page::Apps {
                let hint = "Search apps";
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(hint)
                        .desired_width(260.0)
                        .min_size(egui::vec2(160.0, theme::TARGET)),
                );
                a11y::name(ui, &response, hint);
                a11y::focus_ring(ui, &response);
                if response.changed() {
                    self.search_changed = Some(std::time::Instant::now());
                    self.screen = Screen::Catalog;
                }
                if !self.search.is_empty() && a11y::button(ui, "Clear search", "Shows every app again.").clicked() {
                    self.search.clear();
                    self.search_changed = Some(std::time::Instant::now());
                    response.request_focus();
                }
            }
            let unread = self.unread_announcements();
            let bell = if unread > 0 { format!("Announcements, {unread} unread") } else { "Announcements".to_string() };
            let r = a11y::button(ui, &bell, "News from the BlindCraft Team.");
            self.take_focus(&FocusTarget::Named("Announcements".into()), &r);
            if r.clicked() {
                self.dialog = Some(crate::app::Dialog::Announcements);
                self.dialog_opened = false;
            }
            let in_settings = matches!(self.screen, Screen::Settings(_));
            let r = a11y::button(ui, if in_settings { "Close settings" } else { "Settings" }, "");
            self.take_focus(&FocusTarget::Named("Settings".into()), &r);
            if r.clicked() {
                self.screen = if in_settings { Screen::Catalog } else { Screen::Settings(crate::settings_page::Section::General) };
                self.set_status(if in_settings { "Settings closed." } else { "Settings. General." });
            }
        });
        if let Some(release) = self.launcher_update.clone()
            && !self.launcher_update_dismissed
        {
            ui.add_space(6.0);
            self.launcher_banner(ui, &release);
        }
    }

    fn launcher_banner(&mut self, ui: &mut Ui, release: &blindcraft_core::Release) {
        let p = theme::palette(ui.ctx().theme());
        egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(2.0, p.focus))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                a11y::text(ui, RichText::new(format!("{} {} is available.", catalog::LAUNCHER_NAME, release.version_text())).strong());
                ui.horizontal_wrapped(|ui| {
                    if self.can_self_update() {
                        if a11y::button(ui, "Update and restart", "Downloads the new version, replaces this one and opens it again.").clicked() {
                            let ctx = ui.ctx().clone();
                            self.self_update(&ctx);
                        }
                    } else if a11y::button(ui, "Download", "Opens the new version's download page.").clicked() {
                        self.open_target(&release.page_url.clone());
                    }
                    if a11y::link(ui, "What's new").clicked() {
                        self.open_target(&release.page_url.clone());
                    }
                    if a11y::button(ui, "Dismiss", "Hides this until the next new version.").clicked() {
                        self.launcher_update_dismissed = true;
                        self.set_status("Launcher update hidden.");
                    }
                });
            });
    }

    pub(crate) fn toolbar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            // Sort.
            let sort = self.settings.sort;
            ui.label("Sort");
            let response = egui::ComboBox::from_id_salt("sort")
                .selected_text(sort.label())
                .show_ui(ui, |ui| {
                    for choice in Sort::ALL {
                        let r = ui.selectable_value(&mut self.settings.sort, choice, choice.label());
                        a11y::focus_ring(ui, &r);
                    }
                })
                .response;
            a11y::name(ui, &response, "Sort");
            a11y::focus_ring(ui, &response);
            if self.settings.sort != sort {
                self.save_settings();
                self.set_status(format!("Sorted by {}.", self.settings.sort.label().to_lowercase()));
            }
            // View.
            let view = self.settings.view;
            ui.add_space(8.0);
            ui.label("View");
            let response = egui::ComboBox::from_id_salt("view")
                .selected_text(view.label())
                .show_ui(ui, |ui| {
                    for choice in View::ALL {
                        let r = ui.selectable_value(&mut self.settings.view, choice, choice.label());
                        a11y::focus_ring(ui, &r);
                    }
                })
                .response;
            a11y::name(ui, &response, "View");
            a11y::focus_ring(ui, &response);
            if self.settings.view != view {
                self.save_settings();
                self.set_status(format!("View: {}.", self.settings.view.label().to_lowercase()));
            }
            // Hidden apps, while there are any.
            if !self.settings.hidden.is_empty() {
                let n = self.settings.hidden.len();
                let label = if self.settings.showing_hidden { format!("Show all apps ({n} hidden)") } else { format!("Hidden apps ({n})") };
                let r = a11y::toggle_button(ui, &label, self.settings.showing_hidden, "Shows the apps you hid, to unhide them.");
                if r.clicked() {
                    self.settings.showing_hidden = !self.settings.showing_hidden;
                    self.save_settings();
                    self.set_status(if self.settings.showing_hidden { "Showing hidden apps." } else { "Showing all apps." });
                }
            }
            // Update all, while updates are waiting.
            let updates = self.updates().len();
            if updates > 0 {
                let label = format!("Update all ({updates})");
                if a11y::button(ui, &label, "Updates every app with a newer version.").clicked() {
                    let ctx = ui.ctx().clone();
                    self.update_all(&ctx);
                }
            }
            let label = if self.checking { "Checking for updates…" } else { "Check for updates" };
            let r = ui.add_enabled_ui(!self.checking, |ui| a11y::button(ui, label, "Asks GitHub for the latest versions now.")).inner;
            self.take_focus(&FocusTarget::Named("Check for updates".into()), &r);
            if r.clicked() {
                let ctx = ui.ctx().clone();
                self.start_check(&ctx, false);
            }
        });
        if let Some(err) = self.catalog.list_error.clone() {
            a11y::error(ui, &format!("The live list of apps could not be read, so the built-in list is shown. {err}"));
        }
        ui.add_space(4.0);
    }

    pub(crate) fn footer(&mut self, ui: &mut Ui) {
        let now = chrono::Local::now().timestamp();
        let mut checked = if self.checking {
            "Checking for updates…".to_string()
        } else if let Some(at) = self.settings.last_check {
            format!("Checked {} · using GitHub", crate::app::ago_text(at, now))
        } else {
            "Not checked yet".to_string()
        };
        if let Some(until) = self.client.held_until() {
            checked.push_str(&format!(" · Next GitHub check at {}", until.format("%H:%M")));
        }
        a11y::secondary(ui, &checked);
        let status = self.status.clone();
        a11y::status(ui, &status);
        ui.horizontal_wrapped(|ui| {
            if a11y::link(ui, "BlindCraft Team on GitHub").clicked() {
                self.open_target(catalog::ORG_URL);
            }
            if a11y::link(ui, "Open the log folder").clicked() {
                let dir = paths::logs_dir().to_string_lossy().into_owned();
                log::line("footer: open log folder");
                self.open_target(&dir);
            }
        });
    }
}
