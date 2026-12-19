//! BlindCraft Launcher as an MCP (Model Context Protocol) server: `blindcraft-launcher --mcp`
//! speaks JSON-RPC 2.0 over standard input and output, one message per line, as ScanCraft,
//! TagCraft and BrailleCraft do. AI assistants (Claude Code, Claude Desktop and other MCP clients)
//! can list the apps, check for updates, install, update, open and uninstall them, and search,
//! install and remove fonts, with the same steps the window uses: every download is checked
//! against its SHA-256 before it is installed, and an app that is running is never replaced or
//! removed. Nothing but protocol messages is written to stdout; each step is logged with its time
//! in the launcher's log.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use blindcraft_core::release::human_size;
use blindcraft_core::{Arch, Os, Release, Version, platform};
use blindcraft_native::github::{self, AppRelease, Catalog};
use blindcraft_native::http::Client;
use blindcraft_native::records::Record;
use blindcraft_native::{detect, download, install, launch, log, paths};

use crate::settings::{Channel, Settings};

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Release notes longer than this are cut in `app_details`.
const NOTES_MAX: usize = 6000;

fn tool_list() -> Value {
    let app_prop = json!({"type": "string", "description": "The app's id or name, as list_apps shows it (e.g. \"tagcraft\" or \"TagCraft\")"});
    let mut list = vec![
        json!({"name": "list_apps", "description": "Every app the launcher offers: id, name, publisher, installed version, latest version and status (Not installed, Update available, Up to date, No build for this computer, Coming soon).", "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "app_details", "description": "One app: description, publisher, GitHub page, latest release with its date and notes, the download for this computer, and the installed copy (version, how it was installed, where).", "inputSchema": {"type": "object", "properties": {"app": app_prop}, "required": ["app"]}}),
        json!({"name": "check_for_updates", "description": "Ask GitHub for the latest versions now, and list the apps with an update.", "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "install_app", "description": "Install an app: download the build for this computer, check its SHA-256, install it (for this user, no administrator needed). Installs the latest release, the version the app is held at, or `version` when given. Takes as long as the download.", "inputSchema": {"type": "object", "properties": {"app": app_prop, "version": {"type": "string", "description": "A release's version or tag, e.g. 0.1.0 (default: the latest)"}}, "required": ["app"]}}),
        json!({"name": "update_app", "description": "Update an installed app to its latest release. Refused while the app is running.", "inputSchema": {"type": "object", "properties": {"app": app_prop}, "required": ["app"]}}),
        json!({"name": "update_all", "description": "Update every installed app that has a newer release.", "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "open_app", "description": "Open an installed app, with its launch options.", "inputSchema": {"type": "object", "properties": {"app": app_prop}, "required": ["app"]}}),
        json!({"name": "uninstall_app", "description": "Remove an installed app from this computer. Refused while it runs. Needs confirm: true, after the person has agreed.", "inputSchema": {"type": "object", "properties": {"app": app_prop, "confirm": {"type": "boolean", "description": "Must be true: the person agreed to remove the app"}}, "required": ["app", "confirm"]}}),
        json!({"name": "search_fonts", "description": "Search the Google Fonts and Noto fonts the Craft apps share, by name or designer: name, category, styles, source, designer, licence, size and whether it is installed.", "inputSchema": {"type": "object", "properties": {"query": {"type": "string", "description": "Part of a font's name or its designer (empty: all)"}, "installed_only": {"type": "boolean"}, "limit": {"type": "integer", "description": "Most fonts listed (default 25)"}}}}),
        json!({"name": "install_font", "description": "Install a font family from the shared font store (checked against its SHA-256), for every program or for the Craft apps only, as Settings > Fonts says.", "inputSchema": {"type": "object", "properties": {"family": {"type": "string", "description": "The family's name as search_fonts shows it, e.g. \"Figtree\""}}, "required": ["family"]}}),
        json!({"name": "remove_font", "description": "Remove a font family installed from the font store. Needs confirm: true, after the person has agreed.", "inputSchema": {"type": "object", "properties": {"family": {"type": "string"}, "confirm": {"type": "boolean", "description": "Must be true: the person agreed to remove the font"}}, "required": ["family", "confirm"]}}),
    ];
    for t in &mut list {
        t["inputSchema"]["additionalProperties"] = json!(false);
    }
    Value::Array(list)
}

/// Where an app stands, in the words the window uses.
fn status_words(entry: &AppRelease, record: Option<&Record>, held: bool, choice: bool) -> &'static str {
    match (&entry.release, record) {
        (None, Some(_)) => "Installed",
        (None, None) if entry.no_release => "Coming soon",
        (None, None) if entry.error.is_some() => "Latest version not known",
        (None, None) => "Checking",
        (Some(r), Some(rec)) => {
            if !held && choice && newer(r, rec) {
                "Update available"
            } else {
                "Up to date"
            }
        }
        (Some(_), None) if !choice => "No build for this computer",
        (Some(_), None) => "Not installed",
    }
}

/// Whether `release` is newer than the installed copy.
fn newer(release: &Release, record: &Record) -> bool {
    match (release.version.as_ref(), record.version.as_deref().and_then(Version::parse)) {
        (Some(latest), Some(have)) => *latest > have,
        _ => false,
    }
}

/// The fonts, once read.
struct FontState {
    store: Arc<dyn craft_font_manager::store::Installer>,
    index: craft_font_manager::index::Index,
    rows: Vec<crate::fonts::Row>,
}

pub(crate) struct Server {
    settings: Settings,
    client: Client,
    catalog: Option<Catalog>,
    installed: BTreeMap<String, Record>,
    os: Option<Os>,
    arch: Option<Arch>,
    fonts: Option<FontState>,
}

impl Server {
    pub(crate) fn new() -> Self {
        let settings = Settings::load();
        paths::set_install_folder(settings.install_folder.as_deref().map(std::path::PathBuf::from));
        paths::set_install_for_everyone(settings.install_for_everyone);
        let client = Client::with_proxy(paths::cache_dir(), settings.proxy.as_deref());
        Self { settings, client, catalog: None, installed: BTreeMap::new(), os: Os::current(), arch: Arch::current(), fonts: None }
    }

    /// Reads the list of apps and their releases from GitHub (saved answers stand in when it
    /// can't be asked, and answers from the last hour stand unless `asked`), and what is
    /// installed. It shares the window's GitHub budget: both keep it in the same folder.
    fn check(&mut self, asked: bool) {
        log::line("mcp: checking GitHub for the apps and their releases");
        let check = github::Check { asked, installed: blindcraft_native::records::load().keys().cloned().collect() };
        let mut catalog = github::fetch_catalog(&self.client, &check);
        let default_beta = self.settings.channel == Channel::Beta;
        let overrides: BTreeMap<String, bool> = self.settings.app_channels.iter().map(|(id, ch)| (id.clone(), *ch == Channel::Beta)).collect();
        github::apply_beta(&self.client, &mut catalog, default_beta, &overrides, &check);
        let apps: Vec<_> = catalog.apps.iter().map(|a| a.app.clone()).collect();
        self.installed = detect::scan(&apps);
        log::line(format!("mcp: {} apps, {} installed", catalog.apps.len(), self.installed.len()));
        self.catalog = Some(catalog);
    }

    fn catalog(&mut self) -> &Catalog {
        if self.catalog.is_none() {
            self.check(false);
        }
        self.catalog.as_ref().expect("checked above")
    }

    /// The app named by `args["app"]`: its id, or its name in any case.
    fn find(&mut self, args: &Value) -> Result<AppRelease, String> {
        let wanted = args["app"].as_str().ok_or("app is required: an id or name from list_apps")?.trim().to_lowercase();
        let catalog = self.catalog();
        catalog
            .apps
            .iter()
            .find(|e| e.app.id == wanted || e.app.name.to_lowercase() == wanted || e.app.repo.to_lowercase().ends_with(&format!("/{wanted}")))
            .cloned()
            .ok_or_else(|| format!("No app is called {wanted}. list_apps shows every app."))
    }

    fn choice(&self, release: &Release) -> Option<(blindcraft_core::Asset, blindcraft_core::platform::FileInfo)> {
        let (os, arch) = (self.os?, self.arch?);
        platform::pick_with(&release.assets, os, arch, &install::available_kinds(os)).map(|(a, i)| (a.clone(), i))
    }

    fn line_for(&self, e: &AppRelease) -> String {
        let record = self.installed.get(&e.app.id);
        let held = self.settings.pinned_versions.contains_key(&e.app.id);
        let choice = e.release.as_ref().and_then(|r| self.choice(r)).is_some();
        let status = status_words(e, record, held, choice);
        let installed = match record {
            Some(r) => format!("Installed {}", r.version.as_deref().unwrap_or("(version not known)")),
            None => "Not installed".to_string(),
        };
        let latest = e.release.as_ref().map_or_else(|| "no release yet".to_string(), |r| format!("latest {}", r.version_text()));
        let status = if record.is_none() && status == "Not installed" { String::new() } else { format!(" {status}.") };
        format!("{} (id {}), by {}. {installed}, {latest}.{status}", e.app.name, e.app.id, e.app.publisher)
    }

    fn list_apps(&mut self) -> String {
        self.catalog();
        let catalog = self.catalog.as_ref().expect("read above");
        let mut out: Vec<String> = catalog.apps.iter().map(|e| self.line_for(e)).collect();
        if let Some(err) = &catalog.list_error {
            out.push(format!("Note: the live list of apps could not be read, so the built-in list is shown. {err}"));
        }
        out.join("\n")
    }

    fn app_details(&mut self, args: &Value) -> Result<String, String> {
        let e = self.find(args)?;
        let mut out = vec![self.line_for(&e)];
        if !e.app.description.is_empty() {
            out.push(format!("Description: {}", e.app.description));
        }
        out.push(format!("GitHub: {}", e.app.repo_url()));
        match &e.release {
            Some(r) => {
                let date = crate::app::date_text(&r.published_at);
                out.push(format!("Latest release: {}{}", r.version_text(), if date.is_empty() { String::new() } else { format!(", released {date}") }));
                match self.choice(r) {
                    Some((asset, info)) => out.push(format!("Download for this computer: {} ({}), {}", asset.name, info.kind, human_size(asset.size))),
                    None => out.push("Download for this computer: none in this release.".into()),
                }
                let notes = r.notes.trim();
                if !notes.is_empty() {
                    let cut: String = notes.chars().take(NOTES_MAX).collect();
                    out.push(format!("Release notes:\n{cut}{}", if cut.len() < notes.len() { "\n…(cut)" } else { "" }));
                }
            }
            None => out.push("No release published yet.".into()),
        }
        if let Some(rec) = self.installed.get(&e.app.id) {
            out.push(format!(
                "Installed: {} ({}){}",
                rec.version.as_deref().unwrap_or("version not known"),
                rec.how.describe(),
                if rec.by_launcher { ", by the launcher" } else { ", found on this computer" }
            ));
        }
        if let Some(tag) = self.settings.pinned_versions.get(&e.app.id) {
            out.push(format!("Held at version {tag}: not updated past it."));
        }
        Ok(out.join("\n"))
    }

    fn check_for_updates(&mut self) -> String {
        self.check(true);
        let catalog = self.catalog.as_ref().expect("checked above");
        let updates: Vec<String> = catalog
            .apps
            .iter()
            .filter(|e| status_words(e, self.installed.get(&e.app.id), self.settings.pinned_versions.contains_key(&e.app.id), e.release.as_ref().and_then(|r| self.choice(r)).is_some()) == "Update available")
            .map(|e| self.line_for(e))
            .collect();
        let mut text = if updates.is_empty() { "Checked: every installed app is up to date.".to_string() } else { format!("Checked. Updates:\n{}", updates.join("\n")) };
        text.push_str(&crate::app::stale_note(catalog, chrono::Local::now().timestamp()));
        if let Some(until) = self.client.held_until() {
            text.push_str(&format!("\nGitHub's limit was reached; saved answers are shown. The next check can run at {}.", until.format("%H:%M")));
        }
        text
    }

    /// The release `version` names (a version or a tag), from every release of the app.
    fn release_named(&self, e: &AppRelease, version: &str) -> Result<Release, String> {
        let list = github::all_releases(&self.client, &e.app).map_err(|err| format!("The releases of {} could not be read: {err}", e.app.name))?;
        let want = Version::parse(version);
        list.into_iter()
            .find(|r| r.tag == version || (want.is_some() && r.version == want))
            .ok_or_else(|| format!("{} has no release {version}.", e.app.name))
    }

    /// Downloads, checks and installs `release` of `e`, waiting for it to finish.
    fn install_release(&mut self, e: &AppRelease, release: &Release) -> Result<String, String> {
        let (asset, info) = self.choice(release).ok_or_else(|| format!("{} {} has no build the launcher can install on this computer.", e.app.name, release.version_text()))?;
        let previous = self.installed.get(&e.app.id).cloned();
        let verb = if previous.is_some() { "updated" } else { "installed" };
        log::line(format!("mcp: downloading {} ({})", asset.name, human_size(asset.size)));
        let started = Instant::now();
        let mut last = Instant::now();
        let file = download::download(&self.client, &asset, &paths::downloads_dir(), &AtomicBool::new(false), |done, total| {
            if last.elapsed() >= Duration::from_secs(5) {
                last = Instant::now();
                log::line(format!("mcp: downloaded {} of {}", human_size(done), human_size(total)));
            }
        })
        .map_err(|err| format!("{} was not {verb}: {err}", e.app.name))?;
        log::line(format!("mcp: downloaded and checked in {}s; installing", started.elapsed().as_secs()));
        let version = release.version_text();
        let result = install::install(&e.app, &version, &file, info, previous.as_ref());
        let _ = std::fs::remove_file(&file);
        let apps: Vec<_> = self.catalog.as_ref().map(|c| c.apps.iter().map(|a| a.app.clone()).collect()).unwrap_or_default();
        self.installed = detect::scan(&apps);
        result.map(|rec| format!("{} {version} is {verb} ({}).", e.app.name, rec.how.describe())).map_err(|err| format!("{} was not {verb}: {err}", e.app.name))
    }

    fn install_app(&mut self, args: &Value) -> Result<String, String> {
        let e = self.find(args)?;
        let release = match args["version"].as_str().map(str::trim).filter(|v| !v.is_empty()) {
            Some(version) => self.release_named(&e, version)?,
            None => match self.settings.pinned_versions.get(&e.app.id).cloned() {
                Some(tag) => self.release_named(&e, &tag)?,
                None => e.release.clone().ok_or_else(|| format!("{} has no release to install.", e.app.name))?,
            },
        };
        self.install_release(&e, &release)
    }

    fn update_app(&mut self, args: &Value) -> Result<String, String> {
        let e = self.find(args)?;
        let record = self.installed.get(&e.app.id).cloned().ok_or_else(|| format!("{} is not installed. install_app installs it.", e.app.name))?;
        if let Some(tag) = self.settings.pinned_versions.get(&e.app.id) {
            return Ok(format!("{} is held at version {tag}, so it is not updated. Choose version in the launcher lets it follow the latest release again.", e.app.name));
        }
        let release = e.release.clone().ok_or_else(|| format!("{} has no release.", e.app.name))?;
        if !newer(&release, &record) {
            return Ok(format!("{} {} is up to date.", e.app.name, record.version.as_deref().unwrap_or("")));
        }
        self.install_release(&e, &release)
    }

    fn update_all(&mut self) -> String {
        self.catalog();
        let apps: Vec<AppRelease> = self.catalog.as_ref().map(|c| c.apps.clone()).unwrap_or_default();
        let mut out = Vec::new();
        for e in apps {
            let Some(record) = self.installed.get(&e.app.id).cloned() else { continue };
            let Some(release) = e.release.clone() else { continue };
            if self.settings.pinned_versions.contains_key(&e.app.id) || !newer(&release, &record) {
                continue;
            }
            out.push(match self.install_release(&e, &release) {
                Ok(t) | Err(t) => t,
            });
        }
        if out.is_empty() { "Every installed app is up to date.".to_string() } else { out.join("\n") }
    }

    fn open_app(&mut self, args: &Value) -> Result<String, String> {
        let e = self.find(args)?;
        let record = self.installed.get(&e.app.id).cloned().ok_or_else(|| format!("{} is not installed.", e.app.name))?;
        let options = self.settings.launch_options.get(&e.app.id).cloned().unwrap_or_default();
        launch::open_with(&record, &options).map_err(|err| format!("{} could not be opened: {err}", e.app.name))?;
        Ok(format!("{} is starting.", e.app.name))
    }

    fn uninstall_app(&mut self, args: &Value) -> Result<String, String> {
        let e = self.find(args)?;
        if args["confirm"].as_bool() != Some(true) {
            return Err(format!("Removing {} needs confirm: true. Ask the person first.", e.app.name));
        }
        let record = self.installed.get(&e.app.id).cloned().ok_or_else(|| format!("{} is not installed.", e.app.name))?;
        install::uninstall(&e.app, &record).map_err(|err| format!("{} was not removed: {err}", e.app.name))?;
        let apps: Vec<_> = self.catalog.as_ref().map(|c| c.apps.iter().map(|a| a.app.clone()).collect()).unwrap_or_default();
        self.installed = detect::scan(&apps);
        Ok(format!("{} is removed.", e.app.name))
    }

    // ---- fonts ----

    /// Reads the font indexes and marks the installed families, once (the scan waits up to a
    /// minute, with a line in the log every five seconds).
    fn fonts(&mut self) -> Result<&mut FontState, String> {
        if self.fonts.is_none() {
            use craft_font_manager::Catalog as FontCatalog;
            use craft_font_manager::store::{NoStore, SuiteStore};
            let catalog = Arc::clone(FontCatalog::global());
            let store: Arc<dyn craft_font_manager::store::Installer> = match SuiteStore::for_user(Arc::clone(&catalog)) {
                Some(store) => Arc::new(
                    store.with_default_preview_service(crate::fonts::DEFAULT_PREVIEW_SERVICE).with_default_network(craft_font_store::Network::On),
                ),
                None => Arc::new(NoStore),
            };
            log::line("mcp: reading the font indexes and scanning installed fonts");
            catalog.scan_in_background();
            let index = store.indexes().map_err(|e| format!("The list of fonts could not be read: {e}"))?;
            let started = Instant::now();
            let mut said = Instant::now();
            while !catalog.is_ready() {
                if started.elapsed() > Duration::from_secs(60) {
                    return Err("The installed fonts took over a minute to scan; try again shortly.".into());
                }
                if said.elapsed() >= Duration::from_secs(5) {
                    said = Instant::now();
                    log::line(format!("mcp: still scanning installed fonts ({}s)", started.elapsed().as_secs()));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let mut rows = crate::fonts::rows_of(&index);
            let groups = craft_font_manager::installed::group(&catalog.faces());
            let installed: std::collections::BTreeSet<String> = groups.iter().map(|g| g.name.to_lowercase()).collect();
            let families = store.store_families();
            for row in &mut rows {
                row.in_store = !crate::fonts::store_folder(families.clone(), &row.dir).is_empty();
                row.installed = row.in_store || installed.contains(&row.family.to_lowercase());
            }
            log::line(format!("mcp: {} font families, {} installed", rows.len(), rows.iter().filter(|r| r.installed).count()));
            self.fonts = Some(FontState { store, index, rows });
        }
        Ok(self.fonts.as_mut().expect("read above"))
    }

    fn search_fonts(&mut self, args: &Value) -> Result<String, String> {
        let needle = args["query"].as_str().unwrap_or("").trim().to_lowercase();
        let installed_only = args["installed_only"].as_bool().unwrap_or(false);
        let limit = args["limit"].as_u64().unwrap_or(25).clamp(1, 200) as usize;
        let fonts = self.fonts()?;
        let found: Vec<&crate::fonts::Row> = fonts
            .rows
            .iter()
            .filter(|r| !installed_only || r.installed)
            .filter(|r| needle.is_empty() || r.family.to_lowercase().contains(&needle) || r.designer.to_lowercase().contains(&needle))
            .collect();
        let mut out: Vec<String> = found
            .iter()
            .take(limit)
            .map(|r| {
                let mut parts = vec![r.family.clone()];
                if !r.category.is_empty() {
                    parts.push(r.category.clone());
                }
                parts.push(if r.styles == 1 { "1 style".into() } else { format!("{} styles", r.styles) });
                if r.variable {
                    parts.push("variable".into());
                }
                parts.push(r.source.clone());
                if !r.designer.is_empty() {
                    parts.push(format!("by {}", r.designer));
                }
                if !r.license.is_empty() {
                    parts.push(crate::fonts::license_name(&r.license).to_string());
                }
                if r.bytes > 0 {
                    parts.push(human_size(r.bytes));
                }
                parts.push(if r.in_store { "installed from the font store".into() } else if r.installed { "installed".into() } else { "not installed".into() });
                parts.join(" · ")
            })
            .collect();
        if found.len() > limit {
            out.push(format!("…and {} more; narrow the search or raise the limit.", found.len() - limit));
        }
        Ok(if out.is_empty() { "No fonts match.".to_string() } else { format!("{} {}.\n{}", found.len(), if found.len() == 1 { "font matches" } else { "fonts match" }, out.join("\n")) })
    }

    fn font_row(&mut self, args: &Value) -> Result<crate::fonts::Row, String> {
        let wanted = args["family"].as_str().ok_or("family is required")?.trim().to_lowercase();
        let fonts = self.fonts()?;
        fonts.rows.iter().find(|r| r.family.to_lowercase() == wanted).cloned().ok_or_else(|| format!("No font family is called {wanted}. search_fonts finds them."))
    }

    fn install_font(&mut self, args: &Value) -> Result<String, String> {
        let row = self.font_row(args)?;
        if row.installed {
            return Ok(format!("{} is already installed.", row.family));
        }
        if row.source_id.is_empty() {
            return Err(format!("{} is not in the font store.", row.family));
        }
        let fonts = self.fonts()?;
        if !fonts.store.downloads_allowed() {
            return Err("Font downloads are turned off (Settings > Fonts in the launcher).".into());
        }
        log::line(format!("mcp: installing font {}", row.family));
        let text = crate::fonts::install(&*fonts.store, &fonts.index, &row.source_id, &row.family, &row.dir)?;
        if let Some(r) = fonts.rows.iter_mut().find(|r| r.family == row.family) {
            r.installed = true;
            r.in_store = true;
        }
        Ok(text)
    }

    fn remove_font(&mut self, args: &Value) -> Result<String, String> {
        let row = self.font_row(args)?;
        if args["confirm"].as_bool() != Some(true) {
            return Err(format!("Removing {} needs confirm: true. Ask the person first.", row.family));
        }
        if !row.in_store {
            return Err(format!("{} was not installed from the font store, so it can't be removed here.", row.family));
        }
        let fonts = self.fonts()?;
        let folders = crate::fonts::store_folder(fonts.store.store_families(), &row.dir);
        log::line(format!("mcp: removing font {}", row.family));
        fonts
            .store
            .remove(&craft_font_manager::store::RemoveRequest::new(row.family.clone(), folders, true))
            .map_err(|e| format!("{} was not removed: {e}", row.family))?;
        if let Some(r) = fonts.rows.iter_mut().find(|r| r.family == row.family) {
            r.installed = false;
            r.in_store = false;
        }
        Ok(format!("{} removed.", row.family))
    }

    fn call(&mut self, name: &str, args: &Value) -> Result<String, String> {
        log::line(format!("mcp: tool {name}"));
        match name {
            "list_apps" => Ok(self.list_apps()),
            "app_details" => self.app_details(args),
            "check_for_updates" => Ok(self.check_for_updates()),
            "install_app" => self.install_app(args),
            "update_app" => self.update_app(args),
            "update_all" => Ok(self.update_all()),
            "open_app" => self.open_app(args),
            "uninstall_app" => self.uninstall_app(args),
            "search_fonts" => self.search_fonts(args),
            "install_font" => self.install_font(args),
            "remove_font" => self.remove_font(args),
            _ => Err(format!("There is no tool {name}.")),
        }
    }

    fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg["method"].as_str().unwrap_or("");
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().unwrap_or(VERSIONS[0]);
                let v = if VERSIONS.contains(&asked) { asked } else { VERSIONS[0] };
                Ok(json!({
                    "protocolVersion": v,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "blindcraft-launcher", "title": "BlindCraft Launcher", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "list_apps shows every app and where it stands; install_app, update_app, open_app and uninstall_app act on one, named by its id or name. Downloads are checked against their SHA-256 before they are installed, and a running app is never replaced or removed. uninstall_app and remove_font need confirm: true, so ask the person first. search_fonts and install_font work with the fonts the Craft apps share."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tool_list()})),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
                let (text, err) = match self.call(name, &args) {
                    Ok(t) => (t, false),
                    Err(e) => (e, true),
                };
                Ok(json!({"content": [{"type": "text", "text": text}], "isError": err}))
            }
            m if m.starts_with("notifications/") => return None,
            _ => Err((-32601, format!("Method not found: {method}"))),
        };
        let id = id?; // a message without an id is a notification: no answer
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}),
        })
    }
}

/// Answers one line of input (used by the server loop and the tests).
fn answer(server: &mut Server, line: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(line) {
        Ok(Value::Array(batch)) => {
            let out: Vec<Value> = batch.iter().filter_map(|m| server.handle(m)).collect();
            (!out.is_empty()).then_some(Value::Array(out))
        }
        Ok(m) => server.handle(&m),
        Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}})),
    }
}

/// Runs the server until standard input closes.
pub fn run() {
    log::line("mcp: server started (stdio)");
    let mut server = Server::new();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    eprintln!("BlindCraft Launcher MCP server ready (stdio).");
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(e) => {
                log::line(format!("mcp: the input could not be read: {e}"));
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(&mut server, &line)
            && writeln!(stdout, "{reply}").and_then(|()| stdout.flush()).is_err()
        {
            break;
        }
    }
    log::line("mcp: server stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(s: &mut Server, v: Value) -> Value {
        answer(s, &v.to_string()).expect("an answer")
    }

    /// A session that needs no network: the protocol, the tool list, and the refusals that
    /// protect the person (removing without confirm).
    #[test]
    fn mcp_session_speaks_the_protocol() {
        let mut s = Server {
            settings: Settings::default(),
            client: Client::new(std::env::temp_dir().join("blindcraft-mcp-test-cache")),
            catalog: Some(Catalog { apps: vec![], list_error: None, stale: false, offline: false, checked_at: None }),
            installed: BTreeMap::new(),
            os: Os::current(),
            arch: Arch::current(),
            fonts: None,
        };
        let init = ask(&mut s, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}));
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(init["result"]["serverInfo"]["name"], "blindcraft-launcher");
        assert!(answer(&mut s, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let tools = ask(&mut s, json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        for want in ["list_apps", "app_details", "check_for_updates", "install_app", "update_app", "update_all", "open_app", "uninstall_app", "search_fonts", "install_font", "remove_font"] {
            assert!(names.contains(&want), "{want} missing from {names:?}");
        }
        let missing = ask(&mut s, json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "open_app", "arguments": {"app": "nothing-like-this"}}}));
        assert_eq!(missing["result"]["isError"], true);
        let unknown_tool = ask(&mut s, json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "format_disk", "arguments": {}}}));
        assert_eq!(unknown_tool["result"]["isError"], true);
        let unknown = ask(&mut s, json!({"jsonrpc": "2.0", "id": 5, "method": "nope"}));
        assert_eq!(unknown["error"]["code"], -32601);
        let bad = answer(&mut s, "{not json").unwrap();
        assert_eq!(bad["error"]["code"], -32700);
        let ping = ask(&mut s, json!({"jsonrpc": "2.0", "id": 6, "method": "ping"}));
        assert_eq!(ping["result"], json!({}));
    }

    #[test]
    fn removing_needs_confirm() {
        let app = blindcraft_core::catalog::builtin().remove(0);
        let entry = AppRelease { app, release: None, error: None, stale: false, no_release: false };
        let mut s = Server {
            settings: Settings::default(),
            client: Client::new(std::env::temp_dir().join("blindcraft-mcp-test-cache")),
            catalog: Some(Catalog { apps: vec![entry], list_error: None, stale: false, offline: false, checked_at: None }),
            installed: BTreeMap::new(),
            os: Os::current(),
            arch: Arch::current(),
            fonts: None,
        };
        let r = s.call("uninstall_app", &json!({"app": "scancraft"}));
        assert!(r.unwrap_err().contains("confirm: true"));
        let r = s.call("uninstall_app", &json!({"app": "ScanCraft", "confirm": true}));
        assert!(r.unwrap_err().contains("not installed"));
    }

    #[test]
    fn status_words_follow_the_window() {
        let app = blindcraft_core::catalog::builtin().remove(0);
        let release = |v: &str| Release {
            tag: format!("v{v}"),
            version: Version::parse(v),
            name: String::new(),
            notes: String::new(),
            page_url: String::new(),
            published_at: String::new(),
            prerelease: false,
            assets: Vec::new(),
        };
        let rec = |v: &str| Record {
            id: "scancraft".into(),
            version: Some(v.into()),
            how: blindcraft_native::records::How::AppImage { file: "/x".into() },
            shortcut: None,
            by_launcher: true,
            installed_at: None,
        };
        let e = AppRelease { app, release: Some(release("0.2.0")), error: None, stale: false, no_release: false };
        assert_eq!(status_words(&e, Some(&rec("0.1.0")), false, true), "Update available");
        assert_eq!(status_words(&e, Some(&rec("0.1.0")), true, true), "Up to date");
        assert_eq!(status_words(&e, Some(&rec("0.2.0")), false, true), "Up to date");
        assert_eq!(status_words(&e, None, false, true), "Not installed");
        assert_eq!(status_words(&e, None, false, false), "No build for this computer");
    }
}
