//! The launcher's state and background work. Drawing is in `chrome` (header, toolbar, footer),
//! `catalog` (grid, table, cards, menus), `details`, `dialogs` and `settings_page`.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use blindcraft_core::catalog::App;
use blindcraft_core::platform::{self, FileInfo};
use blindcraft_core::release::{human_size, Asset, Release};
use blindcraft_core::{Arch, Os, Version};
use blindcraft_native::github::{self, AppRelease, Catalog};
use blindcraft_native::http::Client;
use blindcraft_native::records::Record;
use blindcraft_native::{detect, download, install, launch, log, paths};
use egui::Ui;

use crate::settings::{Settings, MAX_ZOOM, MIN_ZOOM};
use crate::theme;

/// What the tray menu asks the window to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    /// Left click on the icon: show the window, or put it away when it's showing.
    Toggle,
    Show,
    Check,
    Quit,
}

/// What the desktop program plugs in: notifications and the tray.
#[derive(Default)]
pub struct Hooks {
    /// Shows a desktop notification (title, body).
    pub notify: Option<Box<dyn Fn(&str, &str) + Send + Sync>>,
    /// Commands from the tray menu (and from a second copy of the launcher, which asks this one
    /// to show itself).
    pub tray: Option<Arc<std::sync::Mutex<Receiver<TrayCommand>>>>,
    /// Set when the window closes into the tray (Wayland), so the program opens a new window
    /// when the tray asks, instead of quitting.
    pub closed_to_tray: Option<Arc<AtomicBool>>,
    /// Whether a tray icon exists (close can put the window away there).
    pub has_tray: bool,
    /// Called when the number of waiting updates changes (the tray's tooltip).
    pub on_updates: Option<Box<dyn Fn(usize)>>,
    /// Keeps the tray icon alive for as long as the window runs.
    pub keep_alive: Option<Box<dyn std::any::Any>>,
}

pub(crate) enum Job {
    /// Waiting for a free download slot.
    Queued,
    Downloading { done: u64, total: u64, cancel: Arc<AtomicBool>, pause: Arc<AtomicBool>, started: chrono::DateTime<chrono::Local> },
    /// Paused; the part downloaded so far is kept. `tag` is the release being installed.
    Paused { done: u64, total: u64, tag: String },
    Installing { started: chrono::DateTime<chrono::Local> },
    Removing,
}

pub(crate) enum Msg {
    Checked { catalog: Catalog, installed: BTreeMap<String, Record>, background: bool },
    Progress { id: String, done: u64, total: u64 },
    Installing { id: String },
    Paused { id: String, done: u64, total: u64, tag: String },
    Releases { id: String, result: Result<Vec<Release>, String> },
    Finished { id: String, ok: bool, text: String, installed: BTreeMap<String, Record> },
    Readme { id: String, repo: String, result: Result<String, String> },
    Picture { url: String, image: Option<egui::ColorImage> },
    Announcements(Vec<crate::announcements::Announcement>),
    LauncherRelease(Option<Release>),
    /// How much room each installed app takes (Settings › Storage).
    AppSizes(BTreeMap<String, Option<u64>>),
    /// An app moved to another folder (Settings › Storage › Move), or why not.
    Moved { id: String, result: Result<Record, String> },
    /// "restart" when the new launcher is in place and started; otherwise what went wrong.
    SelfUpdate(String),
}

/// Where an app stands, as the main button and the status line say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Checking,
    /// No release published yet.
    ComingSoon,
    /// GitHub couldn't be asked and nothing is saved.
    Offline,
    /// The release has no build the launcher installs here.
    NotAvailable,
    Available,
    UpdateAvailable,
    UpToDate,
    /// Installed, version not known.
    Installed,
}

impl Status {
    pub(crate) fn words(&self) -> &'static str {
        match self {
            Self::Checking => "Checking…",
            Self::ComingSoon => "Coming soon",
            Self::Offline => "Offline",
            Self::NotAvailable => "No build for this computer",
            Self::Available => "Not installed",
            Self::UpdateAvailable => "Update available",
            Self::UpToDate => "Up to date",
            Self::Installed => "Installed",
        }
    }

    pub(crate) fn is_installed(&self) -> bool {
        matches!(self, Self::UpdateAvailable | Self::UpToDate | Self::Installed)
    }
}

/// Which page the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Apps,
    Fonts,
    /// NVDA add-ons from the NVDA Add-on Store.
    Nvda,
    /// Pre-releases installed beside the stable copies (when Nightly builds are on).
    Nightly,
}

/// What fills the window's main area.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Screen {
    #[default]
    Catalog,
    /// One app's details page, on one of its tabs.
    Details { id: String, tab: crate::details::Tab },
    /// One NVDA add-on's details, over the NVDA page.
    NvdaDetails { key: String },
    Settings(crate::settings_page::Section),
}

/// A dialog over the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Dialog {
    ConfirmUninstall(String),
    ReleaseNotes(String),
    /// A gallery picture, enlarged.
    Picture { id: String, index: usize },
    Announcements,
    /// Choose version: every release of an app.
    Versions(String),
    LaunchOptions(String),
    /// "Remove X?" for an NVDA add-on, by its key.
    NvdaRemove(String),
    /// A font's details, by its list key (source and family).
    FontDetails(String),
}

/// Where keyboard focus goes next, after a step changes what's on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FocusTarget {
    Primary(String),
    Cancel(String),
    Menu(String),
    Details(String),
    /// A control named by its label (for header buttons and the like).
    Named(String),
}

pub struct LauncherApp {
    pub(crate) client: Arc<Client>,
    pub(crate) tx: Sender<Msg>,
    pub(crate) rx: Receiver<Msg>,
    pub(crate) catalog: Catalog,
    pub(crate) installed: BTreeMap<String, Record>,
    pub(crate) checking: bool,
    pub(crate) last_check: Option<Instant>,
    pub(crate) jobs: BTreeMap<String, Job>,
    /// Installs waiting for a download slot, in order.
    pub(crate) queue: VecDeque<String>,
    /// The last result for each app: (text, is an error).
    pub(crate) notes: BTreeMap<String, (String, bool)>,
    pub(crate) status: String,
    pub(crate) page: Page,
    pub(crate) screen: Screen,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) dialog_opened: bool,
    /// Where focus goes when the open dialog closes: the control that opened it, when that isn't
    /// the app's "…" menu (2.4.3).
    pub(crate) dialog_return: Option<FocusTarget>,
    /// Frames a focus target has waited for its control; one whose control never appears is dropped.
    pub(crate) focus_frames: u32,
    /// The window title last set: it names the page or screen shown (2.4.2).
    pub(crate) window_title: String,
    pub(crate) focus: Option<FocusTarget>,
    /// The app selected in the Apps page's list view.
    pub(crate) apps_selected: Option<String>,
    /// An app whose "More actions" menu is to open (asked for from the list view).
    pub(crate) open_menu_for: Option<String>,
    /// The Apps list had focus last frame: focus sent to the selected app's buttons by an action
    /// started there (a shortcut) comes back to the list.
    pub(crate) apps_list_focused: bool,
    /// The app (or NVDA add-on) whose "More actions" menu was opened from its list: focus goes
    /// back to the list when it closes.
    pub(crate) menu_from_list: Option<String>,
    pub(crate) search: String,
    pub(crate) search_changed: Option<Instant>,
    /// Updates already announced, so a later check doesn't repeat them.
    pub(crate) announced: Vec<(String, String)>,
    pub(crate) launcher_update: Option<Release>,
    pub(crate) launcher_update_dismissed: bool,
    pub(crate) settings: Settings,
    pub(crate) hooks: Hooks,
    pub(crate) readmes: BTreeMap<String, crate::details::Readme>,
    pub(crate) pictures: BTreeMap<String, crate::details::PictureState>,
    /// The main colour of each picture, for an app's name and version (from its icon).
    pub(crate) picture_colours: BTreeMap<String, egui::Color32>,
    pub(crate) announcements: Vec<crate::announcements::Announcement>,
    /// Text typed into settings fields, before it is applied.
    pub(crate) field_proxy: String,
    pub(crate) field_launch: String,
    /// Every release of each app, once asked for (Choose version, Nightly).
    pub(crate) releases: BTreeMap<String, Result<Vec<Release>, String>>,
    pub(crate) os: Option<Os>,
    pub(crate) arch: Option<Arch>,
    /// Whether the window is showing (false while it's away in the tray).
    pub(crate) visible: bool,
    pub(crate) quitting: bool,
    pub(crate) last_update_count: Option<usize>,
    /// The Fonts page.
    pub(crate) fonts: crate::fonts::Fonts,
    /// The NVDA page.
    pub(crate) nvda: crate::nvda_page::NvdaAddons,
    /// Which apps the toolbar's All apps / BlindCraft / Community tabs show.
    pub(crate) origin: crate::chrome::Origin,
    /// The person's own icons, by app id (Settings › Appearance › Custom app icons).
    pub(crate) custom_icons: BTreeMap<String, egui::TextureHandle>,
    /// What happened to the shortcut of each app with a custom icon.
    pub(crate) shortcut_icons: BTreeMap<String, crate::appearance::ShortcutIcon>,
    /// How much room each installed app takes, once measured; `None` until then.
    pub(crate) app_sizes: Option<BTreeMap<String, Option<u64>>>,
    pub(crate) measuring_sizes: bool,
    /// The app being moved to another folder, while it is.
    pub(crate) moving: Option<String>,
    /// The system's appearance settings (high contrast, text size, font, text cursor), read again
    /// every few seconds on a thread so changes show without a restart.
    pub(crate) look: blindcraft_native::appearance::SystemLook,
    look_rx: Option<Receiver<blindcraft_native::appearance::SystemLook>>,
    look_at: Instant,
    /// The text size the window's sizes were last set for.
    sized_for_zoom: Option<f32>,
    /// The window's size in screen pixels, as last logged.
    logged_size: egui::Vec2,
}

/// The window's opening and smallest size, in the screen's own units at every text size (the
/// owner, 2026-12-15: open at 800 by 600, never smaller).
const WINDOW_SIZE: egui::Vec2 = egui::vec2(800.0, 600.0);

/// How often the system's appearance settings are read again.
const LOOK_EVERY: Duration = Duration::from_secs(3);

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>, hooks: Hooks) -> Self {
        let settings = Settings::load();
        let look = blindcraft_native::appearance::read();
        log::line(format!("appearance: {look:?}"));
        theme::install_fonts(&cc.egui_ctx);
        if settings.font == crate::settings::FontChoice::System {
            theme::use_font(&cc.egui_ctx, look.font.as_deref());
        }
        theme::install(&cc.egui_ctx, &settings, &look);
        let scale = if settings.follow_system_text { look.text_scale } else { 1.0 };
        cc.egui_ctx.set_zoom_factor(settings.zoom * scale);
        let (tx, rx) = channel();
        let mut app = Self {
            client: Arc::new(Client::with_proxy(paths::cache_dir(), settings.proxy.as_deref())),
            tx,
            rx,
            catalog: Catalog::default(),
            installed: BTreeMap::new(),
            checking: false,
            last_check: None,
            jobs: BTreeMap::new(),
            queue: VecDeque::new(),
            notes: BTreeMap::new(),
            status: "Starting.".to_string(),
            page: Page::Apps,
            screen: Screen::Catalog,
            dialog: None,
            dialog_opened: false,
            dialog_return: None,
            focus_frames: 0,
            window_title: String::new(),
            focus: None,
            apps_selected: None,
            open_menu_for: None,
            apps_list_focused: false,
            menu_from_list: None,
            search: String::new(),
            search_changed: None,
            announced: Vec::new(),
            launcher_update: None,
            launcher_update_dismissed: false,
            readmes: BTreeMap::new(),
            pictures: BTreeMap::new(),
            picture_colours: BTreeMap::new(),
            announcements: Vec::new(),
            field_proxy: settings.proxy.clone().unwrap_or_default(),
            field_launch: String::new(),
            releases: BTreeMap::new(),
            settings,
            hooks,
            os: Os::current(),
            arch: Arch::current(),
            visible: true,
            quitting: false,
            last_update_count: None,
            fonts: crate::fonts::Fonts::default(),
            nvda: crate::nvda_page::NvdaAddons::default(),
            origin: crate::chrome::Origin::All,
            custom_icons: BTreeMap::new(),
            shortcut_icons: BTreeMap::new(),
            app_sizes: None,
            measuring_sizes: false,
            moving: None,
            look,
            look_rx: None,
            look_at: Instant::now(),
            sized_for_zoom: None,
            logged_size: egui::Vec2::ZERO,
        };
        for (id, image) in crate::custom_icons::load_all() {
            app.set_custom_icon(&cc.egui_ctx, &id, Some(image));
        }
        paths::set_install_folder(app.settings.install_folder.as_deref().map(std::path::PathBuf::from));
        paths::set_install_for_everyone(app.settings.install_for_everyone);
        paths::set_downloads_folder(app.settings.download_folder.as_deref().map(std::path::PathBuf::from));
        download::clean_downloads(&paths::downloads_dir());
        app.start_check(&cc.egui_ctx, false);
        app
    }

    /// Sets the status line, which is announced. A repeat of the same message gets "(again)".
    pub(crate) fn set_status(&mut self, text: impl Into<String>) {
        let text = text.into();
        log::line(format!("status: {text}"));
        self.status = if text == self.status { format!("{text} (again)") } else { text };
    }

    pub(crate) fn note(&mut self, id: &str, text: impl Into<String>, error: bool) {
        self.notes.insert(id.to_string(), (text.into(), error));
    }

    pub(crate) fn save_settings(&self) {
        self.settings.save();
    }

    // ---- what's known about each app ----

    pub(crate) fn entry(&self, id: &str) -> Option<&AppRelease> {
        self.catalog.apps.iter().find(|a| a.app.id == id)
    }

    pub(crate) fn app_name(&self, id: &str) -> String {
        match id.strip_suffix(NIGHTLY_SUFFIX) {
            Some(base) => format!("{} Nightly", self.app_name(base)),
            None => self.entry(id).map_or_else(|| id.to_string(), |a| a.app.name.clone()),
        }
    }

    /// The build to install here, from the release the app follows.
    pub(crate) fn choice(&self, entry: &AppRelease) -> Option<(Asset, FileInfo)> {
        let release = entry.release.as_ref()?;
        let (os, arch) = (self.os?, self.arch?);
        platform::pick_with(&release.assets, os, arch, &blindcraft_native::install::available_kinds(os)).map(|(a, info)| (a.clone(), info))
    }

    pub(crate) fn status_of(&self, entry: &AppRelease) -> Status {
        let record = self.installed.get(&entry.app.id);
        let Some(release) = &entry.release else {
            if let Some(r) = record {
                return if r.version.is_some() { Status::UpToDate } else { Status::Installed };
            }
            return if entry.no_release {
                Status::ComingSoon
            } else if entry.error.is_some() {
                Status::Offline
            } else {
                Status::Checking
            };
        };
        match record {
            Some(r) if update_available(r, release) && !self.settings.pinned_versions.contains_key(&entry.app.id) => {
                if self.choice(entry).is_some() { Status::UpdateAvailable } else { Status::UpToDate }
            }
            Some(r) if r.version.is_some() => Status::UpToDate,
            Some(_) => Status::Installed,
            None if self.choice(entry).is_none() => Status::NotAvailable,
            None => Status::Available,
        }
    }

    /// (name, version) of every installed app with a newer release it can be updated to.
    pub(crate) fn updates(&self) -> Vec<(String, String)> {
        self.catalog
            .apps
            .iter()
            .filter(|e| self.status_of(e) == Status::UpdateAvailable)
            .filter_map(|e| e.release.as_ref().map(|r| (e.app.name.clone(), r.version_text())))
            .collect()
    }

    /// The version line under an app's name: "0.1.0 installed → 0.2.0 available · released Dec 9, 2026".
    pub(crate) fn version_line(&self, entry: &AppRelease) -> String {
        let record = self.installed.get(&entry.app.id);
        let installed = record.and_then(|r| r.version.clone());
        let latest = entry.release.as_ref().map(Release::version_text);
        let released = entry.release.as_ref().map(|r| date_text(&r.published_at)).filter(|d| !d.is_empty());
        let released = released.map(|d| format!(" · released {d}")).unwrap_or_default();
        match (self.status_of(entry), installed, latest) {
            (Status::UpdateAvailable, Some(i), Some(l)) => format!("{i} installed → {l} available{released}"),
            (Status::UpToDate, Some(i), _) => format!("Version {i} installed{released}"),
            (_, Some(i), Some(l)) => format!("{i} installed · latest {l}"),
            (_, Some(i), None) => format!("Version {i} installed"),
            (_, None, Some(l)) if record.is_some() => format!("Installed · latest {l}"),
            (_, None, Some(l)) => format!("Version {l}{released}"),
            (_, None, None) if record.is_some() => "Installed".to_string(),
            (Status::Offline, None, None) => "Latest version not known: GitHub could not be reached.".to_string(),
            (Status::ComingSoon, None, None) => "Coming soon: no release published yet.".to_string(),
            _ => "Checking for the latest version…".to_string(),
        }
    }

    // ---- background work ----

    /// An automatic check: at start, on the schedule, after a setting changes. Answers GitHub
    /// gave in the last hour are used without asking again.
    pub(crate) fn start_check(&mut self, ctx: &egui::Context, background: bool) {
        self.run_check(ctx, background, false);
    }

    /// A check the person asked for (Check now, refresh, the tray): GitHub is asked again unless
    /// it answered in the last two minutes.
    pub(crate) fn check_now(&mut self, ctx: &egui::Context) {
        self.run_check(ctx, false, true);
    }

    fn run_check(&mut self, ctx: &egui::Context, background: bool, asked: bool) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.last_check = Some(Instant::now());
        if !background {
            self.set_status("Checking GitHub for BlindCraft apps and updates.");
        }
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        let default_beta = self.settings.channel == crate::settings::Channel::Beta;
        let overrides: BTreeMap<String, bool> =
            self.settings.app_channels.iter().map(|(id, ch)| (id.clone(), *ch == crate::settings::Channel::Beta)).collect();
        let check = github::Check { asked, installed: self.installed.keys().cloned().collect() };
        std::thread::spawn(move || {
            let mut catalog = github::fetch_catalog(&client, &check);
            github::apply_beta(&client, &mut catalog, default_beta, &overrides, &check);
            let apps: Vec<App> = catalog.apps.iter().map(|a| a.app.clone()).collect();
            let installed = detect::scan(&apps);
            let _ = tx.send(Msg::Checked { catalog, installed, background });
            let launcher = github::launcher_release(&client, &check).ok().flatten().map(|(r, _)| r);
            let _ = tx.send(Msg::LauncherRelease(launcher));
            let _ = tx.send(Msg::Announcements(crate::announcements::fetch(&client)));
            ctx.request_repaint();
        });
    }

    fn running_downloads(&self) -> usize {
        self.jobs.values().filter(|j| matches!(j, Job::Downloading { .. })).count()
    }

    fn slot_free(&self) -> bool {
        let limit = self.settings.simultaneous_downloads as usize;
        limit == 0 || self.running_downloads() < limit
    }

    /// The release an app installs: the version it's held at, when that release is known,
    /// otherwise the release it follows.
    pub(crate) fn release_to_install(&self, entry: &AppRelease) -> Option<Release> {
        if let Some(tag) = self.settings.pinned_versions.get(&entry.app.id)
            && let Some(Ok(list)) = self.releases.get(&entry.app.id)
            && let Some(r) = list.iter().find(|r| &r.tag == tag)
        {
            return Some(r.clone());
        }
        entry.release.clone()
    }

    /// Installs or updates an app (the release it follows, or the version it's held at), or
    /// queues it when the download slots are full.
    pub(crate) fn install(&mut self, ctx: &egui::Context, id: &str) {
        let Some(entry) = self.entry(id).cloned().or_else(|| self.nightly_entry(id)) else { return };
        let release = if id.ends_with(NIGHTLY_SUFFIX) { entry.release.clone() } else { self.release_to_install(&entry) };
        let Some(release) = release else {
            self.set_status(format!("{} has no release to install.", entry.app.name));
            return;
        };
        self.install_release(ctx, &entry.app, release);
    }

    /// Installs one release of an app.
    pub(crate) fn install_release(&mut self, ctx: &egui::Context, app: &App, release: Release) {
        let id = app.id.clone();
        if matches!(self.jobs.get(&id), Some(Job::Downloading { .. } | Job::Installing { .. } | Job::Removing | Job::Queued)) {
            return;
        }
        if !self.slot_free() {
            self.jobs.insert(id.clone(), Job::Queued);
            self.queue.push_back(id.clone());
            self.focus = Some(FocusTarget::Cancel(id.clone()));
            self.set_status(format!("{} is waiting for another download to finish.", app.name));
            return;
        }
        let nightly = id.ends_with(NIGHTLY_SUFFIX);
        let (Some(os), Some(arch)) = (self.os, self.arch) else { return };
        let picked = if nightly {
            // A Nightly copy sits beside the stable one, so it can't be a Flatpak of the same id.
            release
                .assets
                .iter()
                .filter_map(|a| platform::classify(&a.name).map(|i| (a, i)))
                .filter(|(_, i)| i.os == os && i.kind != blindcraft_core::PackageKind::Flatpak)
                .find(|(_, i)| platform::install_preference(os).contains(&i.kind) && i.arch.is_none_or(|a| a == arch))
                .map(|(a, i)| (a.clone(), i))
        } else {
            platform::pick_with(&release.assets, os, arch, &install::available_kinds(os)).map(|(a, i)| (a.clone(), i))
        };
        let Some((asset, info)) = picked else {
            self.set_status(format!("{} {} has no build the launcher can install here.", app.name, release.version_text()));
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        self.jobs.insert(id.clone(), Job::Downloading { done: 0, total: asset.size, cancel: cancel.clone(), pause: pause.clone(), started: chrono::Local::now() });
        self.notes.remove(&id);
        self.focus = Some(FocusTarget::Cancel(id.clone()));
        let updating = self.installed.contains_key(&id);
        let verb = if updating { "Updating" } else { "Installing" };
        self.set_status(format!("{verb} {} {}: downloading {}.", app.name, release.version_text(), human_size(asset.size)));

        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        let app = app.clone();
        let mut all_apps: Vec<App> = self.catalog.apps.iter().map(|a| a.app.clone()).collect();
        all_apps.push(app.clone());
        let version = release.version_text();
        let tag = release.tag.clone();
        let previous = self.installed.get(&id).cloned();
        std::thread::spawn(move || {
            let mut last_sent = Instant::now();
            let progress_tx = tx.clone();
            let progress_ctx = ctx.clone();
            let progress_id = app.id.clone();
            let downloaded = download::download_resumable(&client, &asset, &paths::downloads_dir(), &cancel, &pause, move |done, total| {
                if last_sent.elapsed() >= Duration::from_millis(250) || done == total {
                    last_sent = Instant::now();
                    let _ = progress_tx.send(Msg::Progress { id: progress_id.clone(), done, total });
                    progress_ctx.request_repaint();
                }
            });
            let past = if updating { "updated" } else { "installed" };
            let (ok, text) = match downloaded {
                Err(download::DownloadError::Paused { done, total }) => {
                    let _ = tx.send(Msg::Paused { id: app.id.clone(), done, total, tag });
                    ctx.request_repaint();
                    return;
                }
                Err(e) => (false, format!("{} was not {past}: {e}", app.name)),
                Ok(file) => {
                    let _ = tx.send(Msg::Installing { id: app.id.clone() });
                    ctx.request_repaint();
                    let result = install::install(&app, &version, &file, info, previous.as_ref());
                    let _ = std::fs::remove_file(&file);
                    match result {
                        Ok(_) => (true, format!("{} {version} is {past}.", app.name)),
                        Err(e) => (false, format!("{} was not {past}: {e}", app.name)),
                    }
                }
            };
            let installed = detect::scan(&all_apps);
            let _ = tx.send(Msg::Finished { id: app.id.clone(), ok, text, installed });
            ctx.request_repaint();
        });
    }

    pub(crate) fn pause(&mut self, id: &str) {
        if let Some(Job::Downloading { pause, .. }) = self.jobs.get(id) {
            pause.store(true, Ordering::Relaxed);
            self.set_status(format!("Pausing the download of {}.", self.app_name(id)));
        }
    }

    /// Continues a paused download from where it stopped.
    pub(crate) fn resume(&mut self, ctx: &egui::Context, id: &str) {
        let Some(Job::Paused { tag, .. }) = self.jobs.get(id) else { return };
        let tag = tag.clone();
        self.jobs.remove(id);
        let Some(entry) = self.entry(id).cloned().or_else(|| self.nightly_entry(id)) else { return };
        let release = entry
            .release
            .clone()
            .filter(|r| r.tag == tag)
            .or_else(|| self.releases.get(&base_id(id)).and_then(|r| r.as_ref().ok()).and_then(|l| l.iter().find(|r| r.tag == tag).cloned()));
        match release {
            Some(r) => self.install_release(ctx, &entry.app, r),
            None => self.set_status(format!("The release being downloaded for {} is no longer listed. Install it again.", entry.app.name)),
        }
    }

    /// Throws a paused download away.
    pub(crate) fn discard(&mut self, id: &str) {
        if let Some(Job::Paused { .. }) = self.jobs.remove(id) {
            // The app's own part files (release files start with the app's name).
            let stem = base_id(id);
            if let Ok(entries) = std::fs::read_dir(paths::downloads_dir()) {
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    if name.ends_with(".part") && name.starts_with(&stem) {
                        let _ = std::fs::remove_file(e.path());
                        log::line(format!("download: discarded {name}"));
                    }
                }
            }
            self.focus = Some(FocusTarget::Primary(id.to_string()));
            self.set_status(format!("The download of {} was thrown away.", self.app_name(id)));
        }
    }

    /// Asks GitHub for every release of an app (once), for Choose version and Nightly.
    pub(crate) fn ensure_releases(&mut self, ctx: &egui::Context, id: &str) {
        let base = base_id(id);
        if self.releases.contains_key(&base) {
            return;
        }
        let Some(app) = self.entry(&base).map(|e| e.app.clone()) else { return };
        self.releases.insert(base.clone(), Err("Loading…".to_string()));
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = github::all_releases(&client, &app).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Releases { id: base, result });
            ctx.request_repaint();
        });
    }

    /// The Nightly copy of an app, as a catalog entry of its own (`<id>-nightly`), when Nightly
    /// builds are on and the app has a pre-release newer than its latest release.
    pub(crate) fn nightly_entry(&self, id: &str) -> Option<AppRelease> {
        let base = id.strip_suffix(NIGHTLY_SUFFIX)?;
        let stable = self.entry(base)?;
        let list = self.releases.get(base)?.as_ref().ok()?;
        let newest = list.iter().filter(|r| r.prerelease && r.version.is_some()).max_by(|a, b| a.version.cmp(&b.version))?;
        let mut app = stable.app.clone();
        app.id = format!("{base}{NIGHTLY_SUFFIX}");
        app.name = format!("{} Nightly", stable.app.name);
        app.flatpak_ids = Vec::new();
        Some(AppRelease { app, release: Some(newest.clone()), error: None, stale: false, no_release: false })
    }

    /// Cancels a running or queued download.
    pub(crate) fn cancel(&mut self, id: &str) {
        match self.jobs.get(id) {
            Some(Job::Paused { .. }) => self.discard(id),
            Some(Job::Downloading { cancel, .. }) => {
                cancel.store(true, Ordering::Relaxed);
                self.set_status(format!("Cancelling the download of {}.", self.app_name(id)));
            }
            Some(Job::Queued) => {
                self.jobs.remove(id);
                self.queue.retain(|q| q != id);
                self.focus = Some(FocusTarget::Primary(id.to_string()));
                self.set_status(format!("{} was taken off the download queue.", self.app_name(id)));
            }
            _ => {}
        }
    }

    pub(crate) fn update_all(&mut self, ctx: &egui::Context) {
        let ids: Vec<String> = self
            .catalog
            .apps
            .iter()
            .filter(|e| self.status_of(e) == Status::UpdateAvailable && !self.jobs.contains_key(&e.app.id))
            .map(|e| e.app.id.clone())
            .collect();
        let count = ids.len();
        for id in ids {
            self.install(ctx, &id);
        }
        self.set_status(format!("Updating {count} {}.", if count == 1 { "app" } else { "apps" }));
    }

    pub(crate) fn uninstall(&mut self, ctx: &egui::Context, id: &str) {
        let Some(record) = self.installed.get(id).cloned() else { return };
        let Some(app) = self.entry(id).map(|e| e.app.clone()) else { return };
        self.jobs.insert(id.to_string(), Job::Removing);
        self.set_status(format!("Removing {}.", app.name));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let all_apps: Vec<App> = self.catalog.apps.iter().map(|a| a.app.clone()).collect();
        std::thread::spawn(move || {
            let (ok, text) = match install::uninstall(&app, &record) {
                Ok(()) => (true, format!("{} is removed.", app.name)),
                Err(e) => (false, format!("{} was not removed: {e}", app.name)),
            };
            let installed = detect::scan(&all_apps);
            let _ = tx.send(Msg::Finished { id: app.id.clone(), ok, text, installed });
            ctx.request_repaint();
        });
    }

    pub(crate) fn open_app(&mut self, id: &str) {
        let Some(record) = self.installed.get(id).cloned() else { return };
        let name = self.app_name(id);
        let options = self.settings.launch_options.get(id).cloned().unwrap_or_default();
        match launch::open_with(&record, &options) {
            Ok(()) => {
                *self.settings.launches.entry(id.to_string()).or_default() += 1;
                self.save_settings();
                self.note(id, format!("{name} is starting."), false);
                self.set_status(format!("Starting {name}."));
            }
            Err(e) => {
                self.note(id, format!("{name} could not be opened: {e}"), true);
                self.set_status(format!("{name} could not be opened: {e}"));
            }
        }
    }

    pub(crate) fn open_target(&mut self, target: &str) {
        if let Err(e) = launch::open_path_or_url(target) {
            self.set_status(format!("{target} could not be opened: {e}"));
        }
    }

    /// The system's text size, when the launcher follows it.
    pub(crate) fn text_scale(&self) -> f32 {
        if self.settings.follow_system_text { self.look.text_scale } else { 1.0 }
    }

    /// Reads the system's appearance settings again when due, and follows any change.
    fn follow_system_look(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.look_rx {
            match rx.try_recv() {
                Ok(look) => {
                    self.look_rx = None;
                    if look != self.look {
                        self.apply_look(ctx, look);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.look_rx = None,
            }
        } else if self.look_at.elapsed() >= LOOK_EVERY {
            self.look_at = Instant::now();
            let (tx, rx) = channel();
            let wake = ctx.clone();
            if std::thread::Builder::new()
                .name("system-look".into())
                .spawn(move || {
                    let _ = tx.send(blindcraft_native::appearance::read());
                    wake.request_repaint();
                })
                .is_ok()
            {
                self.look_rx = Some(rx);
            }
        }
        ctx.request_repaint_after(LOOK_EVERY);
    }

    /// Follows new system appearance settings: colours, cursor, font and text size, saying when
    /// high contrast or the text size changed.
    pub(crate) fn apply_look(&mut self, ctx: &egui::Context, look: blindcraft_native::appearance::SystemLook) {
        log::line(format!("appearance: now {look:?}"));
        let old = std::mem::replace(&mut self.look, look);
        if old.high_contrast != self.look.high_contrast || old.caret_width != self.look.caret_width {
            theme::install(ctx, &self.settings, &self.look);
            if old.high_contrast.is_some() != self.look.high_contrast.is_some() {
                self.set_status(if self.look.high_contrast.is_some() { "High contrast is on." } else { "High contrast is off." });
            }
        }
        if old.font != self.look.font && self.settings.font == crate::settings::FontChoice::System {
            theme::use_font(ctx, self.look.font.as_deref());
        }
        if (old.text_scale - self.look.text_scale).abs() > 0.001 && self.settings.follow_system_text {
            ctx.set_zoom_factor(self.settings.zoom * self.look.text_scale);
            self.set_status(format!("Following the system's text size: {:.0} percent.", self.look.text_scale * 100.0));
        }
    }

    pub(crate) fn set_zoom(&mut self, ctx: &egui::Context, zoom: f32) {
        let zoom = ((zoom * 20.0).round() / 20.0).clamp(MIN_ZOOM, MAX_ZOOM);
        ctx.set_zoom_factor(zoom * self.text_scale());
        self.settings.zoom = zoom;
        self.save_settings();
        self.set_status(format!("Text size {:.0} percent.", zoom * 100.0));
    }

    // ---- messages from the background ----

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Checked { catalog, installed, background } => {
                    self.checking = false;
                    if installed != self.installed {
                        self.app_sizes = None;
                    }
                    // The launcher's own releases (What's new) are asked for again after a check
                    // when the last ask failed.
                    let launcher = blindcraft_core::catalog::LAUNCHER_REPO_NAME;
                    if matches!(self.releases.get(launcher), Some(Err(e)) if e != "Loading…") {
                        self.releases.remove(launcher);
                    }
                    self.catalog = catalog;
                    self.installed = installed;
                    self.settings.last_check = Some(chrono::Local::now().timestamp());
                    self.save_settings();
                    let updates = self.updates();
                    let new_updates: Vec<(String, String)> = updates.iter().filter(|u| !self.announced.contains(u)).cloned().collect();
                    if !background || !new_updates.is_empty() {
                        let summary = self.summary();
                        self.set_status(summary);
                    }
                    if !new_updates.is_empty() && self.settings.notify
                        && let Some(notify) = &self.hooks.notify
                    {
                        let names: Vec<String> = new_updates.iter().map(|(n, v)| format!("{n} {v}")).collect();
                        notify("BlindCraft updates", &format!("Update available: {}.", names.join(", ")));
                    }
                    self.announced.extend(new_updates);
                    if self.settings.auto_install && !updates.is_empty() {
                        log::line("auto-install: installing updates");
                        self.update_all(ctx);
                    }
                }
                Msg::Progress { id, done, total } => {
                    if let Some(Job::Downloading { done: d, total: t, .. }) = self.jobs.get_mut(&id) {
                        *d = done;
                        *t = total;
                    }
                }
                Msg::Paused { id, done, total, tag } => {
                    self.jobs.insert(id.clone(), Job::Paused { done, total, tag });
                    self.focus = Some(FocusTarget::Cancel(id.clone()));
                    let name = self.app_name(&id);
                    self.set_status(format!("The download of {name} is paused at {} of {}.", human_size(done), human_size(total)));
                    self.start_queued(ctx);
                }
                Msg::Releases { id, result } => {
                    self.releases.insert(id, result);
                }
                Msg::Installing { id } => {
                    self.jobs.insert(id.clone(), Job::Installing { started: chrono::Local::now() });
                    let name = self.app_name(&id);
                    self.set_status(format!("Download of {name} checked. Installing {name}."));
                    self.start_queued(ctx);
                }
                Msg::Finished { id, ok, text, installed } => {
                    self.jobs.remove(&id);
                    // The install wrote the app's shortcut again, with its own icon.
                    self.shortcut_icons.remove(&id);
                    // Its size changed: measured again when Storage is next shown.
                    self.app_sizes = None;
                    self.installed = installed;
                    self.note(&id, text.clone(), !ok);
                    self.set_status(text);
                    self.focus = Some(FocusTarget::Primary(id));
                    self.start_queued(ctx);
                }
                Msg::Readme { id, repo, result } => {
                    let readme = match result {
                        Ok(text) => {
                            let (blocks, pictures) = crate::markdown::parse(&text, &format!("https://raw.githubusercontent.com/{repo}/HEAD/"));
                            crate::details::Readme::Loaded { blocks, pictures }
                        }
                        Err(e) => crate::details::Readme::Failed(e),
                    };
                    self.readmes.insert(id, readme);
                }
                Msg::Picture { url, image } => {
                    if let Some(colour) = image.as_ref().and_then(crate::theme::icon_colour) {
                        self.picture_colours.insert(url.clone(), colour);
                    }
                    let state = match image {
                        Some(image) => crate::details::PictureState::Ready(ctx.load_texture(&url, image, egui::TextureOptions::LINEAR)),
                        None => crate::details::PictureState::Failed,
                    };
                    self.pictures.insert(url, state);
                }
                Msg::Announcements(list) => {
                    self.announcements = list;
                }
                Msg::SelfUpdate(text) => {
                    if text == "restart" {
                        log::line("self-update: done; quitting so the new version takes over");
                        self.quit(ctx);
                    } else {
                        self.set_status(text);
                    }
                }
                Msg::Moved { id, result } => {
                    self.moving = None;
                    let name = self.app_name(&id);
                    match result {
                        Ok(record) => {
                            let place = match &record.how {
                                blindcraft_native::records::How::Unpacked { folder, .. } => folder.display().to_string(),
                                blindcraft_native::records::How::AppImage { file } => file.display().to_string(),
                                other => other.describe(),
                            };
                            self.installed.insert(id.clone(), record);
                            self.app_sizes = None;
                            self.shortcut_icons.remove(&id);
                            self.set_status(format!("{name} is now in {place}."));
                        }
                        Err(e) => self.set_status(format!("{name} was not moved: {e}")),
                    }
                }
                Msg::AppSizes(sizes) => {
                    self.measuring_sizes = false;
                    self.app_sizes = Some(sizes);
                }
                Msg::LauncherRelease(release) => {
                    let ours = Version::parse(env!("CARGO_PKG_VERSION"));
                    let newer = release.filter(|r| matches!((&r.version, &ours), (Some(theirs), Some(ours)) if theirs > ours));
                    if newer.as_ref().map(|r| &r.tag) != self.launcher_update.as_ref().map(|r| &r.tag) {
                        self.launcher_update_dismissed = false;
                        // Said when it appears, not only shown (4.1.3).
                        if let Some(r) = &newer {
                            self.set_status(format!("{} {} is available. The update is at the top of the Apps page.", blindcraft_core::catalog::LAUNCHER_NAME, r.version_text()));
                        }
                    }
                    self.launcher_update = newer;
                }
            }
        }
    }

    /// Starts queued installs while download slots are free.
    fn start_queued(&mut self, ctx: &egui::Context) {
        while self.slot_free() {
            let Some(id) = self.queue.pop_front() else { break };
            self.jobs.remove(&id);
            self.install(ctx, &id);
        }
    }

    pub(crate) fn summary(&self) -> String {
        let count = self.catalog.apps.len();
        let installed = self.catalog.apps.iter().filter(|a| self.installed.contains_key(&a.app.id)).count();
        let updates = self.updates();
        let mut text = format!("Checked. {count} BlindCraft {}, {installed} installed", if count == 1 { "app" } else { "apps" });
        match updates.len() {
            0 if installed == 0 => text.push('.'),
            0 => text.push_str(", all up to date."),
            1 => text.push_str(&format!(", 1 update available: {} {}.", updates[0].0, updates[0].1)),
            n => text.push_str(&format!(", {n} updates available.")),
        }
        text.push_str(&stale_note(&self.catalog, chrono::Local::now().timestamp()));
        text
    }

    fn tray_commands(&mut self, ctx: &egui::Context) {
        let commands: Vec<TrayCommand> =
            self.hooks.tray.as_ref().and_then(|rx| rx.try_lock().ok().map(|rx| rx.try_iter().collect())).unwrap_or_default();
        for command in commands {
            match command {
                TrayCommand::Toggle if self.visible => self.put_away(ctx),
                TrayCommand::Toggle | TrayCommand::Show => self.show_window(ctx),
                TrayCommand::Check => self.check_now(ctx),
                TrayCommand::Quit => self.quit(ctx),
            }
        }
    }

    pub(crate) fn show_window(&mut self, ctx: &egui::Context) {
        self.visible = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        log::line("window: shown");
    }

    /// Puts the window away in the tray; the launcher keeps checking for updates.
    pub(crate) fn put_away(&mut self, ctx: &egui::Context) {
        self.visible = false;
        if let (true, Some(flag)) = (on_wayland(), &self.hooks.closed_to_tray) {
            // Wayland doesn't let a window hide and show itself, so it closes, and the tray
            // opens a new one when asked.
            flag.store(true, Ordering::Relaxed);
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        log::line("window: put away in the tray");
        if let Some(notify) = &self.hooks.notify
            && !self.settings.read_announcements.contains("tray-hint")
        {
            notify("BlindCraft Launcher is still running", "It's in the tray. Use its icon to open it again or to quit.");
            self.settings.read_announcements.insert("tray-hint".to_string());
            self.save_settings();
        }
    }

    pub(crate) fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Requests focus on `response` when the pending focus target is `target`.
    pub(crate) fn take_focus(&mut self, target: &FocusTarget, response: &egui::Response) {
        if self.focus.as_ref() == Some(target) {
            response.request_focus();
            response.scroll_to_me(None);
            self.focus = None;
        }
    }

    /// Rebuilds the network client after the proxy setting changes.
    pub(crate) fn apply_proxy(&mut self) {
        self.client = Arc::new(Client::with_proxy(paths::cache_dir(), self.settings.proxy.as_deref()));
    }

    /// A check is due under the "Check for updates" setting.
    fn check_due(&self) -> bool {
        let Some(every) = self.settings.check_every.seconds() else { return false };
        let now = chrono::Local::now().timestamp();
        match self.settings.last_check {
            None => true,
            Some(at) => now - at >= every || at > now,
        }
    }
}

/// Running under Wayland, where a window can't hide itself.
fn on_wayland() -> bool {
    cfg!(target_os = "linux") && (std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland"))
}

/// The id suffix of an app's Nightly copy.
pub(crate) const NIGHTLY_SUFFIX: &str = "-nightly";

/// The stable app's id for an id that may be a Nightly copy's.
pub(crate) fn base_id(id: &str) -> String {
    id.strip_suffix(NIGHTLY_SUFFIX).unwrap_or(id).to_string()
}

/// A check made while the window is closed into the tray: the updates found, as (name, version).
pub fn background_check() -> Vec<(String, String)> {
    let settings = Settings::load();
    let client = Client::with_proxy(paths::cache_dir(), settings.proxy.as_deref());
    let check = github::Check { asked: false, installed: blindcraft_native::records::load().keys().cloned().collect() };
    let catalog = github::fetch_catalog(&client, &check);
    let apps: Vec<App> = catalog.apps.iter().map(|a| a.app.clone()).collect();
    let installed = detect::scan(&apps);
    let mut updates = Vec::new();
    for entry in &catalog.apps {
        if let (Some(record), Some(release)) = (installed.get(&entry.app.id), &entry.release)
            && update_available(record, release)
            && !settings.pinned_versions.contains_key(&entry.app.id)
        {
            updates.push((entry.app.name.clone(), release.version_text()));
        }
    }
    let mut saved = Settings::load();
    saved.last_check = Some(chrono::Local::now().timestamp());
    saved.save();
    log::line(format!("check: background check found {} updates", updates.len()));
    updates
}

/// Is the release newer than what's installed? An unknown installed version isn't treated as old.
pub fn update_available(record: &Record, release: &Release) -> bool {
    match (record.version.as_deref().and_then(Version::parse), &release.version) {
        (Some(have), Some(latest)) => latest > &have,
        _ => false,
    }
}

/// `2026-11-29T17:40:05Z` → `Nov 29, 2026`.
pub(crate) fn date_text(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (Some(y), Some(m), Some(d)) =
        (iso.get(0..4), iso.get(5..7).and_then(|m| m.parse::<usize>().ok()), iso.get(8..10).and_then(|d| d.parse::<u32>().ok()))
    else {
        return String::new();
    };
    match MONTHS.get(m.wrapping_sub(1)) {
        Some(month) => format!("{month} {d}, {y}"),
        None => String::new(),
    }
}

/// The end of the "Checked." line when what's shown isn't current: GitHub couldn't be reached, or
/// it was but the app list it has is old (its builder's runs can be hours late).
pub(crate) fn stale_note(catalog: &blindcraft_native::github::Catalog, now: i64) -> String {
    match (catalog.stale, catalog.offline, catalog.checked_at) {
        (false, _, _) => String::new(),
        (true, true, _) => " GitHub could not be reached, so some of this is from the last check.".to_string(),
        (true, false, Some(at)) => {
            format!(" The app list was last updated {}, so a newer release may not show yet.", ago_text(at.timestamp(), now))
        }
        (true, false, None) => " Some of this is from an earlier check.".to_string(),
    }
}

/// "just now", "5 min ago", "3 hours ago", "2 days ago".
pub(crate) fn ago_text(then: i64, now: i64) -> String {
    let secs = (now - then).max(0);
    match secs {
        0..60 => "just now".to_string(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..7200 => "1 hour ago".to_string(),
        7200..86400 => format!("{} hours ago", secs / 3600),
        86400..172800 => "1 day ago".to_string(),
        _ => format!("{} days ago", secs / 86400),
    }
}

impl eframe::App for LauncherApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        crate::keys::filter_input(ctx, raw_input);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive(ctx);
        self.follow_system_look(ctx);
        // egui gives window sizes in its own points, which grow with the text size: at 200% the
        // window would open at 1600 by 1200 and could never be made smaller, and at 300% it would
        // be wider than most screens. So the sizes are divided by the text size, here and each
        // time it changes (1.4.4).
        let zoom = ctx.zoom_factor();
        if self.sized_for_zoom.is_none_or(|z| (z - zoom).abs() > 0.001) {
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(WINDOW_SIZE / zoom));
            if self.sized_for_zoom.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(WINDOW_SIZE / zoom));
            }
            self.sized_for_zoom = Some(zoom);
        }
        let pixels = ctx.content_rect().size() * ctx.pixels_per_point();
        if (pixels - self.logged_size).length() > 1.0 {
            self.logged_size = pixels;
            log::line(format!("window: {:.0} by {:.0} pixels, text size {:.0} percent", pixels.x, pixels.y, zoom * 100.0));
        }
        self.sync_shortcut_icons();
        // Ctrl and plus, minus or 0 are egui's own zoom keys: take what they set, keep it within
        // 75–300%, save it, and announce it, as the Text size setting does. The system's text size
        // is on top of it, so it is taken out first.
        let zoom = ctx.zoom_factor() / self.text_scale();
        if (zoom - self.settings.zoom).abs() > 0.001 {
            self.set_zoom(ctx, zoom);
        }
        self.tray_commands(ctx);
        if !self.checking && self.jobs.is_empty() && self.check_due() {
            log::line("check: scheduled check");
            self.start_check(ctx, true);
        }
        ctx.request_repaint_after(Duration::from_secs(30));
        let zoom = ctx.zoom_factor() / self.text_scale();
        if (zoom - self.settings.zoom).abs() > 0.001 {
            self.settings.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            self.save_settings();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.settings.keep_in_tray && self.hooks.has_tray {
            if !(on_wayland() && self.hooks.closed_to_tray.is_some()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            self.put_away(ctx);
        }
        let updates = self.updates().len();
        if self.last_update_count != Some(updates) {
            self.last_update_count = Some(updates);
            if let Some(on_updates) = &self.hooks.on_updates {
                on_updates(updates);
            }
        }
        // Announce how many apps match once typing pauses.
        if let Some(at) = self.search_changed
            && at.elapsed() >= Duration::from_millis(700)
        {
            self.search_changed = None;
            let count = self.visible_ids().len();
            let text = if self.search.trim().is_empty() {
                format!("Showing all {count} apps.")
            } else {
                format!("{count} {} match “{}”.", if count == 1 { "app" } else { "apps" }, self.search.trim())
            };
            self.set_status(text);
        }
        if self.search_changed.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = theme::Tokens::get(&ctx);
        ctx.accesskit_node_builder(egui::accesskit_root_id(), |node| node.set_label(blindcraft_core::catalog::LAUNCHER_NAME));
        // The header bar, a hairline under it.
        let header_has_search = egui::Panel::top("header")
            .frame(egui::Frame::new().fill(t.top_bar).stroke(egui::Stroke::new(1.0, t.border_top_bar_edge)))
            .exact_size(crate::chrome::header_height(&ctx, ctx.content_rect().width()))
            .resizable(false)
            .show(ui, |ui| {
                // The header is the window's banner landmark (1.3.1, 2.4.1).
                crate::a11y::landmark(ui, egui::accesskit::Role::Banner, "Header");
                // While an app's details are open the panel is modal: the header can't be reached (2.4.3).
                let details_open = matches!(self.screen, Screen::Details { .. } | Screen::NvdaDetails { .. });
                ui.add_enabled_ui(!details_open, |ui| self.header(ui)).inner
            })
            .inner;
        // The footer bar's place at the bottom. egui needs the panel before the page, but its
        // contents are drawn after the page (below), so Tab and the screen reader reach the
        // header, the page, then the footer (1.3.2, 2.4.3).
        let footer_rect = egui::Panel::bottom("footer")
            .frame(egui::Frame::new().fill(t.bg))
            .exact_size(crate::chrome::FOOTER_H.max(ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::unique("footer-text-height"))).unwrap_or(0.0) + 18.0))
            .resizable(false)
            .show(ui, |ui| {
                let rect = ui.max_rect();
                ui.allocate_rect(rect, egui::Sense::hover());
                rect
            })
            .inner;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
            let room = ui.available_rect_before_wrap();
            let pad = crate::chrome::side_padding(room.width());
            let rail = egui::Rect::from_min_max(egui::pos2(room.left() + pad, room.top()), egui::pos2(room.right() - pad, room.bottom()));
            let name = match (&self.screen, self.page) {
                (Screen::Details { .. }, _) => "App details",
                (Screen::NvdaDetails { .. }, _) => "Add-on details",
                (Screen::Settings(_), _) => "Settings",
                (Screen::Catalog, Page::Apps) => "Apps",
                (Screen::Catalog, Page::Fonts) => "Fonts",
                (Screen::Catalog, Page::Nvda) => "NVDA add-ons",
                (Screen::Catalog, Page::Nightly) => "Nightly",
            };
            ui.scope_builder(egui::UiBuilder::new().max_rect(room).accessibility_role(egui::accesskit::Role::Main).accessibility_label(name), |ui| {
                match self.screen.clone() {
                    Screen::Catalog => match self.page {
                        Page::Apps => self.apps_page(ui, room, rail, header_has_search),
                        Page::Fonts => {
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                                if !header_has_search {
                                    ui.add_space(16.0);
                                    self.search_field(ui, ui.available_width());
                                }
                                ui.add_space(if header_has_search { 24.0 } else { 12.0 });
                                self.fonts_page(ui);
                            });
                        }
                        Page::Nvda => {
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                                if !header_has_search {
                                    ui.add_space(16.0);
                                    self.search_field(ui, ui.available_width());
                                }
                                ui.add_space(if header_has_search { 24.0 } else { 12.0 });
                                self.nvda_page(ui);
                            });
                        }
                        Page::Nightly => {
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                                ui.add_space(24.0);
                                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.nightly_page(ui));
                            });
                        }
                    },
                    // The details panel is drawn over the Apps page.
                    Screen::Details { id, tab } => {
                        // The page behind the panel takes no clicks or focus, so Tab stays in the
                        // panel (2.4.3); it is dimmed under the panel's scrim, and hidden from the
                        // screen reader, which meets only the panel (1.3.2, 4.1.2).
                        let behind = ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::GenericContainer), |ui| {
                            ui.add_enabled_ui(false, |ui| self.apps_page(ui, room, rail, header_has_search));
                        });
                        ui.ctx().accesskit_node_builder(behind.response.id, |node| node.set_hidden());
                        self.details_page(ui, room, &id, tab);
                    }
                    // An add-on's details, over the NVDA page, the same way.
                    Screen::NvdaDetails { key } => {
                        let behind = ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::GenericContainer), |ui| {
                            ui.add_enabled_ui(false, |ui| {
                                ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                                    ui.add_space(24.0);
                                    self.nvda_page(ui);
                                });
                            });
                        });
                        ui.ctx().accesskit_node_builder(behind.response.id, |node| node.set_hidden());
                        self.nvda_details(ui, room, &key);
                    }
                    Screen::Settings(section) => {
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                            ui.add_space(20.0);
                            self.settings_page(ui, section);
                        });
                    }
                }
            });
        });
        egui::Area::new(egui::Id::unique("footer-content"))
            .fixed_pos(footer_rect.min)
            .constrain(false)
            .order(egui::Order::Background)
            .show(&ctx, |ui| {
                let inner = footer_rect.shrink2(egui::vec2(20.0, 0.0));
                ui.set_min_size(inner.size() + egui::vec2(40.0, 0.0));
                let details_open = matches!(self.screen, Screen::Details { .. } | Screen::NvdaDetails { .. });
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .accessibility_role(egui::accesskit::Role::ContentInfo)
                        .accessibility_label("Status"),
                    // The footer's link can't be reached while an app's details are open (2.4.3).
                    |ui| ui.add_enabled_ui(!details_open, |ui| self.footer(ui)),
                );
            });
        self.dialogs(&ctx);
        crate::keys::restore_after_escape(&ctx, self.focus.is_some());
        // The window title names what's shown, so the screen reader says where you are (2.4.2).
        let place = match (&self.screen, self.page) {
            (Screen::Details { id, .. }, _) => format!("{} details", self.app_name(id)),
            (Screen::NvdaDetails { key }, _) => format!("{} details", self.nvda.name_of(key)),
            (Screen::Settings(s), _) => format!("Settings, {}", s.label()),
            (Screen::Catalog, Page::Apps) => "Apps".to_string(),
            (Screen::Catalog, Page::Fonts) => "Fonts".to_string(),
            (Screen::Catalog, Page::Nvda) => "NVDA add-ons".to_string(),
            (Screen::Catalog, Page::Nightly) => "Nightly".to_string(),
        };
        let title = format!("{place} – {}", blindcraft_core::catalog::LAUNCHER_NAME);
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        // A focus target whose control never appears (the item left the list) is dropped, so it
        // can't pull focus somewhere unexpected later (2.4.3).
        if self.focus.is_some() {
            self.focus_frames += 1;
            if self.focus_frames > 30 {
                log::line(format!("focus: {:?} never appeared; dropped", self.focus));
                self.focus = None;
                self.focus_frames = 0;
            }
        } else {
            self.focus_frames = 0;
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for job in self.jobs.values() {
            if let Job::Downloading { cancel, .. } = job {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        log::line("window closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_note_says_what_happened() {
        use blindcraft_native::github::Catalog;
        let now = 1_766_100_000;
        let at = chrono::TimeZone::timestamp_opt(&chrono::Local, now - 8 * 3600, 0).single();
        let current = Catalog { stale: false, checked_at: at, ..Catalog::default() };
        assert_eq!(stale_note(&current, now), "");
        // GitHub reached, but the catalog it had is 8 hours old (the builder ran late).
        let old = Catalog { stale: true, checked_at: at, ..Catalog::default() };
        assert_eq!(stale_note(&old, now), " The app list was last updated 8 hours ago, so a newer release may not show yet.");
        let offline = Catalog { stale: true, offline: true, checked_at: at, ..Catalog::default() };
        assert_eq!(stale_note(&offline, now), " GitHub could not be reached, so some of this is from the last check.");
    }

    #[test]
    fn dates_and_ages() {
        assert_eq!(date_text("2026-11-29T17:40:05Z"), "Nov 29, 2026");
        assert_eq!(date_text(""), "");
        assert_eq!(ago_text(100, 130), "just now");
        assert_eq!(ago_text(0, 660), "11 min ago");
        assert_eq!(ago_text(0, 3 * 3600), "3 hours ago");
        assert_eq!(ago_text(0, 3 * 86400), "3 days ago");
    }
}
