//! Settings, laid out as ArtCraft Launcher's Settings (MIT OR Apache-2.0, see ATTRIBUTION.md):
//! the sections in a column at the left, the chosen section's cards of rows in the middle, and the
//! cards about it at the right (under the rows in a narrower window; the sections above them in a
//! narrow one).
//!
//! Accessibility changes from ArtCraft's look: a visible "Settings" heading beside the Done arrow,
//! so the page has a name and a heading to find it by (2.4.6); the sections are tabs in a tab list
//! and their content a tab panel.

use egui::accesskit::Role;
use egui::{RichText, Ui, UiBuilder, vec2};

use blindcraft_core::catalog;
use blindcraft_core::release::human_size;
use blindcraft_native::{paths, system};

use crate::a11y;
use crate::app::{FocusTarget, LauncherApp, Screen};
use crate::settings::{Channel, CheckEvery};
use crate::settings_parts::{
    context_card, disk_bar, divider, fact, folder, group_heading, location_row, note, open_button, picker, rows_card, setting_row, strong_line,
    switch_row,
};
use crate::theme::{self, Tokens};
use crate::widgets::{self, Cell, Kind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    General,
    Updates,
    Appearance,
    Storage,
    Fonts,
    Advanced,
}

impl Section {
    const ALL: [Self; 6] = [Self::General, Self::Updates, Self::Appearance, Self::Storage, Self::Fonts, Self::Advanced];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Updates => "Updates",
            Self::Appearance => "Appearance",
            Self::Storage => "Storage",
            Self::Fonts => "Fonts",
            Self::Advanced => "Advanced",
        }
    }
}

fn cell(label: &str) -> Cell<'_> {
    Cell { label, tip: "", count: None }
}

/// The program's own folder, for "Runtime & folders".
fn program_folder() -> String {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.display().to_string())).unwrap_or_else(|| "Unknown".into())
}

impl LauncherApp {
    pub(crate) fn settings_page(&mut self, ui: &mut Ui, section: Section) {
        let t = Tokens::get(ui.ctx());
        // The Done arrow and the page's heading.
        ui.horizontal(|ui| {
            let size = 36.0;
            let (rect, done) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
            if done.hovered() {
                ui.painter().rect_filled(rect, 0.0, t.hover);
            }
            if let Some(source) = crate::icons::glyph("arrow-right") {
                egui::Image::new(source)
                    .rotate(std::f32::consts::PI, vec2(0.5, 0.5))
                    .tint(t.ink)
                    .paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(18.0, 18.0)));
            }
            widgets::paint_focus(ui, &done, &t);
            done.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Done"));
            a11y::describe(ui, &done, "Closes Settings. Escape does the same.");
            let done = done.on_hover_text("Done (Esc)").on_hover_cursor(egui::CursorIcon::PointingHand);
            self.take_focus(&FocusTarget::Named("settings-done".into()), &done);
            ui.add_space(4.0);
            a11y::heading(ui, "Settings", 1);
            // Escape in a text field only leaves the field; it doesn't close Settings and lose what was typed.
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape)) && !crate::keys::escape_was_in_text_field(ui.ctx());
            // Escape while the Reset question is up answers it with Cancel, not by closing Settings.
            let reset_id = egui::Id::unique("settings-reset-asking");
            let asking_reset = ui.data(|d| d.get_temp::<bool>(reset_id)).unwrap_or(false);
            let escape = if escape && asking_reset {
                ui.data_mut(|d| d.insert_temp(reset_id, false));
                self.focus = Some(FocusTarget::Named("settings-reset".into()));
                self.set_status("Reset cancelled. Your settings are kept.");
                false
            } else {
                escape
            };
            if done.clicked() || (escape && self.dialog.is_none() && !egui::Popup::is_any_open(ui.ctx())) {
                self.screen = Screen::Catalog;
                self.focus = Some(FocusTarget::Named("Settings".into()));
                self.set_status("Settings closed.");
            }
        });
        ui.add_space(10.0);
        let avail = ui.available_width();
        let height = (ui.available_height() - 12.0).max(80.0);
        if avail >= 640.0 {
            let (gap, sidebar, aside) = if avail >= 1160.0 {
                (46.0, 240.0, Some(300.0))
            } else if avail >= 1040.0 {
                (28.0, 200.0, Some(260.0))
            } else {
                (24.0, 188.0, None)
            };
            let center = match aside {
                Some(aside) => (avail - sidebar - aside - 2.0 * gap).max(260.0),
                None => (avail - sidebar - gap).max(240.0),
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    // The columns' gap is for the columns only, not for what is inside them.
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(sidebar);
                    self.settings_nav(ui, section, true);
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(center);
                    egui::ScrollArea::vertical().id_salt(("settings-section", section.label())).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.settings_panel(ui, section, aside.is_none());
                    });
                });
                if aside.is_some() {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.set_width(aside.unwrap_or(260.0));
                        egui::ScrollArea::vertical().id_salt(("settings-cards", section.label())).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            self.section_cards(ui, section);
                        });
                    });
                }
            });
        } else {
            self.settings_nav(ui, section, false);
            ui.add_space(12.0);
            egui::ScrollArea::vertical().id_salt(("settings-section", section.label())).max_height((ui.available_height() - 12.0).max(80.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.settings_panel(ui, section, true);
            });
        }
    }

    /// The sections, as a tab list: a column of square cells (a wrapped row where narrow), the
    /// chosen one in the selected fill with the accent rule under it.
    fn settings_nav(&mut self, ui: &mut Ui, section: Section, column: bool) {
        let t = Tokens::get(ui.ctx());
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label("Settings sections"), |ui| {
            // One Tab stop, on the chosen section; the arrow keys, Home and End choose another.
            let current = Section::ALL.iter().position(|s| *s == section).unwrap_or(0);
            let group = crate::keys::Roving::new(ui.scope_id().with("settings-sections"), Section::ALL.len(), current);
            let mut draw = |ui: &mut Ui, index: usize, s: Section, size: egui::Vec2| {
                let active = s == section;
                let (rect, response) = ui.allocate_exact_size(size, group.sense(ui, index));
                let moved = group.item(ui, index, &response).map(|target| Section::ALL[target]);
                let fill = if active {
                    t.segment_selected
                } else if response.hovered() {
                    t.hover
                } else {
                    t.sunken
                };
                ui.painter().rect(rect, 0.0, fill, t.hairline(), egui::StrokeKind::Inside);
                let (pos, align) =
                    if column { (rect.left_center() + vec2(18.0, 0.0), egui::Align2::LEFT_CENTER) } else { (rect.center(), egui::Align2::CENTER_CENTER) };
                ui.painter().text(pos, align, s.label(), egui::FontId::new(14.0, theme::medium()), if active { t.ink_strong } else { t.muted });
                if active {
                    ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, egui::Stroke::new(2.0, t.accent));
                }
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, s.label()));
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_role(Role::Tab);
                    // Selected, not checked: egui's `selected` becomes "toggled".
                    node.clear_toggled();
                    node.set_selected(active);
                });
                widgets::paint_focus(ui, &response, &t);
                self.take_focus(&FocusTarget::Named(format!("settings-tab:{}", s.label())), &response);
                let clicked = response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !active;
                if let Some(to) = moved.or(clicked.then_some(s)) {
                    self.screen = Screen::Settings(to);
                    self.set_status(format!("Settings. {}.", to.label()));
                }
            };
            if column {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, s) in Section::ALL.into_iter().enumerate() {
                    draw(ui, i, s, vec2(ui.available_width(), 42.0));
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for (i, s) in Section::ALL.into_iter().enumerate() {
                        let w = ui.painter().layout_no_wrap(s.label().to_owned(), egui::FontId::new(14.0, theme::medium()), t.ink).size().x + 24.0;
                        draw(ui, i, s, vec2(w, 36.0));
                    }
                });
            }
        });
    }

    /// The chosen section's rows, as the tab panel, with its cards under them when `cards_below`.
    fn settings_panel(&mut self, ui: &mut Ui, section: Section, cards_below: bool) {
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabPanel).accessibility_label(section.label()), |ui| {
            a11y::heading(ui, section.label(), 3);
            ui.add_space(10.0);
            match section {
                Section::General => self.general_body(ui),
                Section::Updates => self.updates_body(ui),
                Section::Appearance => self.appearance_body(ui),
                Section::Storage => self.storage_body(ui),
                Section::Fonts => self.fonts_settings(ui),
                Section::Advanced => self.advanced_body(ui),
            }
            if cards_below {
                ui.add_space(12.0);
                self.section_cards(ui, section);
            }
            ui.add_space(14.0);
        });
    }

    /// The cards about a section: its own, or the launcher's card.
    fn section_cards(&mut self, ui: &mut Ui, section: Section) {
        let shown = match section {
            Section::General => {
                self.runtime_card(ui);
                true
            }
            Section::Updates => self.whats_new_card(ui),
            Section::Appearance => {
                self.live_preview(ui);
                true
            }
            Section::Storage => {
                self.disk_card(ui);
                true
            }
            Section::Fonts => {
                self.shared_fonts_card(ui);
                true
            }
            Section::Advanced => {
                self.diagnostics_card(ui);
                true
            }
        };
        if !shown {
            self.launcher_card(ui);
        }
    }

    /// The launcher's own card: its version, the system, its page, and Quit.
    fn launcher_card(&mut self, ui: &mut Ui) {
        let mut quit = false;
        context_card(ui, catalog::LAUNCHER_NAME, |ui| {
            fact(ui, "Version", env!("CARGO_PKG_VERSION"));
            fact(ui, "System", &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH));
            ui.add_space(10.0);
            let w = ui.available_width();
            if widgets::labelled_button(ui, "BlindCraft Launcher on GitHub", "BlindCraft Launcher on GitHub (opens your browser)", Kind::Secondary, w).clicked() {
                self.open_target(&format!("https://github.com/{}", catalog::LAUNCHER_REPO));
            }
            ui.add_space(6.0);
            quit = widgets::labelled_button(ui, "Quit BlindCraft Launcher", "Quit BlindCraft Launcher, even when it keeps running in the tray", Kind::Secondary, w).clicked();
        });
        if quit {
            let ctx = ui.ctx().clone();
            self.quit(&ctx);
        }
    }

    // ---- General ----------------------------------------------------------------------------

    fn general_body(&mut self, ui: &mut Ui) {
        rows_card(ui, |ui| {
            if self.hooks.has_tray {
                let mut keep = self.settings.keep_in_tray;
                if switch_row(ui, &mut keep, "Keep running in the tray", "When you close the window. Open or quit it from the tray icon.", false).changed() {
                    self.settings.keep_in_tray = keep;
                    self.save_settings();
                    self.set_status(if keep { "The launcher keeps running in the tray." } else { "Closing the window quits the launcher." });
                }
            }
            let mut login = system::starts_at_login();
            if switch_row(ui, &mut login, "Start at login", "Opens BlindCraft Launcher when you sign in.", true).changed() {
                match system::set_start_at_login(login) {
                    Ok(()) => {
                        self.settings.start_at_login = login;
                        self.save_settings();
                        self.set_status(if login { "BlindCraft Launcher will start at login." } else { "BlindCraft Launcher won't start at login." });
                    }
                    Err(e) => self.set_status(format!("Start at login could not be changed: {e}")),
                }
            }
        });
        group_heading(ui, "Community");
        rows_card(ui, |ui| {
            setting_row(ui, "The BlindCraft Team on GitHub", "Our apps, their code, and where to report a problem.", true, |ui, _| {
                if widgets::labelled_button(ui, "Open GitHub", "Open the BlindCraft Team on GitHub", Kind::Secondary, 0.0).clicked() {
                    self.open_target(catalog::ORG_URL);
                }
            });
        });
    }

    /// The card beside General: how the launcher runs, and its folders.
    fn runtime_card(&mut self, ui: &mut Ui) {
        let (mut config, mut logs) = (false, false);
        let tray = self.hooks.has_tray;
        let login = system::starts_at_login();
        context_card(ui, "Runtime & folders", |ui| {
            fact(ui, "Tray status", if tray { "Active" } else { "Not available on this desktop" });
            fact(ui, "Start at login", if login { "On" } else { "Off" });
            ui.separator();
            folder(ui, "Program folder", &program_folder());
            ui.add_space(6.0);
            folder(ui, "Settings & logs", &paths::data_dir().display().to_string());
            ui.separator();
            ui.horizontal(|ui| {
                let w = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor();
                config = widgets::labelled_button(ui, "Open settings", "Open the settings folder", Kind::Secondary, w).clicked();
                logs = widgets::labelled_button(ui, "Open logs", "Open the log folder", Kind::Secondary, w).clicked();
            });
        });
        if config {
            self.open_target(&paths::data_dir().to_string_lossy());
        }
        if logs {
            self.open_target(&paths::logs_dir().to_string_lossy());
        }
    }

    // ---- Updates ----------------------------------------------------------------------------

    fn updates_body(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.ensure_launcher_releases(&ctx);
        rows_card(ui, |ui| {
            setting_row(ui, "Check for updates", "How often the launcher asks GitHub for new versions while it's open.", false, |ui, label| {
                let mut every = self.settings.check_every;
                picker(ui, "settings-check-every", every.label(), 172.0, label, "How often the launcher asks GitHub for new versions while it's open.", |ui| {
                    for e in CheckEvery::ALL {
                        crate::widgets::option(ui, &mut every, e, e.label());
                    }
                });
                if every != self.settings.check_every {
                    self.settings.check_every = every;
                    self.save_settings();
                    self.set_status(format!("Check for updates: {}.", every.label().to_lowercase()));
                }
            });
            let mut auto = self.settings.auto_install;
            if switch_row(ui, &mut auto, "Install updates automatically", "Downloads and installs app updates after each check.", false).changed() {
                self.settings.auto_install = auto;
                self.save_settings();
            }
            let mut notify = self.settings.notify;
            if switch_row(ui, &mut notify, "Notify me when an update is ready", "Shows a desktop notification when an installed app has an update.", false).changed() {
                self.settings.notify = notify;
                self.save_settings();
            }
            setting_row(ui, "Simultaneous downloads", "Downloads running together share your connection, so each one is slower.", true, |ui, label| {
                let mut n = self.settings.simultaneous_downloads;
                let shown = if n == 0 { "No limit".to_string() } else { n.to_string() };
                picker(ui, "settings-downloads", &shown, 172.0, label, "Downloads running together share your connection, so each one is slower.", |ui| {
                    for k in 1..=4u8 {
                        crate::widgets::option(ui, &mut n, k, k.to_string());
                    }
                    crate::widgets::option(ui, &mut n, 0, "No limit");
                });
                if n != self.settings.simultaneous_downloads {
                    self.settings.simultaneous_downloads = n;
                    self.save_settings();
                }
            });
        });

        group_heading(ui, "Release channel");
        let apps: Vec<(String, String)> = self.catalog.apps.iter().map(|a| (a.app.id.clone(), a.app.name.clone())).collect();
        let mut recheck = false;
        rows_card(ui, |ui| {
            let help = "Beta offers pre-releases too, installed over the stable copy. Each app can follow its own channel.";
            setting_row(ui, "Default channel", help, apps.is_empty(), |ui, _| {
                let mut channel = self.settings.channel;
                let options = [(Channel::Stable, cell("Stable")), (Channel::Beta, cell("Beta"))];
                if widgets::choice_cells(ui, "Default channel", help, &mut channel, &options) {
                    self.settings.channel = channel;
                    self.save_settings();
                    recheck = true;
                }
            });
            for (i, (id, name)) in apps.iter().enumerate() {
                let own = self.settings.app_channels.contains_key(id);
                let help = if own { "Its own channel." } else { "Follows the default channel." };
                setting_row(ui, name, help, i + 1 == apps.len(), |ui, _| {
                    let mut ch = self.settings.channel_of(id);
                    let options = [(Channel::Stable, cell("Stable")), (Channel::Beta, cell("Beta"))];
                    if widgets::choice_cells(ui, &format!("{name} channel"), help, &mut ch, &options) {
                        if ch == self.settings.channel {
                            self.settings.app_channels.remove(id);
                        } else {
                            self.settings.app_channels.insert(id.clone(), ch);
                        }
                        self.save_settings();
                        recheck = true;
                    }
                });
            }
        });
        if recheck {
            self.start_check(&ctx, false);
        }

        group_heading(ui, "Launcher");
        rows_card(ui, |ui| {
            let name = format!("{} {}", catalog::LAUNCHER_NAME, env!("CARGO_PKG_VERSION"));
            let status = if self.checking {
                "Checking for updates…".to_string()
            } else if let Some(r) = &self.launcher_update {
                format!("Version {} is available.", r.version_text())
            } else {
                match self.settings.last_check {
                    Some(at) => format!("Up to date · checked {}", crate::app::ago_text(at, chrono::Local::now().timestamp())),
                    None => "Not checked yet.".to_string(),
                }
            };
            setting_row(ui, &name, &status, true, |ui, _| {
                let busy = self.checking;
                if ui.add_enabled_ui(!busy, |ui| widgets::labelled_button(ui, "Check now", "Check now for app and launcher updates", Kind::Secondary, 0.0)).inner.clicked() {
                    self.check_now(&ctx);
                }
            });
        });
    }

    /// Asks GitHub once for the launcher's own releases, for the What's new card.
    fn ensure_launcher_releases(&mut self, ctx: &egui::Context) {
        let key = catalog::LAUNCHER_REPO_NAME.to_string();
        if self.releases.contains_key(&key) {
            return;
        }
        self.releases.insert(key.clone(), Err("Loading…".to_string()));
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = blindcraft_native::github::launcher_releases(&client).map_err(|e| e.to_string());
            let _ = tx.send(crate::app::Msg::Releases { id: key, result });
            ctx.request_repaint();
        });
    }

    /// The running version's release: its date, channel and notes, and a link to the full notes.
    /// `false`, drawing nothing, while that release isn't known, so nothing is made up.
    fn whats_new_card(&mut self, ui: &mut Ui) -> bool {
        let running = blindcraft_core::Version::parse(env!("CARGO_PKG_VERSION"));
        let release = self
            .releases
            .get(catalog::LAUNCHER_REPO_NAME)
            .and_then(|list| list.as_ref().ok())
            .and_then(|list| list.iter().find(|r| r.version.is_some() && r.version == running))
            .cloned();
        let Some(release) = release else { return false };
        let mut open = false;
        let mut link_to: Option<String> = None;
        context_card(ui, &format!("What's new in {}", env!("CARGO_PKG_VERSION")), |ui| {
            let t = Tokens::get(ui.ctx());
            let channel = if release.prerelease { "Beta" } else { "Stable" };
            let date = crate::app::date_text(&release.published_at);
            let line = if date.is_empty() { channel.to_string() } else { format!("Released {date} · {channel}") };
            let r = ui.label(RichText::new(&line).size(12.0).color(t.muted));
            a11y::reachable(ui, &r, &line);
            if release.notes.trim().is_empty() {
                ui.add_space(10.0);
                note(ui, "No notes were published with this release.");
            } else {
                ui.add_space(12.0);
                let base = format!("https://raw.githubusercontent.com/{}/HEAD/", catalog::LAUNCHER_REPO);
                let (blocks, _) = crate::markdown::parse(&release.notes, &base);
                let area = egui::ScrollArea::vertical().id_salt("whats-new-notes").min_scrolled_height(300.0).max_height(300.0);
                let opened = widgets::keyboard_scroll(ui, area, "What's new", |ui| {
                    ui.set_width(ui.available_width());
                    let mut doc = crate::markdown::Doc::new(ui);
                    doc.blocks(&blocks, true);
                    doc.show(ui, "whats-new", &format!("What's new in {}", env!("CARGO_PKG_VERSION")))
                });
                if let Some(url) = opened {
                    link_to = Some(url);
                }
            }
            ui.add_space(14.0);
            let w = ui.available_width();
            open = widgets::labelled_button(ui, "Full release notes", "Full release notes on GitHub", Kind::Secondary, w).clicked();
        });
        if open {
            self.open_target(&release.page_url);
        }
        if let Some(url) = link_to {
            self.open_target(&url);
        }
        true
    }

    // ---- Storage ----------------------------------------------------------------------------

    /// Where new apps go when no folder is chosen, on this system.
    fn apps_folder(&self) -> std::path::PathBuf {
        match self.os {
            Some(blindcraft_core::Os::Windows) => paths::windows_programs_dir(),
            Some(blindcraft_core::Os::MacOs) => paths::user_applications_dir(),
            _ => paths::linux_apps_dir(),
        }
    }

    fn storage_body(&mut self, ui: &mut Ui) {
        let busy = !self.jobs.is_empty() || self.moving.is_some();
        let cache = system::folder_size(&paths::downloads_dir());
        rows_card(ui, |ui| {
            let help = format!("{} of paused and unfinished downloads. They are removed after a day.", human_size(cache));
            setting_row(ui, "Downloads cache", &help, true, |ui, _| {
                let clear = ui.add_enabled_ui(!busy && cache > 0, |ui| widgets::button(ui, "Clear cache", Kind::Secondary, 124.0)).inner;
                if busy {
                    let _ = clear.clone().on_disabled_hover_text("Finish or cancel downloads before clearing the cache.");
                }
                if clear.clicked() {
                    match system::clear_download_cache() {
                        Ok(size) => self.set_status(format!("Downloads cache cleared ({}).", human_size(size))),
                        Err(e) => self.set_status(format!("The cache could not be cleared: {e}")),
                    }
                }
            });
        });

        group_heading(ui, "Storage locations");
        let apps_folder = self.apps_folder();
        let downloads = paths::downloads_dir();
        let custom_apps = self.settings.install_folder.is_some();
        let custom_cache = self.settings.download_folder.is_some();
        let (mut open_apps, mut open_cache) = (false, false);
        let (mut change_apps, mut default_apps, mut change_cache, mut default_cache) = (false, false, false, false);
        let everyone_choice = matches!(self.os, Some(blindcraft_core::Os::Windows | blindcraft_core::Os::MacOs));
        rows_card(ui, |ui| {
            location_row(ui, "Installed apps", &apps_folder.display().to_string(), false, |ui| {
                let r = widgets::labelled_button(ui, "Change", "Change the Installed apps folder", Kind::Secondary, 96.0);
                self.take_focus(&FocusTarget::Named("storage-change-apps".into()), &r);
                change_apps = r.clicked();
                if custom_apps {
                    default_apps = widgets::labelled_button(ui, "Use default", "Use the default Installed apps folder", Kind::Secondary, 110.0).clicked();
                }
                open_apps = open_button(ui, "Installed apps", true);
            });
            location_row(ui, "Installer cache", &downloads.display().to_string(), !everyone_choice, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let r = widgets::labelled_button(ui, "Change", "Change the Installer cache folder", Kind::Secondary, 96.0);
                    self.take_focus(&FocusTarget::Named("storage-change-cache".into()), &r);
                    change_cache = r.clicked();
                    if custom_cache {
                        default_cache = widgets::labelled_button(ui, "Use default", "Use the default Installer cache folder", Kind::Secondary, 110.0).clicked();
                    }
                });
                open_cache = open_button(ui, "Installer cache", true);
            });
            if everyone_choice {
                let mac = self.os == Some(blindcraft_core::Os::MacOs);
                let help = if mac {
                    "Everyone: apps go in /Applications, which may ask for an administrator password. Apps already installed stay where they are."
                } else {
                    "Everyone: Windows asks for an administrator's permission. An installer program asks its own question. Apps already installed stay where they are."
                };
                setting_row(ui, "Install new apps for", help, true, |ui, _| {
                    let mut everyone = self.settings.install_for_everyone;
                    let options = [(false, cell("Only me")), (true, cell("Everyone"))];
                    if widgets::choice_cells(ui, "Install new apps for", help, &mut everyone, &options) {
                        self.settings.install_for_everyone = everyone;
                        paths::set_install_for_everyone(everyone);
                        self.save_settings();
                        self.set_status(if everyone { "New apps are installed for everyone on this computer." } else { "New apps are installed for you only." });
                    }
                });
            }
        });
        ui.add_space(6.0);
        note(ui, "New tar.gz and AppImage installs (zip on Windows) go into the Installed apps folder. Flatpaks, system packages and installers use the system's place. Updates stay where the app is.");
        if change_apps
            && let Some(picked) = rfd::FileDialog::new().set_title("Choose the folder for installed apps").set_directory(&apps_folder).pick_folder()
        {
            let folder = picked.display().to_string();
            self.settings.install_folder = Some(folder.clone());
            paths::set_install_folder(Some(picked));
            self.save_settings();
            self.set_status(format!("New installs go into {folder}."));
        }
        if default_apps {
            self.settings.install_folder = None;
            paths::set_install_folder(None);
            self.save_settings();
            self.set_status("New installs go into the default folder.");
            // "Use default" goes away: focus goes to Change in the same row (2.4.3).
            self.focus = Some(FocusTarget::Named("storage-change-apps".into()));
        }
        let cache_target = if change_cache {
            rfd::FileDialog::new().set_title("Choose the folder for the installer cache").set_directory(&downloads).pick_folder().map(Some)
        } else if default_cache {
            // "Use default" goes away: focus goes to Change in the same row (2.4.3).
            self.focus = Some(FocusTarget::Named("storage-change-cache".into()));
            Some(None)
        } else {
            None
        };
        if let Some(target) = cache_target {
            match system::move_download_cache(target.clone()) {
                Ok(dir) => {
                    self.settings.download_folder = target.map(|p| p.display().to_string());
                    self.save_settings();
                    self.set_status(format!("Downloads now go into {}.", dir.display()));
                }
                Err(e) => self.set_status(format!("The downloads could not be moved: {e}")),
            }
        }
        if open_apps {
            let _ = std::fs::create_dir_all(&apps_folder);
            self.open_target(&apps_folder.to_string_lossy());
        }
        if open_cache {
            let _ = std::fs::create_dir_all(paths::downloads_dir());
            self.open_target(&paths::downloads_dir().to_string_lossy());
        }

        self.app_sizes_section(ui);
    }

    /// Measures every installed app off the window's thread (folders can be large).
    fn ensure_app_sizes(&mut self, ctx: &egui::Context) {
        if self.app_sizes.is_some() || self.measuring_sizes {
            return;
        }
        self.measuring_sizes = true;
        let records: Vec<_> = self.installed.values().cloned().collect();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let sizes = records.iter().map(|r| (r.id.clone(), blindcraft_native::storage::app_size(r))).collect();
            blindcraft_native::log::line(format!("storage: measured {} apps in {:.1} s", records.len(), started.elapsed().as_secs_f32()));
            let _ = tx.send(crate::app::Msg::AppSizes(sizes));
            ctx.request_repaint();
        });
    }

    /// "Space used by apps": the total, then each installed app with its size, largest first, and
    /// its Move button (or why it can't be moved).
    fn app_sizes_section(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.ensure_app_sizes(&ctx);
        let t = Tokens::get(ui.ctx());
        group_heading(ui, "Space used by apps");
        let mut rows: Vec<(String, Option<u64>)> = match &self.app_sizes {
            Some(sizes) => sizes.iter().map(|(id, size)| (id.clone(), *size)).collect(),
            None => Vec::new(),
        };
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| self.app_name(&a.0).cmp(&self.app_name(&b.0))));
        let mut move_app = None;
        rows_card(ui, |ui| {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 54.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_height(54.0);
                if self.app_sizes.is_none() {
                    ui.add(egui::Spinner::new().size(16.0).color(t.muted));
                    let r = ui.label(RichText::new("Measuring…").color(t.muted));
                    a11y::reachable(ui, &r, "Measuring…");
                } else if rows.is_empty() {
                    let r = ui.label(RichText::new("No apps installed yet.").color(t.muted));
                    a11y::reachable(ui, &r, "No apps installed yet.");
                } else {
                    let total: u64 = rows.iter().filter_map(|(_, s)| *s).sum();
                    strong_line(ui, &format!("{} in total", human_size(total)));
                    widgets::right_aligned(ui, "app-sizes-total", |ui| {
                        let words = format!("{} installed", rows.len());
                        let r = ui.label(RichText::new(&words).size(12.0).color(t.muted));
                        a11y::reachable(ui, &r, &words);
                    });
                }
            });
            // A list, each app one item: its name, size, why it can't move (shown, not only on
            // hover), then Move, in the order they are seen (1.3.1, 2.4.3, 1.4.13).
            let list = ui.scope_builder(UiBuilder::new().accessibility_role(Role::List).accessibility_label("Space used by apps"), |ui| {
            for (id, size) in &rows {
                divider(ui, ui.cursor().top());
                let name = self.app_name(id);
                let entry = self.entry(id).cloned();
                let support = self.installed.get(id).map(blindcraft_native::storage::move_support);
                let moving = self.moving.as_deref() == Some(id.as_str());
                let reason = if self.jobs.contains_key(id) || (self.moving.is_some() && !moving) {
                    Some("Wait until the launcher's current job has finished.")
                } else {
                    match &support {
                        Some(blindcraft_native::storage::MoveSupport::No(why)) => Some(*why),
                        _ => None,
                    }
                };
                let text = if moving { "Moving…".to_string() } else { size.map_or_else(|| "Size unknown".to_string(), human_size) };
                let item = format!("{name}, {text}");
                ui.scope_builder(UiBuilder::new().id_salt(("app-size", id)).accessibility_role(Role::ListItem).accessibility_label(item), |ui| {
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_height(44.0);
                    if let Some(entry) = &entry {
                        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
                        self.paint_icon(ui, entry, rect);
                        ui.add_space(8.0);
                    }
                    // The name and size are one Tab stop, "TagCraft, 12 MB".
                    let r = ui.label(&name);
                    a11y::reachable(ui, &r, &format!("{name}, {text}"));
                    widgets::right_aligned(ui, &format!("app-size-{id}"), |ui| {
                        let r = ui.label(RichText::new(&text).size(12.0).color(t.muted));
                        a11y::said_already(ui, &r);
                        ui.add_space(12.0);
                        let button = ui
                            .add_enabled_ui(reason.is_none() && !moving, |ui| widgets::labelled_button(ui, "Move", &format!("Move {name}"), Kind::Secondary, 76.0))
                            .inner;
                        if button.clicked() {
                            move_app = Some((id.clone(), name.clone()));
                        }
                    });
                });
                if let Some(reason) = reason {
                    let r = ui.label(RichText::new(reason).size(12.0).color(t.muted));
                    a11y::reachable(ui, &r, reason);
                    ui.add_space(6.0);
                }
                });
            }
            });
            let _ = list;
        });
        if let Some((id, name)) = move_app {
            self.start_move(&ctx, &id, &name);
        }
    }

    /// Asks where to, then moves the app off the window's thread.
    fn start_move(&mut self, ctx: &egui::Context, id: &str, name: &str) {
        let Some(record) = self.installed.get(id).cloned() else { return };
        // The dialog starts where the app is now, never in a folder some other program used last.
        let now = match &record.how {
            blindcraft_native::records::How::Unpacked { folder, .. } => folder.parent().and_then(|p| p.parent()).map(std::path::Path::to_path_buf),
            blindcraft_native::records::How::AppImage { file } => file.parent().map(std::path::Path::to_path_buf),
            _ => None,
        }
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| self.apps_folder());
        let Some(folder) = rfd::FileDialog::new().set_title(format!("Move {name} to…")).set_directory(&now).pick_folder() else {
            self.set_status(format!("{name} was not moved."));
            return;
        };
        self.moving = Some(id.to_string());
        self.set_status(format!("Moving {name} to {}.", folder.display()));
        let (tx, ctx, id) = (self.tx.clone(), ctx.clone(), id.to_string());
        std::thread::spawn(move || {
            let result = blindcraft_native::storage::move_app(&record, &folder);
            let _ = tx.send(crate::app::Msg::Moved { id, result });
            ctx.request_repaint();
        });
    }

    /// The card beside Storage: the disk's free room, and the folders.
    fn disk_card(&mut self, ui: &mut Ui) {
        let apps_folder = self.apps_folder();
        let downloads = paths::downloads_dir();
        let disk = blindcraft_native::storage::disk_space(&apps_folder);
        let (mut open_apps, mut open_cache) = (false, false);
        context_card(ui, "Disk & folders", |ui| {
            if let Some((free, total)) = disk {
                let row = ui.horizontal(|ui| {
                    ui.label(RichText::new("Disk with your apps").size(13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.strong(format!("{} free", human_size(free))));
                });
                widgets::readable(ui, row.response.rect, "disk", &format!("Disk with your apps: {} free", human_size(free)));
                let used = total.saturating_sub(free);
                let caption = format!("{} used of {}", human_size(used), human_size(total));
                disk_bar(ui, if total == 0 { 0.0 } else { used as f32 / total as f32 }, &format!("Disk with your apps: {caption}"));
                ui.add_space(4.0);
                note(ui, &caption);
                ui.separator();
            }
            folder(ui, "Installed apps", &apps_folder.display().to_string());
            ui.add_space(6.0);
            folder(ui, "Installer cache", &downloads.display().to_string());
            ui.separator();
            ui.horizontal(|ui| {
                let w = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor();
                open_apps = widgets::labelled_button(ui, "Open apps", "Open the Installed apps folder", Kind::Secondary, w).clicked();
                open_cache = widgets::labelled_button(ui, "Open cache", "Open the Installer cache folder", Kind::Secondary, w).clicked();
            });
        });
        if open_apps {
            let _ = std::fs::create_dir_all(&apps_folder);
            self.open_target(&apps_folder.to_string_lossy());
        }
        if open_cache {
            let _ = std::fs::create_dir_all(&downloads);
            self.open_target(&downloads.to_string_lossy());
        }
    }

    // ---- Advanced ---------------------------------------------------------------------------

    fn advanced_body(&mut self, ui: &mut Ui) {
        let nightly = self.settings.nightly;
        let mut toggle = false;
        rows_card(ui, |ui| {
            // A switch like every other on/off setting (3.2.4, 4.1.2).
            let mut on = nightly;
            let help = "Each app's newest pre-release, installed beside the stable copy with its own settings. Turning this off keeps installed Nightly copies.";
            toggle = switch_row(ui, &mut on, "Nightly builds", help, true).changed();
        });
        if toggle {
            self.settings.nightly = !nightly;
            self.save_settings();
            self.set_status(if nightly { "Nightly builds are off." } else { "Nightly builds are on." });
            let ctx = ui.ctx().clone();
            self.start_check(&ctx, false);
        }

        group_heading(ui, "Network");
        rows_card(ui, |ui| {
            let help = "The launcher uses the proxy in the environment (https_proxy) unless you set one here.";
            setting_row(ui, "Proxy", help, true, |ui, label| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.field_proxy).hint_text("http://host:port").desired_width(200.0)).labelled_by(label);
                a11y::focus_ring(ui, &r);
                a11y::describe(ui, &r, "The launcher uses the proxy in the environment (https_proxy) unless you set one here. An address like http://host:port. Enter uses it.");
                let entered = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let typed = self.field_proxy.trim().to_string();
                // A proxy needs a scheme and a host (3.3.1, 3.3.3): said before it's used.
                let valid = typed.is_empty() || ((typed.starts_with("http://") || typed.starts_with("https://") || typed.starts_with("socks5://")) && typed.split("://").nth(1).is_some_and(|h| !h.is_empty()));
                let use_it = widgets::labelled_button(ui, "Use", "Use this proxy", Kind::Secondary, 0.0).clicked() || entered;
                if use_it && !valid {
                    self.set_status(format!("{typed} isn't a proxy address. Write it like http://host:port."));
                } else if use_it {
                    let proxy = self.field_proxy.trim().to_string();
                    self.settings.proxy = (!proxy.is_empty()).then_some(proxy.clone());
                    self.save_settings();
                    self.apply_proxy();
                    self.set_status(if proxy.is_empty() { "No proxy set.".to_string() } else { format!("Using the proxy {proxy}.") });
                }
                if self.settings.proxy.is_some() && widgets::labelled_button(ui, "Reset", "Reset the proxy to the system's", Kind::Secondary, 0.0).clicked() {
                    self.settings.proxy = None;
                    self.field_proxy.clear();
                    self.save_settings();
                    self.apply_proxy();
                    self.set_status("Proxy reset to the system's.");
                }
            });
        });

        group_heading(ui, "Reset");
        rows_card(ui, |ui| self.reset_row(ui));
    }

    /// Reset…, then Cancel and Reset in its place: the first click only asks. Focus goes to
    /// Cancel, the safe answer, when the question appears.
    fn reset_row(&mut self, ui: &mut Ui) {
        let asking_id = egui::Id::unique("settings-reset-asking");
        let asking = ui.data(|d| d.get_temp::<bool>(asking_id)).unwrap_or(false);
        let mut next = asking;
        let mut reset = false;
        let help = if asking { "This cannot be undone." } else { "Clears settings and saved replies from GitHub. Installed apps and your files stay." };
        setting_row(ui, "Reset the launcher", help, true, |ui, _| {
            if !asking {
                let r = widgets::labelled_button(ui, "Reset…", "Reset the launcher… (asks first)", Kind::Secondary, 0.0);
                self.take_focus(&FocusTarget::Named("settings-reset".into()), &r);
                next = r.clicked();
                return;
            }
            let cancel = widgets::labelled_button(ui, "Cancel", "Cancel, keep the settings", Kind::Secondary, 0.0);
            if ui.data(|d| d.get_temp::<bool>(asking_id.with("focus"))).unwrap_or(false) {
                cancel.request_focus();
            }
            if cancel.clicked() {
                next = false;
                // The question goes away: focus goes back to Reset… (2.4.3).
                self.focus = Some(FocusTarget::Named("settings-reset".into()));
            }
            if widgets::labelled_button(ui, "Reset", "Reset the launcher now", Kind::Danger, 0.0).clicked() {
                reset = true;
                next = false;
            }
        });
        if next && !asking {
            self.set_status("Reset the launcher? This cannot be undone. Choose Cancel or Reset.");
        }
        ui.data_mut(|d| {
            d.insert_temp(asking_id.with("focus"), next && !asking);
            d.insert_temp(asking_id, next);
        });
        if reset {
            match system::reset() {
                Ok(()) => {
                    self.settings = crate::settings::Settings::default();
                    theme::install(ui.ctx(), &self.settings, &self.look);
                    ui.ctx().set_zoom_factor(1.0);
                    paths::set_install_folder(None);
                    paths::set_downloads_folder(None);
                    self.set_status("The launcher was reset.");
                }
                Err(e) => self.set_status(format!("The launcher could not be reset: {e}")),
            }
        }
    }

    /// The card beside Advanced: the facts a bug report needs, Copy diagnostics, Export settings
    /// and Open logs.
    fn diagnostics_card(&mut self, ui: &mut Ui) {
        let (mut copy, mut export, mut logs) = (false, false, false);
        let nightly = self.settings.nightly;
        context_card(ui, "Diagnostics & backup", |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            fact(ui, "Launcher", &format!("{} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH));
            fact(ui, "Platform", std::env::consts::OS);
            fact(ui, "UI engine", "egui 0.37");
            fact(ui, "Settings file", "settings.json");
            fact(ui, "Nightly builds", if nightly { "On" } else { "Off" });
            ui.add_space(10.0);
            ui.strong("Before resetting");
            note(ui, "Export a copy of settings.json or copy the diagnostics first.");
            ui.add_space(10.0);
            let w = ui.available_width();
            copy = widgets::labelled_button(ui, "Copy diagnostics", "Copy diagnostics, for a bug report", Kind::Secondary, w).clicked();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let half = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor();
                export = widgets::labelled_button(ui, "Export settings", "Export settings to your Downloads folder", Kind::Secondary, half).clicked();
                logs = widgets::labelled_button(ui, "Open logs", "Open the log folder", Kind::Secondary, half).clicked();
            });
        });
        if copy {
            ui.ctx().copy_text(system::diagnostics());
            self.set_status("Diagnostics copied.");
        }
        if export {
            let target = dirs_download().join("blindcraft-launcher-settings.json");
            match std::fs::copy(paths::settings_file(), &target) {
                Ok(_) => self.set_status(format!("Settings exported to {}.", target.display())),
                Err(e) => self.set_status(format!("The settings could not be exported: {e}")),
            }
        }
        if logs {
            self.open_target(&paths::logs_dir().to_string_lossy());
        }
    }
}

fn dirs_download() -> std::path::PathBuf {
    std::env::var_os("XDG_DOWNLOAD_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Downloads")))
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| std::path::PathBuf::from(h).join("Downloads")))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}
