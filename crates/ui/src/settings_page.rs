//! Settings: General, Updates, Appearance, Storage, Advanced and About, as tabs.

use egui::accesskit::Role;
use egui::{Ui, UiBuilder};

use blindcraft_core::catalog;
use blindcraft_core::release::human_size;
use blindcraft_native::{paths, system};

use crate::a11y;
use crate::app::{Dialog, LauncherApp, Screen};
use crate::settings::{Channel, CheckEvery, Density, Mode, MAX_ZOOM, MIN_ZOOM};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    General,
    Updates,
    Appearance,
    Storage,
    Advanced,
    About,
}

impl Section {
    const ALL: [Self; 6] = [Self::General, Self::Updates, Self::Appearance, Self::Storage, Self::Advanced, Self::About];

    fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Updates => "Updates",
            Self::Appearance => "Appearance",
            Self::Storage => "Storage",
            Self::Advanced => "Advanced",
            Self::About => "About",
        }
    }
}

impl LauncherApp {
    pub(crate) fn settings_page(&mut self, ui: &mut Ui, section: Section) {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            a11y::heading(ui, "Settings", 2);
            if a11y::button(ui, "Done", "Closes settings. Esc does the same.").clicked()
                || (ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.dialog.is_none())
            {
                self.screen = Screen::Catalog;
                self.focus = Some(crate::app::FocusTarget::Named("Settings".into()));
                self.set_status("Settings closed.");
            }
        });
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label("Settings sections"), |ui| {
            ui.horizontal_wrapped(|ui| {
                for s in Section::ALL {
                    if a11y::tab(ui, s.label(), s == section).clicked() && s != section {
                        self.screen = Screen::Settings(s);
                        self.set_status(format!("Settings. {}.", s.label()));
                    }
                }
            });
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabPanel).accessibility_label(section.label()), |ui| {
                ui.set_max_width(720.0);
                match section {
                    Section::General => self.general(ui),
                    Section::Updates => self.updates_section(ui),
                    Section::Appearance => self.appearance(ui),
                    Section::Storage => self.storage(ui),
                    Section::Advanced => self.advanced(ui),
                    Section::About => self.about(ui),
                }
            });
        });
    }

    fn general(&mut self, ui: &mut Ui) {
        a11y::heading(ui, "General", 3);
        let tray = self.hooks.has_tray;
        let mut keep = self.settings.keep_in_tray;
        let help = if tray {
            "When you close the window. Open or quit it from the tray icon."
        } else {
            "When you close the window. The tray icon isn't available on this desktop."
        };
        if a11y::setting_toggle(ui, "Keep running in the tray", &mut keep, help) {
            self.settings.keep_in_tray = keep;
            self.save_settings();
        }
        let mut login = system::starts_at_login();
        if a11y::setting_toggle(ui, "Start at login", &mut login, "Opens BlindCraft Launcher when you sign in.") {
            match system::set_start_at_login(login) {
                Ok(()) => {
                    self.settings.start_at_login = login;
                    self.save_settings();
                    self.set_status(if login { "BlindCraft Launcher will start at login." } else { "BlindCraft Launcher won't start at login." });
                }
                Err(e) => self.set_status(format!("Start at login could not be changed: {e}")),
            }
        }
        ui.add_space(8.0);
        a11y::heading(ui, "Folders", 3);
        a11y::text(ui, &format!("Settings and logs: {}", paths::data_dir().display()));
        ui.horizontal_wrapped(|ui| {
            if a11y::button(ui, "Open the settings folder", "").clicked() {
                self.open_target(&paths::data_dir().to_string_lossy());
            }
            if a11y::button(ui, "Open the log folder", "").clicked() {
                self.open_target(&paths::logs_dir().to_string_lossy());
            }
        });
        ui.add_space(8.0);
        a11y::heading(ui, "Community", 3);
        if a11y::link(ui, "The BlindCraft Team on GitHub").clicked() {
            self.open_target(catalog::ORG_URL);
        }
    }

    fn updates_section(&mut self, ui: &mut Ui) {
        a11y::heading(ui, "Updates", 3);
        let mut every = self.settings.check_every;
        let options: Vec<(CheckEvery, &str)> = CheckEvery::ALL.iter().map(|c| (*c, c.label())).collect();
        if a11y::choice(ui, "Check for updates", &mut every, &options) {
            self.settings.check_every = every;
            self.save_settings();
            self.set_status(format!("Check for updates: {}.", every.label().to_lowercase()));
        }
        a11y::secondary(ui, "How often the launcher asks GitHub for new versions while it's open.");
        ui.add_space(6.0);
        let mut auto = self.settings.auto_install;
        if a11y::setting_toggle(ui, "Install updates automatically", &mut auto, "Downloads and installs app updates after each check.") {
            self.settings.auto_install = auto;
            self.save_settings();
        }
        let mut notify = self.settings.notify;
        if a11y::setting_toggle(ui, "Notify me when an update is ready", &mut notify, "Shows a desktop notification when an installed app has an update.") {
            self.settings.notify = notify;
            self.save_settings();
        }
        let mut downloads = self.settings.simultaneous_downloads;
        if a11y::choice(ui, "Simultaneous downloads", &mut downloads, &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (0, "No limit")]) {
            self.settings.simultaneous_downloads = downloads;
            self.save_settings();
        }
        a11y::secondary(ui, "Downloads running together share your connection, so each one is slower.");
        ui.add_space(8.0);
        a11y::heading(ui, "Release channel", 3);
        let mut channel = self.settings.channel;
        if a11y::choice(ui, "Default channel", &mut channel, &[(Channel::Stable, "Stable"), (Channel::Beta, "Beta")]) {
            self.settings.channel = channel;
            self.save_settings();
            let ctx = ui.ctx().clone();
            self.start_check(&ctx, false);
        }
        a11y::secondary(ui, "Beta offers pre-releases too, installed over the stable copy. Each app can follow its own channel below.");
        let apps: Vec<(String, String)> = self.catalog.apps.iter().map(|a| (a.app.id.clone(), a.app.name.clone())).collect();
        for (id, name) in apps {
            let mut ch = self.settings.channel_of(&id);
            if a11y::choice(ui, &format!("{name} channel"), &mut ch, &[(Channel::Stable, "Stable"), (Channel::Beta, "Beta")]) {
                if ch == self.settings.channel {
                    self.settings.app_channels.remove(&id);
                } else {
                    self.settings.app_channels.insert(id.clone(), ch);
                }
                self.save_settings();
                let ctx = ui.ctx().clone();
                self.start_check(&ctx, false);
            }
        }
        ui.add_space(8.0);
        a11y::heading(ui, "Launcher", 3);
        a11y::text(ui, &format!("{} {}", catalog::LAUNCHER_NAME, env!("CARGO_PKG_VERSION")));
        match &self.launcher_update {
            Some(r) => a11y::text(ui, &format!("Version {} is available.", r.version_text())),
            None => a11y::text(ui, "Up to date, as of the last check."),
        };
        if a11y::button(ui, "Check now", "Checks the apps and the launcher.").clicked() {
            let ctx = ui.ctx().clone();
            self.start_check(&ctx, false);
        }
    }

    fn appearance(&mut self, ui: &mut Ui) {
        a11y::heading(ui, "Appearance", 3);
        let mut mode = self.settings.mode;
        let options: Vec<(Mode, &str)> = Mode::ALL.iter().map(|m| (*m, m.label())).collect();
        if a11y::choice(ui, "Mode", &mut mode, &options) {
            self.settings.mode = mode;
            crate::theme::install(ui.ctx(), &self.settings);
            self.save_settings();
            self.set_status(format!("Mode: {}.", mode.label().to_lowercase()));
        }
        let mut density = self.settings.density;
        if a11y::choice(ui, "Density", &mut density, &[(Density::Comfortable, "Comfortable"), (Density::Compact, "Compact")]) {
            self.settings.density = density;
            crate::theme::install(ui.ctx(), &self.settings);
            self.save_settings();
        }
        a11y::secondary(ui, "Comfortable gives controls more room.");
        ui.add_space(6.0);
        let zoom = ui.ctx().zoom_factor();
        a11y::text(ui, &format!("Text size: {:.0} percent", zoom * 100.0));
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled_ui(zoom < MAX_ZOOM - 0.01, |ui| a11y::button(ui, "Larger text", "Ctrl and plus do the same.")).inner.clicked() {
                let ctx = ui.ctx().clone();
                self.set_zoom(&ctx, zoom + 0.25);
            }
            if ui.add_enabled_ui(zoom > MIN_ZOOM + 0.01, |ui| a11y::button(ui, "Smaller text", "Ctrl and minus do the same.")).inner.clicked() {
                let ctx = ui.ctx().clone();
                self.set_zoom(&ctx, zoom - 0.25);
            }
            if (zoom - 1.0).abs() > 0.01 && a11y::button(ui, "Normal text size", "Ctrl and 0 do the same.").clicked() {
                let ctx = ui.ctx().clone();
                self.set_zoom(&ctx, 1.0);
            }
        });
    }

    fn storage(&mut self, ui: &mut Ui) {
        a11y::heading(ui, "Storage", 3);
        let apps_size = system::folder_size(&paths::linux_apps_dir()) + system::folder_size(&paths::appimage_dir().join("never-a-real-folder"));
        a11y::text(ui, &format!("Apps installed by the launcher: {} installed, {} in its own folder", self.installed.values().filter(|r| r.by_launcher).count(), human_size(apps_size)));
        let cache = system::folder_size(&paths::downloads_dir());
        a11y::text(ui, &format!("Downloads cache: {} of unfinished downloads. They are removed after a day.", human_size(cache)));
        let busy = !self.jobs.is_empty();
        ui.horizontal_wrapped(|ui| {
            let r = ui.add_enabled_ui(!busy && cache > 0, |ui| a11y::button(ui, "Clear cache", if busy { "Finish or cancel downloads first." } else { "" })).inner;
            if r.clicked() {
                match system::clear_download_cache() {
                    Ok(size) => self.set_status(format!("Downloads cache cleared ({}).", human_size(size))),
                    Err(e) => self.set_status(format!("The cache could not be cleared: {e}")),
                }
            }
            if a11y::button(ui, "Open the downloads folder", "").clicked() {
                self.open_target(&paths::downloads_dir().to_string_lossy());
            }
        });
        ui.add_space(8.0);
        a11y::heading(ui, "Install folder", 3);
        a11y::secondary(ui, "New tar.gz and AppImage installs (zip on Windows) go into this folder. Flatpaks and installers use the system's place. Updates stay where the app is.");
        let current = self.settings.install_folder.clone().unwrap_or_else(|| "System default".to_string());
        a11y::text(ui, &format!("Now: {current}"));
        ui.horizontal_wrapped(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.field_folder).hint_text("Folder path").desired_width(320.0));
            a11y::name(ui, &r, "Install folder path");
            a11y::focus_ring(ui, &r);
            if a11y::button(ui, "Use this folder", "").clicked() {
                let folder = self.field_folder.trim().to_string();
                if folder.is_empty() {
                    self.set_status("Type a folder path first.");
                } else if let Err(e) = std::fs::create_dir_all(&folder) {
                    self.set_status(format!("That folder can't be used: {e}"));
                } else {
                    self.settings.install_folder = Some(folder.clone());
                    paths::set_install_folder(Some(folder.clone().into()));
                    self.save_settings();
                    self.set_status(format!("New installs go into {folder}."));
                }
            }
            if self.settings.install_folder.is_some() && a11y::button(ui, "Use default", "").clicked() {
                self.settings.install_folder = None;
                self.field_folder.clear();
                paths::set_install_folder(None);
                self.save_settings();
                self.set_status("New installs go into the default folder.");
            }
        });
    }

    fn advanced(&mut self, ui: &mut Ui) {
        a11y::heading(ui, "Network", 3);
        a11y::secondary(ui, "The launcher uses the proxy in the environment (https_proxy) unless you set one here.");
        ui.horizontal_wrapped(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.field_proxy).hint_text("http://host:port").desired_width(280.0));
            a11y::name(ui, &r, "Proxy address");
            a11y::focus_ring(ui, &r);
            if a11y::button(ui, "Use this proxy", "").clicked() {
                let proxy = self.field_proxy.trim().to_string();
                self.settings.proxy = (!proxy.is_empty()).then_some(proxy.clone());
                self.save_settings();
                self.apply_proxy();
                self.set_status(if proxy.is_empty() { "No proxy set.".to_string() } else { format!("Using the proxy {proxy}.") });
            }
            if self.settings.proxy.is_some() && a11y::button(ui, "Reset proxy", "").clicked() {
                self.settings.proxy = None;
                self.field_proxy.clear();
                self.save_settings();
                self.apply_proxy();
                self.set_status("Proxy reset to the system's.");
            }
        });
        ui.add_space(8.0);
        a11y::heading(ui, "Nightly builds", 3);
        let mut nightly = self.settings.nightly;
        if a11y::setting_toggle(
            ui,
            "Nightly builds",
            &mut nightly,
            "Shows each app's newest pre-release as a Nightly copy, installed beside the stable one with its own settings. Turning this off keeps installed Nightly copies.",
        ) {
            self.settings.nightly = nightly;
            self.save_settings();
            let ctx = ui.ctx().clone();
            self.start_check(&ctx, false);
        }
        ui.add_space(8.0);
        a11y::heading(ui, "Diagnostics and backup", 3);
        ui.horizontal_wrapped(|ui| {
            if a11y::button(ui, "Copy diagnostics", "Copies the launcher's version, system and folders, for a bug report.").clicked() {
                ui.ctx().copy_text(system::diagnostics());
                self.set_status("Diagnostics copied.");
            }
            if a11y::button(ui, "Export settings", "Saves a copy of the settings to your Downloads folder.").clicked() {
                let target = dirs_download().join("blindcraft-launcher-settings.json");
                match std::fs::copy(paths::settings_file(), &target) {
                    Ok(_) => self.set_status(format!("Settings exported to {}.", target.display())),
                    Err(e) => self.set_status(format!("The settings could not be exported: {e}")),
                }
            }
            if a11y::button(ui, "Open the log folder", "").clicked() {
                self.open_target(&paths::logs_dir().to_string_lossy());
            }
        });
        ui.add_space(8.0);
        a11y::heading(ui, "Reset", 3);
        a11y::secondary(ui, "Clears settings and saved replies. Installed apps and your files stay.");
        if a11y::button(ui, "Reset the launcher…", "Asks before resetting.").clicked() {
            self.dialog = Some(Dialog::ConfirmReset);
            self.dialog_opened = false;
        }
    }

    fn about(&mut self, ui: &mut Ui) {
        a11y::heading(ui, catalog::LAUNCHER_NAME, 3);
        a11y::text(ui, &format!("Version {}", env!("CARGO_PKG_VERSION")));
        a11y::text(ui, &format!("System: {} {}", std::env::consts::OS, std::env::consts::ARCH));
        a11y::text(ui, "Made by the BlindCraft Team. Every screen works with a screen reader and the keyboard alone.");
        ui.horizontal_wrapped(|ui| {
            if a11y::link(ui, "BlindCraft Launcher on GitHub").clicked() {
                self.open_target(&format!("https://github.com/{}", catalog::LAUNCHER_REPO));
            }
        });
        ui.add_space(8.0);
        if a11y::button(ui, "Quit BlindCraft Launcher", "Closes the launcher, even when it keeps running in the tray.").clicked() {
            let ctx = ui.ctx().clone();
            self.quit(&ctx);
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
