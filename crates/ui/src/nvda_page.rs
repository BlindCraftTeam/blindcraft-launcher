//! The NVDA page: the NVDA Add-on Store's add-ons, and add-ons from GitHub repositories, sorted
//! into the categories in `nvda.md`, with Install, Update and Remove. Add-ons go straight into
//! NVDA's own `addons` folder (see `blindcraft_native::nvda`). While NVDA runs, changes wait for
//! its next start, and the page offers to restart it.
//!
//! Everything is in words: each add-on is a list item with a heading, its details as text, and
//! buttons named after it ("Install Clock").

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{RichText, Ui, UiBuilder};
use serde_json::Value;

use blindcraft_core::nvda_list::{self, Category};
use blindcraft_core::release::Asset;
use blindcraft_native::http::{Client, HttpError};
use blindcraft_native::nvda::{self, Fetched, Installed, Nvda, Status, When};
use blindcraft_native::{download, log, paths};

use crate::app::{Dialog, FocusTarget, LauncherApp, Screen};
use crate::settings::PageView;
use crate::theme;
use crate::widgets::{self, Kind};

/// How long after the last keystroke or filter change the number of matches is announced.
const ANNOUNCE_AFTER: Duration = Duration::from_millis(700);
/// How often NVDA's add-ons folder is read again while the page shows (NVDA finishes staged
/// changes when it restarts, and its own store can change the folder too).
const RESCAN: Duration = Duration::from_secs(3);
/// The longest description shown on the page.
const DESCRIPTION_CHARS: usize = 300;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    #[default]
    All,
    Installed,
    Updates,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    Install,
    Update,
    Remove,
    /// Save the `.nvda-addon` file to the Downloads folder (NVDA isn't installed here).
    Download,
}

impl Work {
    fn doing(self) -> &'static str {
        match self {
            Self::Install => "Installing…",
            Self::Update => "Updating…",
            Self::Remove => "Removing…",
            Self::Download => "Downloading…",
        }
    }
}

/// Where an add-on comes from.
#[derive(Clone, Debug)]
enum Source {
    /// The NVDA Add-on Store: its entry in the store's list.
    Store(usize),
    /// The latest release of a GitHub repository (`owner/repo`), listed in `nvda.md`.
    GitHub {
        repo: String,
        /// The release's `.nvda-addon` file.
        asset: Option<Asset>,
        /// Its entry in the NVDA Add-on Store's form, from the catalog: its manifest's name,
        /// description, author and versions, so it is shown as a store add-on is.
        entry: Option<Value>,
        /// Why it can't be installed, when it can't.
        problem: Option<String>,
    },
}

/// One add-on the page offers.
#[derive(Clone, Debug)]
struct Row {
    /// The store's `addonId`; empty for a GitHub add-on, whose ID is known once it is installed.
    id: String,
    name: String,
    publisher: String,
    description: String,
    version: String,
    /// Its category in `nvda.md`; empty when the file doesn't list it.
    category: String,
    /// For a GitHub add-on that the installed NVDA may not run: "not tested with NVDA 2026.3.3",
    /// or "needs NVDA 2027.1 or newer". (The store's list for that NVDA holds only add-ons it runs.)
    untested: Option<String>,
    source: Source,
}

impl Row {
    /// What names this row's job and focus: the store ID, or the repository.
    fn key(&self) -> String {
        match &self.source {
            Source::Store(_) => self.id.clone(),
            Source::GitHub { repo, .. } => format!("github:{repo}"),
        }
    }
}

/// What the page reads when it first opens, on a thread.
struct Loaded {
    nvda: Option<Nvda>,
    /// The installed NVDA's version, which picks the store's list.
    version: Option<String>,
    list: Fetched<Vec<Value>>,
    categories: Vec<Category>,
    rows: Vec<Row>,
}

pub(crate) struct NvdaAddons {
    load: Option<Receiver<Result<Loaded, String>>>,
    loaded: Option<Loaded>,
    error: Option<String>,
    installed: Vec<Installed>,
    /// The add-ons installed from GitHub: their repositories, by ID.
    sources: BTreeMap<String, String>,
    scanned: Option<Instant>,
    section: Section,
    pub(crate) query: String,
    category: String,
    changed: Option<Instant>,
    /// The row's key, the work and its result.
    job: Option<(String, Work, Receiver<Result<String, String>>)>,
    /// The add-on selected in the list view (its row key).
    selected: Option<String>,
    /// The list view had focus last frame: focus sent to the selected add-on's buttons by an
    /// action started there (a shortcut, a job finishing, a dialog closing) comes back to it.
    list_focused: bool,
    /// The order of the add-ons, as the Apps page's column headings and Sort choice set it.
    sort: AddonSort,
    /// Check for updates was pressed: the next read asks the store now, not the saved list.
    reload: bool,
    /// Update all: the add-ons still to update, one after another.
    queue: std::collections::VecDeque<String>,
    /// Where focus goes when the running job finishes; none for one Update all started.
    job_focus: Option<FocusTarget>,
    /// Check for updates is reading the store again; said when it's done.
    checking: bool,
    /// The Update all button, so focus can move to Check for updates when it goes away.
    update_all_id: Option<egui::Id>,
}

/// Where an add-on's buttons are: in the list (table or card) or in its details panel. Each has
/// its own focus targets, so focus goes back to the button that was used (2.4.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Where {
    List,
    Panel,
    /// Under the list view, acting on the selected add-on, each with an Alt shortcut. Its focus
    /// targets are the table's and cards' (only one view shows at a time).
    ListView,
}

impl Where {
    fn action(self, key: &str) -> FocusTarget {
        FocusTarget::Named(match self {
            Self::List | Self::ListView => format!("nvda:{key}"),
            Self::Panel => format!("nvda-panel:{key}"),
        })
    }

    fn menu(self, key: &str) -> FocusTarget {
        FocusTarget::Named(match self {
            Self::List | Self::ListView => format!("nvda-menu:{key}"),
            Self::Panel => format!("nvda-panel-menu:{key}"),
        })
    }
}

/// The add-on's details button in the list (its name in the table, the whole card).
fn details_target(key: &str) -> FocusTarget {
    FocusTarget::Named(format!("nvda-details:{key}"))
}

/// What the "More actions" menu does.
enum MenuChoice {
    Details,
    Open(String),
    Remove,
}

/// The order of the add-ons: by name either way, or the newest release first.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum AddonSort {
    #[default]
    NameAsc,
    NameDesc,
    Newest,
}

impl AddonSort {
    fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "Name (A–Z)",
            Self::NameDesc => "Name (Z–A)",
            Self::Newest => "Newest release",
        }
    }
}

impl Default for NvdaAddons {
    fn default() -> Self {
        Self {
            load: None,
            loaded: None,
            error: None,
            installed: Vec::new(),
            sources: BTreeMap::new(),
            scanned: None,
            section: Section::All,
            query: String::new(),
            category: String::new(),
            changed: None,
            job: None,
            selected: None,
            list_focused: false,
            sort: AddonSort::NameAsc,
            reload: false,
            queue: std::collections::VecDeque::new(),
            job_focus: None,
            checking: false,
            update_all_id: None,
        }
    }
}

/// The store's list as rows, each with its category from `nvda.md`.
fn rows_of(list: &[Value], categories: &[Category]) -> Vec<Row> {
    let text = |entry: &Value, key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    list.iter()
        .enumerate()
        .filter_map(|(i, entry)| {
            let id = text(entry, "addonId");
            if id.is_empty() {
                return None;
            }
            let name = text(entry, "displayName").split_whitespace().collect::<Vec<_>>().join(" ");
            Some(Row {
                category: nvda_list::category_of(categories, &id).unwrap_or_default().to_string(),
                untested: None,
                name: if name.is_empty() { id.clone() } else { name },
                // An email address after the name ("Name <a@b.c>") is left out: it isn't read aloud.
                publisher: text(entry, "publisher").split('<').next().unwrap_or_default().trim().to_string(),
                description: short(&text(entry, "description")),
                version: text(entry, "addonVersionName"),
                id,
                source: Source::Store(i),
            })
        })
        .collect()
}

/// A GitHub add-on as a row: as a store add-on is shown, from its Store-form `entry` in the
/// catalog (its manifest), with its latest release's file.
fn github_row(
    category: &str,
    listed: &blindcraft_core::catalog::ListedRepo,
    release: Result<Option<(blindcraft_core::release::Release, Option<Asset>, bool)>, String>,
    entry: Option<Value>,
    nvda_version: Option<&str>,
) -> Row {
    let repo = listed.repo.clone();
    let (owner, repo_name) = repo.split_once('/').unwrap_or(("", repo.as_str()));
    let text = |key: &str| entry.as_ref().and_then(|e| e.get(key)).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    // The name nvda.md gives it, else the add-on's own, else the repository's.
    let name = listed.name.clone().or_else(|| text("displayName")).unwrap_or_else(|| repo_name.to_string());
    let (version, asset, problem) = match release {
        Ok(Some((release, asset, _))) => {
            let problem = asset.is_none().then(|| format!("The latest release, {}, has no .nvda-addon file.", release.tag));
            (release.tag.clone(), asset, problem)
        }
        Ok(None) => (String::new(), None, Some("The repository has no release yet.".to_string())),
        Err(e) => (String::new(), None, Some(format!("Its latest release could not be read. {e}"))),
    };
    Row {
        id: text("addonId").unwrap_or_default(),
        description: text("description").map_or_else(|| format!("From github.com/{repo}, not the NVDA Add-on Store."), |d| short(&d)),
        name,
        // An email address after the name ("Name <a@b.c>") is left out, as for store add-ons.
        publisher: text("publisher").map_or_else(|| owner.to_string(), |p| p.split('<').next().unwrap_or_default().trim().to_string()),
        version: text("addonVersionName").unwrap_or(version),
        category: category.to_string(),
        untested: nvda_version.and_then(|v| untested_note(entry.as_ref(), v)),
        source: Source::GitHub { repo, asset, entry, problem },
    }
}

/// Whether NVDA `nvda_version` (`2026.3.3`) may not run the add-on whose Store-form `entry` this
/// is, as NVDA decides: it needs a newer NVDA, or it was last tested with an NVDA older than this
/// NVDA's year's first release (NVDA keeps add-ons working through one year's releases). `None`
/// when it should run, or when there's no entry to tell.
fn untested_note(entry: Option<&Value>, nvda_version: &str) -> Option<String> {
    let entry = entry?;
    let nvda: Vec<u64> = nvda_version.split('.').map_while(|p| p.trim().parse().ok()).collect();
    let nvda = [*nvda.first()?, nvda.get(1).copied().unwrap_or(0), nvda.get(2).copied().unwrap_or(0)];
    let version = |field: &str| {
        let v = entry.get(field).filter(|v| v.is_object())?;
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Some([n("major"), n("minor"), n("patch")])
    };
    let short = |v: [u64; 3]| format!("{}.{}.{}", v[0], v[1], v[2]).trim_end_matches(".0").to_string();
    if let Some(min) = version("minNVDAVersion")
        && min > nvda
    {
        return Some(format!("needs NVDA {} or newer", short(min)));
    }
    // A manifest that names no tested version counts as tested with none, as NVDA counts it.
    let tested = version("lastTestedVersion").unwrap_or([0, 0, 0]);
    (tested < [nvda[0], 1, 0]).then(|| format!("not tested with NVDA {}", short(nvda)))
}

/// A description on one paragraph, at most [`DESCRIPTION_CHARS`] long.
fn short(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= DESCRIPTION_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(DESCRIPTION_CHARS).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
}

/// The same version, ignoring a leading `v` (`v1.2` and `1.2`).
fn same_version(a: &str, b: &str) -> bool {
    a.trim_start_matches(['v', 'V']) == b.trim_start_matches(['v', 'V'])
}

impl NvdaAddons {
    /// Starts reading NVDA, the store's list, `nvda.md` and the GitHub add-ons' releases once,
    /// and takes them in when done.
    fn refresh(&mut self, client: &Arc<Client>, ctx: &egui::Context) {
        if (self.loaded.is_none() || self.reload) && self.load.is_none() && self.error.is_none() {
            let (tx, rx) = mpsc::channel();
            let client = Arc::clone(client);
            let wake = ctx.clone();
            let fresh = std::mem::take(&mut self.reload);
            log::line(format!("nvda: reading NVDA, the add-on store's list{}, nvda.md and the GitHub add-ons' releases", if fresh { " (asked for now)" } else { "" }));
            let spawned = std::thread::Builder::new().name("nvda-list".into()).spawn(move || {
                let _ = tx.send(load(&client, fresh));
                wake.request_repaint();
            });
            match spawned {
                Ok(_) => self.load = Some(rx),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        if let Some(rx) = &self.load {
            match rx.try_recv() {
                Ok(Ok(loaded)) => {
                    self.loaded = Some(loaded);
                    self.load = None;
                    self.scanned = None;
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    self.load = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("The list of add-ons could not be read.".into());
                    self.load = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        self.rescan();
    }

    /// Reads NVDA's add-ons folder, and which came from GitHub, again when it's due.
    fn rescan(&mut self) {
        let Some(nvda) = self.loaded.as_ref().and_then(|l| l.nvda.as_ref()) else { return };
        if self.scanned.is_some_and(|at| at.elapsed() < RESCAN) {
            return;
        }
        self.installed = nvda::installed(&nvda.config_dir);
        self.sources = nvda::github_sources(&nvda::github_sources_file());
        self.scanned = Some(Instant::now());
    }

    /// The add-on's ID once known: the store's, or the one a GitHub install found in its manifest.
    fn id_of(&self, row: &Row) -> Option<String> {
        match &row.source {
            Source::Store(_) => Some(row.id.clone()),
            Source::GitHub { repo, .. } => self.sources.iter().find(|(_, r)| r.eq_ignore_ascii_case(repo)).map(|(id, _)| id.clone()),
        }
    }

    fn installed_of(&self, row: &Row) -> Option<&Installed> {
        let id = self.id_of(row)?;
        self.installed.iter().find(|a| a.id.eq_ignore_ascii_case(&id))
    }

    fn entry<'a>(&'a self, row: &'a Row) -> Option<&'a Value> {
        match row.source {
            Source::Store(i) => self.loaded.as_ref().and_then(|l| l.list.value.get(i)),
            Source::GitHub { ref entry, .. } => entry.as_ref(),
        }
    }

    /// Whether the source has a newer version than the one installed, not already waiting for a
    /// restart.
    fn has_update(&self, row: &Row) -> bool {
        let Some(here) = self.installed_of(row) else { return false };
        if row.version.is_empty() {
            return false;
        }
        match &here.status {
            Status::UpdateAtRestart { to } => !same_version(to, &row.version),
            Status::RemoveAtRestart | Status::InstallAtRestart => false,
            Status::Enabled | Status::Disabled => match &row.source {
                Source::Store(_) => self.entry(row).is_some_and(|entry| here.update_in(entry)),
                Source::GitHub { asset, .. } => asset.is_some() && here.older_than(&row.version),
            },
        }
    }

    fn filtered(&self) -> bool {
        !self.query.trim().is_empty() || !self.category.is_empty()
    }

    fn clear_filters(&mut self) {
        self.query.clear();
        self.category.clear();
    }

    /// When an add-on's release was published (the store's `submissionTime`), for Newest first.
    fn published(&self, row: &Row) -> i64 {
        self.entry(row).and_then(|e| e.get("submissionTime")).and_then(Value::as_i64).unwrap_or(0)
    }

    /// The rows that pass the section, category and search, in the chosen order.
    fn shown(&self) -> Vec<usize> {
        let Some(loaded) = &self.loaded else { return Vec::new() };
        let mut shown = self.matching();
        match self.sort {
            AddonSort::NameAsc => {}
            AddonSort::NameDesc => shown.reverse(),
            AddonSort::Newest => shown.sort_by_key(|i| std::cmp::Reverse(self.published(&loaded.rows[*i]))),
        }
        shown
    }

    /// The rows that pass the section, category and search, by name.
    fn matching(&self) -> Vec<usize> {
        let Some(loaded) = &self.loaded else { return Vec::new() };
        let needle = self.query.trim().to_lowercase();
        (0..loaded.rows.len())
            .filter(|i| {
                let row = &loaded.rows[*i];
                (match self.section {
                    Section::All => true,
                    Section::Installed => self.installed_of(row).is_some(),
                    Section::Updates => self.has_update(row),
                }) && (self.category.is_empty() || row.category == self.category)
                    && (needle.is_empty()
                        || [&row.name, &row.id, &row.publisher, &row.description].iter().any(|t| t.to_lowercase().contains(&needle)))
            })
            .collect()
    }

    /// Installed add-ons the page doesn't list (added another way, or no longer in the store or
    /// `nvda.md`), for the Installed section.
    fn not_listed(&self) -> Vec<Installed> {
        let Some(loaded) = &self.loaded else { return Vec::new() };
        let needle = self.query.trim().to_lowercase();
        let listed: Vec<String> = loaded.rows.iter().filter_map(|r| self.id_of(r)).collect();
        self.installed
            .iter()
            .filter(|a| !listed.iter().any(|id| id.eq_ignore_ascii_case(&a.id)))
            .filter(|a| self.category.is_empty() && (needle.is_empty() || a.id.to_lowercase().contains(&needle) || a.summary.to_lowercase().contains(&needle)))
            .cloned()
            .collect()
    }

    /// The rows to draw: the listed ones shown, with what's installed of each, then the installed
    /// add-ons the page doesn't list.
    fn display_rows(&self, shown: &[usize], extra: &[Installed]) -> Vec<(Row, Option<Installed>)> {
        let Some(loaded) = &self.loaded else { return Vec::new() };
        let mut out: Vec<(Row, Option<Installed>)> = shown.iter().map(|&i| (loaded.rows[i].clone(), self.installed_of(&loaded.rows[i]).cloned())).collect();
        for here in extra {
            let name = if here.summary.is_empty() { here.id.clone() } else { here.summary.clone() };
            out.push((
                Row {
                    id: here.id.clone(),
                    name,
                    publisher: String::new(),
                    description: "Not in the launcher's list.".to_string(),
                    version: here.version.clone(),
                    category: String::new(),
                    untested: None,
                    source: Source::Store(usize::MAX),
                },
                Some(here.clone()),
            ));
        }
        out
    }

    /// The add-on a row key names, with what's installed of it: a listed one, or an installed one
    /// the page doesn't list (its key is its ID).
    fn row_by_key(&self, key: &str) -> Option<(Row, Option<Installed>)> {
        let loaded = self.loaded.as_ref()?;
        if let Some(row) = loaded.rows.iter().find(|r| r.key().eq_ignore_ascii_case(key)) {
            return Some((row.clone(), self.installed_of(row).cloned()));
        }
        self.display_rows(&[], &self.not_listed()).into_iter().find(|(r, _)| r.key().eq_ignore_ascii_case(key))
    }

    /// A text field of the add-on's store entry.
    fn entry_text(&self, row: &Row, field: &str) -> String {
        self.entry(row).and_then(|e| e.get(field)).and_then(Value::as_str).unwrap_or_default().trim().to_string()
    }

    /// The add-on's web pages, as (name, address): the store's homepage, source, discussion and
    /// licence, or the GitHub repository and its releases.
    fn links(&self, row: &Row) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        match &row.source {
            Source::Store(_) => {
                let homepage = self.entry_text(row, "homepage");
                let source = self.entry_text(row, "sourceURL");
                if homepage.starts_with("http") {
                    out.push(("Homepage".into(), homepage.clone()));
                }
                if source.starts_with("http") && !source.eq_ignore_ascii_case(&homepage) {
                    out.push(("Source code".into(), source));
                }
                let review = self.entry_text(row, "reviewUrl");
                if review.starts_with("http") {
                    out.push(("Add-on Store discussion".into(), review));
                }
                let licence = self.entry_text(row, "licenseURL");
                if licence.starts_with("http") {
                    let name = self.entry_text(row, "license");
                    out.push((if name.is_empty() { "Licence".into() } else { format!("Licence: {name}") }, licence));
                }
            }
            Source::GitHub { repo, .. } => {
                out.push(("GitHub repository".into(), format!("https://github.com/{repo}")));
                out.push(("Releases on GitHub".into(), format!("https://github.com/{repo}/releases")));
            }
        }
        out
    }

    /// The order the page shows the add-ons in, as keys, for Previous and Next in the details.
    fn order_keys(&self) -> Vec<String> {
        let extra = if self.section == Section::Installed { self.not_listed() } else { Vec::new() };
        self.display_rows(&self.shown(), &extra).iter().map(|(r, _)| r.key()).collect()
    }

    /// The add-on's name for a key.
    pub(crate) fn name_of(&self, key: &str) -> String {
        self.row_by_key(key).map_or_else(|| key.to_string(), |(r, _)| r.name)
    }

    /// The keys of the add-ons with an update, in list order.
    fn update_keys(&self) -> Vec<String> {
        self.loaded.as_ref().map(|l| l.rows.iter().filter(|r| self.has_update(r)).map(Row::key).collect()).unwrap_or_default()
    }

    fn updates(&self) -> usize {
        self.loaded.as_ref().map_or(0, |l| l.rows.iter().filter(|r| self.has_update(r)).count())
    }

    /// Some change waits for NVDA to restart.
    fn waiting_for_restart(&self) -> bool {
        self.installed.iter().any(|a| matches!(a.status, Status::InstallAtRestart | Status::UpdateAtRestart { .. } | Status::RemoveAtRestart))
    }

    /// Installs, updates or removes an add-on on a thread.
    fn start(&mut self, client: &Arc<Client>, row: &Row, work: Work, ctx: &egui::Context) {
        let nvda = self.loaded.as_ref().and_then(|l| l.nvda.clone());
        if nvda.is_none() && work != Work::Download {
            return;
        }
        let task = Task {
            id: self.id_of(row).unwrap_or_default(),
            name: row.name.clone(),
            entry: self.entry(row).cloned(),
            github: match &row.source {
                Source::GitHub { repo, asset, .. } => Some((repo.clone(), asset.clone())),
                Source::Store(_) => None,
            },
        };
        let (tx, rx) = mpsc::channel();
        let client = Arc::clone(client);
        let wake = ctx.clone();
        let key = row.key();
        log::line(format!("nvda: {work:?} {key}"));
        let thread_key = key.clone();
        let spawned = std::thread::Builder::new().name("nvda-job".into()).spawn(move || {
            let result = run_job(&client, nvda.as_ref(), &task, work);
            log::line(format!("nvda: {work:?} {thread_key}: {}", match &result {
                Ok(t) | Err(t) => t,
            }));
            let _ = tx.send(result);
            wake.request_repaint();
        });
        match spawned {
            Ok(_) => self.job = Some((key, work, rx)),
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

/// What a job needs to know about its add-on.
struct Task {
    /// The add-on's ID; empty for a GitHub add-on not installed yet.
    id: String,
    name: String,
    /// Its store entry, for a store add-on.
    entry: Option<Value>,
    /// Its repository and release file, for a GitHub add-on.
    github: Option<(String, Option<Asset>)>,
}

/// Finds NVDA, then reads the store's list for its version, the categories, and the latest
/// release of each GitHub add-on.
fn load(client: &Client, fresh: bool) -> Result<Loaded, String> {
    let nvda = nvda::find();
    let version = if nvda.is_some() { nvda::installed_version() } else { None };
    log::line(format!("nvda: NVDA {}", match (&nvda, &version) {
        (Some(_), Some(v)) => format!("{v} found"),
        (Some(_), None) => "found, version unknown".to_string(),
        (None, _) => "not found".to_string(),
    }));
    let list = nvda::store_list(client, version.as_deref(), fresh).map_err(|e| format!("The list of add-ons could not be read. {e}"))?;
    let categories = nvda_list::parse(&nvda::category_text(client));
    let mut rows = rows_of(&list.value, &categories);
    let mut limited: Option<String> = None;
    for category in &categories {
        for listed in &category.repos {
            // Once GitHub's limit is reached, don't keep asking (each call would be refused).
            let release = match &limited {
                Some(why) => Err(why.clone()),
                None => nvda::github_release(client, &listed.repo).map_err(|e| {
                    if matches!(e, HttpError::RateLimited { .. }) {
                        limited = Some(e.to_string());
                    }
                    e.to_string()
                }),
            };
            rows.push(github_row(&category.name, listed, release, nvda::github_entry(client, &listed.repo), version.as_deref()));
        }
    }
    rows.sort_by_cached_key(|r| r.name.to_lowercase());
    Ok(Loaded { nvda, version, list, categories, rows })
}

/// Downloads and installs (or removes) one add-on, and says what happened.
fn run_job(client: &Client, nvda: Option<&Nvda>, task: &Task, work: Work) -> Result<String, String> {
    let name = task.name.as_str();
    let asset = || match (&task.github, &task.entry) {
        (Some((_, asset)), _) => asset.clone().ok_or_else(|| format!("{name}'s latest release has no .nvda-addon file.")),
        (None, Some(entry)) => nvda::download_asset(entry).ok_or_else(|| format!("The store gives no download for {name}.")),
        (None, None) => Err(format!("{name} is no longer in the list.")),
    };
    if work == Work::Download {
        // NVDA isn't installed here: the add-on file goes to the Downloads folder, checked
        // against its SHA-256, to install on a computer with NVDA.
        let folder = nvda::download_folder();
        let file = download::download(client, &asset()?, &folder, &AtomicBool::new(false), |_, _| {}).map_err(|e| format!("{name} was not downloaded: {e}"))?;
        return Ok(format!("{name} downloaded to {}. Open it on a computer with NVDA to install it.", file.display()));
    }
    let Some(nvda) = nvda else { return Err("NVDA isn't installed on this computer.".to_string()) };
    let running = nvda::is_running();
    let sources = nvda::github_sources_file();
    let when = match work {
        Work::Remove => {
            let when = nvda::remove(&nvda.config_dir, &task.id, running).map_err(|e| format!("{name} was not removed: {e}"))?;
            if let Err(e) = nvda::forget_github_source(&sources, &task.id) {
                log::line(format!("nvda: {e}"));
            }
            when
        }
        Work::Install | Work::Update | Work::Download => {
            let file = download::download(client, &asset()?, &paths::downloads_dir(), &AtomicBool::new(false), |_, _| {})
                .map_err(|e| format!("{name} was not installed: {e}"))?;
            let result = match (&task.github, &task.entry) {
                (Some((repo, _)), _) => nvda::install_from_github(&nvda.config_dir, &file, repo, &sources, running).map(|(when, _)| when),
                (None, Some(entry)) => nvda::install(&nvda.config_dir, &file, entry, running),
                (None, None) => unreachable!("checked above"),
            };
            if let Err(e) = std::fs::remove_file(&file) {
                log::line(format!("nvda: {} not removed: {e}", file.display()));
            }
            result.map_err(|e| format!("{name} was not installed: {e}"))?
        }
    };
    Ok(match (work, when) {
        (Work::Install, When::Now) => format!("{name} installed. NVDA loads it when it starts."),
        (Work::Update, When::Now) => format!("{name} updated. NVDA loads the new version when it starts."),
        (Work::Remove, When::Now) => format!("{name} removed."),
        (Work::Install, When::AtRestart) => format!("{name} will be installed when NVDA restarts. Restart NVDA now is at the top of the page."),
        (Work::Update, When::AtRestart) => format!("{name} will be updated when NVDA restarts. Restart NVDA now is at the top of the page."),
        (Work::Remove, When::AtRestart) => format!("{name} will be removed when NVDA restarts. Restart NVDA now is at the top of the page."),
        (Work::Download, _) => unreachable!("handled above"),
    })
}

impl LauncherApp {
    /// The NVDA page: what was found, the restart offer when changes wait, All add-ons /
    /// Installed / Updates with the category and count, then the add-ons.
    pub(crate) fn nvda_page(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let was = (self.nvda.loaded.is_some(), self.nvda.error.is_some());
        self.nvda.refresh(&self.client, &ctx);
        // Said when it arrives, not only shown (4.1.3).
        if !was.0 && let Some(l) = &self.nvda.loaded {
            let n = l.rows.len();
            self.set_status(format!("The list of add-ons is ready: {n} add-ons."));
        } else if !was.1 && let Some(e) = self.nvda.error.clone() {
            self.set_status(e);
        }
        if self.nvda.checking && self.nvda.load.is_none() {
            self.nvda.checking = false;
            if self.nvda.error.is_none() {
                let n = self.nvda.updates();
                self.set_status(match n {
                    0 => "Checked the NVDA Add-on Store and GitHub. No updates.".to_string(),
                    1 => "Checked the NVDA Add-on Store and GitHub. 1 update.".to_string(),
                    n => format!("Checked the NVDA Add-on Store and GitHub. {n} updates."),
                });
            }
        }
        ui.ctx().request_repaint_after(if self.nvda.load.is_some() || self.nvda.job.is_some() { Duration::from_millis(150) } else { RESCAN });
        let finished = self.take_nvda_job();
        // Update all: the next add-on once the last is done, one at a time.
        while self.nvda.job.is_none() {
            let Some(key) = self.nvda.queue.pop_front() else { break };
            let Some((row, _)) = self.nvda.row_by_key(&key) else { continue };
            if !self.nvda.has_update(&row) {
                continue;
            }
            let client = Arc::clone(&self.client);
            self.nvda.start(&client, &row, Work::Update, &ctx);
            self.nvda.job_focus = None;
            let left = self.nvda.queue.len();
            let next = match left {
                0 => format!("Updating {}.", row.name),
                1 => format!("Updating {}, then 1 more.", row.name),
                n => format!("Updating {}, then {n} more.", row.name),
            };
            let said = if finished { format!("{} {next}", self.status) } else { next };
            self.set_status(said);
        }
        let shown = self.nvda.shown();
        if let Some(at) = self.nvda.changed {
            if at.elapsed() >= ANNOUNCE_AFTER {
                self.nvda.changed = None;
                let n = shown.len();
                self.set_status(if n == 1 { "1 add-on matches.".to_string() } else { format!("{n} add-ons match.") });
            } else {
                ui.ctx().request_repaint_after(ANNOUNCE_AFTER);
            }
        }
        let before = (self.nvda.query.clone(), self.nvda.category.clone(), self.nvda.section);
        egui::ScrollArea::vertical().id_salt("nvda-page").auto_shrink([false, false]).show(ui, |ui| {
            let t = theme::Tokens::get(ui.ctx());
            if let Some(err) = self.nvda.error.clone() {
                crate::a11y::error(ui, &err);
                ui.add_space(8.0);
                if widgets::button(ui, "Try again", Kind::Secondary, 0.0).clicked() {
                    self.nvda.error = None;
                    self.nvda.reload = self.nvda.loaded.is_some();
                    self.set_status("Reading the list of add-ons again.");
                }
                return;
            }
            if self.nvda.loaded.is_none() {
                let r = ui.label(RichText::new("Reading the list of add-ons…").color(t.muted));
                crate::a11y::reachable(ui, &r, "Reading the list of add-ons…");
                return;
            }
            crate::a11y::page_heading(ui, "NVDA add-ons");
            self.nvda_found(ui);
            if self.nvda.waiting_for_restart() {
                ui.add_space(12.0);
                self.restart_offer(ui);
            }
            ui.add_space(18.0);
            self.nvda_toolbar(ui, shown.len());
            if !self.nvda.category.is_empty()
                && let Some(c) = self.nvda.loaded.as_ref().and_then(|l| l.categories.iter().find(|c| c.name == self.nvda.category))
            {
                ui.add_space(8.0);
                let r = ui.label(RichText::new(&c.description).color(t.muted));
                crate::a11y::reachable(ui, &r, &c.description);
            }
            ui.add_space(18.0);
            let extra = if self.nvda.section == Section::Installed { self.nvda.not_listed() } else { Vec::new() };
            if shown.is_empty() && extra.is_empty() {
                let r = ui.label(RichText::new("No add-ons found").color(t.muted));
                crate::a11y::reachable(ui, &r, "No add-ons found");
                if self.nvda.filtered() && widgets::button(ui, "Clear filters", Kind::Secondary, 0.0).clicked() {
                    self.nvda.clear_filters();
                }
                return;
            }
            // Every matching add-on is shown.
            let rows = self.nvda.display_rows(&shown, &extra);
            match self.settings.nvda_view {
                PageView::List => self.addon_list(ui, &rows),
                PageView::Table => self.addon_table(ui, &rows),
                PageView::Cards => self.addon_cards(ui, &rows),
            }
            ui.add_space(24.0);
        });
        if before != (self.nvda.query.clone(), self.nvda.category.clone(), self.nvda.section) {
            self.nvda.changed = Some(Instant::now());
        }
    }

    /// Which NVDA the page works with, and which list it shows.
    fn nvda_found(&mut self, ui: &mut Ui) {
        let t = theme::Tokens::get(ui.ctx());
        let Some(loaded) = &self.nvda.loaded else { return };
        let list = match &loaded.version {
            Some(v) if loaded.nvda.is_some() => format!("Add-ons for NVDA {v} from the NVDA Add-on Store, stable channel, and from GitHub."),
            _ => "The newest version of every add-on in the NVDA Add-on Store, stable channel, and add-ons from GitHub.".to_string(),
        };
        let found = match (&loaded.nvda, &loaded.version) {
            (Some(n), Some(v)) => format!("NVDA {v} is installed. Add-ons go into {}.", n.config_dir.join("addons").display()),
            (Some(n), None) => format!("NVDA is installed. Add-ons go into {}.", n.config_dir.join("addons").display()),
            (None, _) => "NVDA isn't installed on this computer, so add-ons can't be installed from here.".to_string(),
        };
        crate::a11y::text(ui, RichText::new(found).color(t.ink));
        crate::a11y::text(ui, RichText::new(list).color(t.muted));
        if loaded.list.stale {
            let when = loaded.list.fetched.map(|w| w.format("%b %-d, %H:%M").to_string()).unwrap_or_default();
            crate::a11y::text(ui, RichText::new(format!("The store couldn't be reached, so this is the list saved {when}.")).color(t.muted));
        }
    }

    /// "Changes wait for NVDA to restart", with Restart NVDA now.
    fn restart_offer(&mut self, ui: &mut Ui) {
        let t = theme::Tokens::get(ui.ctx());
        let program = self.nvda.loaded.as_ref().and_then(|l| l.nvda.clone());
        egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.accent)).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::Region).accessibility_label("NVDA restart"), |ui| {
                let waiting: Vec<String> = self
                    .nvda
                    .installed
                    .iter()
                    .filter_map(|a| match &a.status {
                        Status::InstallAtRestart => Some(format!("{} installs", a.id)),
                        Status::UpdateAtRestart { to } => Some(format!("{} updates to {to}", a.id)),
                        Status::RemoveAtRestart => Some(format!("{} is removed", a.id)),
                        _ => None,
                    })
                    .collect();
                crate::a11y::text(ui, RichText::new(format!("These changes take effect when NVDA restarts: {}.", waiting.join(", "))).color(t.ink));
                ui.add_space(8.0);
                let can = program.as_ref().is_some_and(|n| n.program.is_some());
                if !can {
                    crate::a11y::text(ui, RichText::new("Restart NVDA from its menu: NVDA+Q, then Restart.").color(t.muted));
                    return;
                }
                let r = ui.add_enabled_ui(self.nvda.job.is_none(), |ui| widgets::button(ui, "Restart NVDA now", Kind::Consent, 0.0)).inner;
                self.take_focus(&FocusTarget::Named("nvda:restart".into()), &r);
                if r.clicked()
                    && let Some(nvda) = program
                {
                    match nvda::restart(&nvda) {
                        Ok(()) => {
                            self.nvda.scanned = None;
                            self.set_status("Restarting NVDA. Your add-on changes take effect as it starts.");
                        }
                        Err(e) => self.set_status(e.to_string()),
                    }
                }
            });
        });
    }

    /// All add-ons / Installed / Updates and (in card view) Sort at the left; the count, Category,
    /// Update all, Check for updates and View at the right, as on the Apps page. When the window
    /// is too narrow for one row, the right-hand group goes on a second row.
    fn nvda_toolbar(&mut self, ui: &mut Ui, shown: usize) {
        let installed = self.nvda.installed.len();
        let updates = self.nvda.updates();
        let right_w_id = egui::Id::unique("nvda-toolbar-right-width");
        let right_w = ui.ctx().data(|d| d.get_temp::<f32>(right_w_id)).unwrap_or(0.0);
        let mut wrap = false;
        ui.horizontal(|ui| {
            let sections = [
                (Section::All, widgets::Cell { label: "All add-ons", tip: "", count: None }),
                (Section::Installed, widgets::Cell { label: "Installed", tip: "", count: Some(installed) }),
                (Section::Updates, widgets::Cell { label: "Updates", tip: "", count: Some(updates) }),
            ];
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label("Add-on sections"), |ui| {
                widgets::cells(ui, &mut self.nvda.section, &sections, widgets::toolbar_h(ui));
            });
            // The list and cards sort with this box; the table sorts by its column headings (as
            // on Apps).
            if self.settings.nvda_view != PageView::Table {
                ui.add_space(12.0);
                self.nvda_sort_picker(ui);
            }
            wrap = ui.available_width() < right_w + 12.0;
            if !wrap {
                widgets::right_aligned(ui, "nvda-toolbar", |ui| self.nvda_toolbar_right(ui, shown, right_w_id));
            }
        });
        if wrap {
            ui.add_space(8.0);
            ui.horizontal(|ui| widgets::right_aligned(ui, "nvda-toolbar-2", |ui| self.nvda_toolbar_right(ui, shown, right_w_id)));
        }
    }

    /// The count, Category, Update all, Check for updates and View: made in the order they are
    /// seen, so Tab and the screen reader meet them that way (1.3.2, 2.4.3).
    fn nvda_toolbar_right(&mut self, ui: &mut Ui, shown: usize, width_id: egui::Id) {
        let t = theme::Tokens::get(ui.ctx());
        let start = ui.cursor().left();
        let total = self.nvda.loaded.as_ref().map_or(0, |l| l.rows.len());
        let categories: Vec<String> = self.nvda.loaded.as_ref().map(|l| l.categories.iter().map(|c| c.name.clone()).collect()).unwrap_or_default();
        let count = if shown == total { format!("{total} add-ons") } else { format!("{shown} of {total} add-ons") };
        let r = ui.label(RichText::new(&count).small().color(t.muted));
        crate::a11y::reachable(ui, &r, &count);
        ui.scope(|ui| {
            widgets::dropdown_style(ui);
            let shown_text = if self.nvda.category.is_empty() { "All categories".to_string() } else { self.nvda.category.clone() };
            let r = widgets::dropdown(ui, "nvda-category", |c| c.selected_text(RichText::new(shown_text).size(13.0)).height(420.0), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let r = crate::widgets::option(ui, &mut self.nvda.category, String::new(), "All categories");
                crate::a11y::focus_ring(ui, &r);
                for c in &categories {
                    let r = crate::widgets::option(ui, &mut self.nvda.category, c.clone(), c.as_str());
                    crate::a11y::focus_ring(ui, &r);
                }
            });
            crate::a11y::name(ui, &r, "Category");
            widgets::paint_focus(ui, &r, &t);
        });
        ui.add_space(4.0);
        let check_target = FocusTarget::Named("nvda-check".into());
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let updates = self.nvda.updates();
            let nvda_here = self.nvda.loaded.as_ref().is_some_and(|l| l.nvda.is_some());
            if updates > 0 && nvda_here {
                let name = format!("Update all ({updates})");
                let size = egui::vec2(104.0_f32.max(widgets::button_width(ui, "Update all", 0.0)), widgets::toolbar_h(ui));
                let r = widgets::sized_button(ui, "Update all", &name, Kind::Toolbar, size)
                    .on_hover_text(if updates == 1 { "Update 1 add-on".to_string() } else { format!("Update {updates} add-ons") });
                self.nvda.update_all_id = Some(r.id);
                if r.clicked() {
                    let mut keys = self.nvda.update_keys();
                    if let Some((busy, _, _)) = &self.nvda.job {
                        keys.retain(|k| !k.eq_ignore_ascii_case(busy));
                    }
                    let n = keys.len();
                    self.nvda.queue = keys.into();
                    self.set_status(if n == 1 { "Updating 1 add-on.".to_string() } else { format!("Updating {n} add-ons, one at a time.") });
                }
                ui.add_space(-1.0);
            } else if let Some(id) = self.nvda.update_all_id.take()
                && ui.ctx().memory(|m| m.has_focus(id))
            {
                // Update all went away while it had focus: focus goes to the next button (2.4.3).
                self.focus = Some(check_target.clone());
            }
            let checking = self.nvda.load.is_some();
            let r = widgets::refresh_button(ui, if checking { "Checking for updates" } else { "Check for updates" }, checking);
            self.take_focus(&check_target, &r);
            if r.clicked() && !checking {
                self.nvda.reload = true;
                self.nvda.error = None;
                self.nvda.checking = true;
                self.set_status("Checking the NVDA Add-on Store and GitHub for updates.");
            }
        });
        ui.add_space(8.0);
        let view = self.settings.nvda_view;
        let choices: Vec<(PageView, &str)> = PageView::ALL.into_iter().map(|v| (v, v.label())).collect();
        if let Some(choice) = widgets::view_menu(ui, view.glyph(), view, &choices) {
            self.settings.nvda_view = choice;
            self.save_settings();
            self.set_status(format!("View: {}.", choice.label().to_lowercase()));
        }
        let used = ui.cursor().left() - start;
        ui.ctx().data_mut(|d| d.insert_temp(width_id, used));
    }

    /// The Sort box for cards, like the Apps page's: its name says the order in force.
    fn nvda_sort_picker(&mut self, ui: &mut Ui) {
        let sort = self.nvda.sort;
        ui.scope(|ui| {
            widgets::dropdown_style(ui);
            let response = widgets::dropdown(ui, "nvda-sort", |c| c.selected_text(RichText::new(sort.label()).size(13.0)).width(160.0), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                for choice in [AddonSort::NameAsc, AddonSort::NameDesc, AddonSort::Newest] {
                    let r = crate::widgets::option(ui, &mut self.nvda.sort, choice, choice.label());
                    crate::a11y::focus_ring(ui, &r);
                }
            });
            let name = format!("{}, Sort", sort.label());
            response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &name);
                info.current_text_value = Some(sort.label().to_owned());
                info
            });
            widgets::paint_focus(ui, &response, &theme::Tokens::get(ui.ctx()));
        });
        if self.nvda.sort != sort {
            self.set_status(format!("Sorted by {}.", self.nvda.sort.label().to_lowercase()));
        }
    }

    /// A column heading that sorts, like the Apps table's: Add-on (A–Z, then Z–A) and Version
    /// (newest release first).
    fn nvda_sort_heading(&mut self, ui: &mut Ui, label: &str, first: AddonSort, second: AddonSort, width: f32, height: f32) {
        let t = theme::Tokens::get(ui.ctx());
        let sort = self.nvda.sort;
        let active = sort == first || sort == second;
        let down = if first == second { true } else { sort == second };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(40.0), height), egui::Sense::click());
        let color = if active || response.hovered() { t.accent_ink } else { t.muted };
        let galley = widgets::hud_galley(ui, label, color);
        let gw = galley.size().x;
        ui.painter().galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, color);
        if active {
            let center = egui::pos2((rect.left() + gw + 10.0).min(rect.right() - 7.0), rect.center().y);
            let y = if down { 2.0 } else { -2.0 };
            ui.painter().add(egui::Shape::line(vec![center + egui::vec2(-3.0, -y), center + egui::vec2(0.0, y), center + egui::vec2(3.0, -y)], egui::Stroke::new(1.5, color)));
        }
        widgets::paint_focus(ui, &response, &t);
        let name = if first == second { format!("{label}, sort by newest release") } else { format!("{label}, sort") };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name.as_str()).clicked() {
            self.nvda.sort = if sort == first && first != second { second } else { first };
            self.set_status(format!("Sorted by {}.", self.nvda.sort.label().to_lowercase()));
        }
    }

    /// The add-ons as a table, like Apps and Fonts: Add-on, Description (when wide), Version,
    /// Status and Actions. A real table: a header row of column headers, every row a cell per
    /// column named by what it shows, with row and column numbers and the table's size (1.3.1).
    fn addon_table(&mut self, ui: &mut Ui, rows: &[(Row, Option<Installed>)]) {
        let t = theme::Tokens::get(ui.ctx());
        let row_h = 58.0;
        // Narrower than its columns need (large text, a narrow window): it scrolls sideways (1.4.4).
        widgets::wide(ui, "nvda-table-scroll", 760.0, |ui| egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.table_outline)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let table = ui.scope_builder(UiBuilder::new().accessibility_role(Role::Table).accessibility_label(format!("NVDA add-ons, {} rows", rows.len())), |ui| {
                let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 33.0), egui::Sense::hover());
                ui.painter().rect_filled(head, 0.0, t.table_header);
                ui.painter().rect_filled(head.with_min_y(head.bottom() - 1.0), 0.0, t.table_outline);
                let side = 24.0;
                let inner_w = head.width() - 2.0 * side;
                let (version_w, status_w, actions_w) = (110.0, 170.0, 250.0);
                let show_description = inner_w >= 900.0;
                let name_w = if show_description { (inner_w * 0.24).max(200.0) } else { (inner_w - version_w - status_w - actions_w).max(160.0) };
                let mut columns: Vec<(&str, f32)> = vec![("Add-on", name_w)];
                if show_description {
                    columns.push(("Description", (inner_w - name_w - version_w - status_w - actions_w).max(120.0)));
                }
                columns.push(("Version", version_w));
                columns.push(("Status", status_w));
                columns.push(("Actions", actions_w));
                let ranges: Vec<std::ops::RangeInclusive<f32>> = {
                    let mut x = head.left() + side;
                    columns
                        .iter()
                        .map(|(_, w)| {
                            let r = x..=(x + w - 16.0);
                            x += w;
                            r
                        })
                        .collect()
                };
                let mut head_row = ui.new_child(UiBuilder::new().id_salt("nvda-head").max_rect(head).accessibility_role(Role::Row).accessibility_label("Column headers"));
                let head_id = head_row.unique_id();
                ui.ctx().accesskit_node_builder(head_id, |node| node.set_row_index(0));
                for (column, ((label, _), range)) in columns.iter().zip(&ranges).enumerate() {
                    let rect = egui::Rect::from_x_y_ranges(range.clone(), head.y_range());
                    let width = rect.width();
                    let header = head_row.scope_builder(
                        UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)).accessibility_role(Role::ColumnHeader).accessibility_label(*label),
                        |ui| match *label {
                            "Add-on" => self.nvda_sort_heading(ui, "Add-on", AddonSort::NameAsc, AddonSort::NameDesc, width, head.height()),
                            "Version" => self.nvda_sort_heading(ui, "Version", AddonSort::Newest, AddonSort::Newest, width, head.height()),
                            _ => {
                                let r = widgets::hud(ui, label, t.muted);
                                ui.ctx().accesskit_node_builder(r.id, |node| node.set_hidden());
                            }
                        },
                    );
                    // The sorted column says which way (1.3.1).
                    let sort = match (*label, self.nvda.sort) {
                        ("Add-on", AddonSort::NameAsc) => Some(egui::accesskit::SortDirection::Ascending),
                        ("Add-on", AddonSort::NameDesc) => Some(egui::accesskit::SortDirection::Descending),
                        ("Version", AddonSort::Newest) => Some(egui::accesskit::SortDirection::Descending),
                        _ => None,
                    };
                    ui.ctx().accesskit_node_builder(header.response.id, |node| {
                        node.set_row_index(0);
                        node.set_column_index(column);
                        if let Some(sort) = sort {
                            node.set_sort_direction(sort);
                        }
                    });
                }
                for (n, (row, here)) in rows.iter().enumerate() {
                    let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::hover());
                    // Only rows on screen or near it are built (see `widgets::row_needed`).
                    if !widgets::row_needed(ui, area, widgets::focus_wanted(self.focus.as_ref(), &row.key())) {
                        continue;
                    }
                    if ui.rect_contains_pointer(area) {
                        ui.painter().rect_filled(area, 0.0, t.table_row_hover);
                    }
                    if n + 1 < rows.len() {
                        ui.painter().rect_filled(area.with_min_y(area.bottom() - 1.0), 0.0, t.table_divider);
                    }
                    let mut r = ui.new_child(UiBuilder::new().id_salt(("nvda-row", row.key())).max_rect(area).accessibility_role(Role::Row).accessibility_label(row.name.clone()));
                    let row_node = r.unique_id();
                    ui.ctx().accesskit_node_builder(row_node, |node| node.set_row_index(n + 1));
                    for (column, ((label, _), range)) in columns.iter().zip(&ranges).enumerate() {
                        let words = match *label {
                            "Add-on" => if row.category.is_empty() { row.name.clone() } else { format!("{}, {}", row.name, row.category) },
                            "Description" => row.description.clone(),
                            "Version" => row.version.clone(),
                            "Status" => status_text(row, here.as_ref()),
                            _ => String::new(),
                        };
                        let rect = egui::Rect::from_x_y_ranges(range.clone(), (area.top() + 6.0)..=(area.bottom() - 6.0));
                        let layout = if *label == "Add-on" { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Center) };
                        let mut builder = UiBuilder::new().id_salt(("nvda-cell", column)).max_rect(rect).layout(layout).accessibility_role(Role::Cell);
                        // Each text cell is also a Tab stop read the same (1.3.1, 2.1.1).
                        let read = words.clone();
                        if !words.is_empty() {
                            builder = builder.accessibility_label(words);
                        }
                        let cell = r.scope_builder(builder, |ui| match *label {
                            "Add-on" => {
                                // The name opens the add-on's details: the cell is the button, as on Apps.
                                let cell_rect = ui.max_rect();
                                let open = ui.interact(cell_rect, ui.scope_id().with(("nvda-open", row.key())), egui::Sense::click());
                                let name = format!("{} details", row.name);
                                open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                                self.take_focus(&details_target(&row.key()), &open);
                                if open.gained_focus() {
                                    open.scroll_to_me(None);
                                }
                                if open.has_focus() {
                                    ui.painter().rect_stroke(cell_rect.expand(4.0), 0.0, egui::Stroke::new(2.0, t.accent_ink), egui::StrokeKind::Inside);
                                }
                                if open.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.open_nvda_details(&row.key());
                                }
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add_space(4.0);
                                // The cell's name says it; the labels aren't read again.
                                let r = ui.add(egui::Label::new(RichText::new(&row.name).size(14.0).family(theme::semibold()).color(t.ink)).truncate());
                                crate::a11y::said_already(ui, &r);
                                if !row.category.is_empty() {
                                    // The category under the name is a Tab stop of its own.
                                    let r = ui.add(egui::Label::new(RichText::new(&row.category).size(11.5).color(t.muted)).truncate());
                                    crate::a11y::reachable(ui, &r, &format!("Category: {}", row.category));
                                }
                                // In a narrow window the Description column isn't shown; its text is
                                // still a Tab stop, after the name and category (1.3.1, 1.4.10).
                                if !columns.iter().any(|(c, _)| *c == "Description") && !row.description.trim().is_empty() {
                                    widgets::readable(ui, cell_rect, "about", row.description.trim());
                                }
                            }
                            "Description" => {
                                widgets::readable(ui, ui.max_rect(), *label, &read);
                                let r = ui.add(egui::Label::new(RichText::new(&row.description).color(t.muted)).truncate());
                                crate::a11y::said_already(ui, &r);
                                r.on_hover_text(&row.description);
                            }
                            "Version" => {
                                widgets::readable(ui, ui.max_rect(), *label, &read);
                                let r = ui.label(RichText::new(&row.version).color(t.ink));
                                crate::a11y::said_already(ui, &r);
                            }
                            "Status" => {
                                widgets::readable(ui, ui.max_rect(), *label, &read);
                                let r = ui.add(egui::Label::new(RichText::new(status_text(row, here.as_ref())).size(12.5).color(t.muted)).wrap());
                                crate::a11y::said_already(ui, &r);
                            }
                            _ => {
                                widgets::right_aligned(ui, &format!("nvda-actions-{}", row.key()), |ui| self.addon_actions(ui, row, here.as_ref(), Where::List));
                            }
                        });
                        ui.ctx().accesskit_node_builder(cell.response.id, |node| {
                            node.set_row_index(n + 1);
                            node.set_column_index(column);
                        });
                    }
                }
                columns.len()
            });
            let (count, cols) = (rows.len() + 1, table.inner);
            ui.ctx().accesskit_node_builder(table.response.id, |node| {
                node.set_row_count(count);
                node.set_column_count(cols);
            });
        }));
    }

    /// The add-ons as cards, like Fonts: the name as a heading, "category · version · publisher",
    /// two lines of description, then the buttons. Each card is a list item named after the add-on.
    fn addon_cards(&mut self, ui: &mut Ui, rows: &[(Row, Option<Installed>)]) {
        let t = theme::Tokens::get(ui.ctx());
        let viewport = ui.ctx().content_rect().width();
        let gap = if viewport < 768.0 { 16.0 } else { 20.0 };
        let width = ui.available_width();
        let cols = (((width + gap) / (340.0 + gap)).floor() as usize).clamp(1, 4);
        let card_w = (width - (cols - 1) as f32 * gap) / cols as f32;
        let height = 182.0;
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::List).accessibility_label(format!("NVDA add-ons, {}", rows.len())), |ui| {
            for chunk in rows.chunks(cols) {
                let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                // Only cards on screen or near it are built (see `widgets::row_needed`).
                let wanted = chunk.iter().any(|(row, _)| widgets::focus_wanted(self.focus.as_ref(), &row.key()));
                if !widgets::row_needed(ui, area, wanted) {
                    ui.add_space(16.0);
                    continue;
                }
                for (column, (row, here)) in chunk.iter().enumerate() {
                    let rect = egui::Rect::from_min_size(area.min + egui::vec2((card_w + gap) * column as f32, 0.0), egui::vec2(card_w, height));
                    let hover = ui.rect_contains_pointer(rect);
                    let mut card = ui.new_child(UiBuilder::new().id_salt(("nvda-card", row.key())).max_rect(rect.shrink(18.0)).layout(egui::Layout::top_down(egui::Align::Min)).accessibility_role(Role::ListItem).accessibility_label(row.name.clone()));
                    // The whole card opens the add-on's details, as on Apps; what the card shows is
                    // read with it (1.3.1, 2.1.1).
                    let open = card.interact(rect, card.scope_id().with("nvda-card-open"), egui::Sense::click());
                    let open_name = format!("{} details", row.name);
                    open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &open_name));
                    self.take_focus(&details_target(&row.key()), &open);
                    if open.gained_focus() {
                        open.scroll_to_me(None);
                    }
                    let edge = if open.has_focus() { egui::Stroke::new(2.0, t.accent_ink) } else { egui::Stroke::new(1.0, if hover { t.card_hover_border } else { t.line }) };
                    ui.painter().rect(rect, 0.0, t.surface, edge, egui::StrokeKind::Inside);
                    if open.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.open_nvda_details(&row.key());
                    }
                    card.spacing_mut().item_spacing.y = 4.0;
                    let name = card.add(egui::Label::new(RichText::new(&row.name).size(15.0).family(theme::semibold()).color(t.ink_strong)).truncate());
                    let heading = row.name.clone();
                    card.ctx().accesskit_node_builder(name.id, |node| {
                        node.set_role(Role::Heading);
                        node.set_level(2);
                        node.clear_value();
                        node.set_label(heading);
                    });
                    let mut details = Vec::new();
                    if !row.category.is_empty() {
                        details.push(row.category.clone());
                    }
                    if !row.version.is_empty() {
                        details.push(format!("Version {}", row.version));
                    }
                    if !row.publisher.is_empty() {
                        details.push(format!("By {}", row.publisher));
                    }
                    let details = details.join(" · ");
                    // Each line of the card is its own Tab stop (1.3.1, 2.1.1).
                    let r = card.add(egui::Label::new(RichText::new(&details).small().color(t.muted)).truncate());
                    crate::a11y::reachable(&card, &r, &details.replace(" · ", ", "));
                    r.on_hover_text(&details);
                    let status = status_text(row, here.as_ref());
                    let r = card.add(egui::Label::new(RichText::new(&status).small().color(t.muted)).truncate());
                    crate::a11y::reachable(&card, &r, &status);
                    if !row.description.is_empty() {
                        crate::a11y::text_lines(&mut card, &row.description, 2);
                    }
                    if let Source::GitHub { problem: Some(problem), .. } = &row.source {
                        let r = card.add(egui::Label::new(RichText::new(problem).small().color(t.muted)).truncate());
                        crate::a11y::reachable(&card, &r, problem);
                        r.on_hover_text(problem);
                    }
                    let actions = egui::Rect::from_min_max(egui::pos2(rect.left() + 18.0, rect.bottom() - 18.0 - theme::control_h(ui)), rect.right_bottom() - egui::vec2(18.0, 18.0));
                    let mut bar = card.new_child(UiBuilder::new().max_rect(actions).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    widgets::right_aligned(&mut bar, &format!("nvda-card-actions-{}", row.key()), |ui| self.addon_actions(ui, row, here.as_ref(), Where::List));
                }
                ui.add_space(16.0);
            }
        });
    }

    /// Install (or Download when NVDA isn't here), or Update and Remove; the button says what it
    /// is doing while it works; then "More actions". Remove asks first, like Uninstall on Apps.
    fn addon_actions(&mut self, ui: &mut Ui, row: &Row, here: Option<&Installed>, place: Where) {
        let t = theme::Tokens::get(ui.ctx());
        ui.spacing_mut().item_spacing.x = 8.0;
        let key = row.key();
        let target = place.action(&key);
        let width = 84.0;
        // Under the list view each button has an Alt shortcut, said as its description.
        let list = place == Where::ListView;
        let button = |ui: &mut Ui, text: &str, name: &str, shortcut: egui::Key, kind: Kind| -> (egui::Response, bool) {
            if list {
                let kind = if kind == Kind::TableUpdate { Kind::Primary } else { kind };
                crate::list_view::shortcut_button(ui, text, name, shortcut, kind)
            } else {
                let r = widgets::labelled_button(ui, text, name, kind, width);
                let clicked = r.clicked();
                (r, clicked)
            }
        };
        if let Some((_, work, _)) = self.nvda.job.as_ref().filter(|(k, _, _)| k.eq_ignore_ascii_case(&key)) {
            // The button stays where it was while it works, so focus stays on it (2.4.3); the
            // status line says when it's done.
            let text = work.doing();
            let r = widgets::labelled_button(ui, text, &format!("{text} {}", row.name), Kind::Secondary, width);
            ui.ctx().accesskit_node_builder(r.id, |node| node.set_busy());
            self.take_focus(&target, &r);
            self.nvda_more_menu(ui, row, here, place);
            return;
        }
        let nvda_here = self.nvda.loaded.as_ref().is_some_and(|l| l.nvda.is_some());
        let installable = match &row.source {
            Source::Store(_) => self.nvda.entry(row).is_some(),
            Source::GitHub { asset, .. } => asset.is_some(),
        };
        let mut clicked = None;
        match here.map(|h| &h.status) {
            None if !nvda_here => {
                // NVDA isn't installed here: the add-on can be downloaded, to install elsewhere.
                if installable {
                    let (r, go) = button(ui, "Download", &format!("Download {}", row.name), egui::Key::L, Kind::Primary);
                    let about = "Saves the add-on file to your Downloads folder.";
                    crate::a11y::describe(ui, &r, &if list { format!("Alt+L. {about}") } else { about.to_string() });
                    self.take_focus(&target, &r);
                    if go {
                        clicked = Some(Work::Download);
                    }
                }
            }
            None => {
                if installable {
                    let (r, go) = button(ui, "Install", &format!("Install {}", row.name), egui::Key::I, Kind::Primary);
                    self.take_focus(&target, &r);
                    if go {
                        clicked = Some(Work::Install);
                    }
                }
            }
            Some(Status::RemoveAtRestart) => {
                let r = ui.label(RichText::new("Removed when NVDA restarts.").small().color(t.muted));
                crate::a11y::reachable(ui, &r, "Removed when NVDA restarts.");
            }
            Some(_) => {
                let update = self.nvda.has_update(row);
                if update {
                    let label = format!("Update {} to {}", row.name, row.version);
                    let (r, go) = button(ui, "Update", &label, egui::Key::U, Kind::TableUpdate);
                    self.take_focus(&target, &r);
                    if go {
                        clicked = Some(Work::Update);
                    }
                }
                let (r, remove) = button(ui, "Remove", &format!("Remove {}", row.name), egui::Key::R, Kind::Secondary);
                if !update {
                    self.take_focus(&target, &r);
                }
                if remove {
                    self.ask_to_remove(&key, place);
                }
            }
        }
        if let Some(work) = clicked {
            let ctx = ui.ctx().clone();
            self.start_nvda(&ctx, row, work, target);
        }
        self.nvda_more_menu(ui, row, here, place);
    }

    /// The list view: one list of the add-ons ("DecTalk, installed 2.1, update available"), then
    /// the selected add-on's buttons, each with an Alt shortcut: Details, Install, Update or
    /// Download, Remove, and More actions.
    fn addon_list(&mut self, ui: &mut Ui, rows: &[(Row, Option<Installed>)]) {
        use crate::list_view::{shortcut_button, ListAction, ListItem};
        let items: Vec<ListItem> = rows
            .iter()
            .map(|(row, here)| {
                let key = row.key();
                let state = match self.nvda.job.as_ref().filter(|(k, _, _)| k.eq_ignore_ascii_case(&key)) {
                    Some((_, work, _)) => work.doing().trim_end_matches('…').to_lowercase(),
                    None => {
                        let mut words = status_text(row, here.as_ref());
                        if here.is_some() && self.nvda.has_update(row) {
                            words.push_str(", update available");
                        }
                        let mut chars = words.chars();
                        chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
                    }
                };
                ListItem::new(key, row.name.clone(), state)
            })
            .collect();
        // Focus sent to one of an add-on's controls: that add-on is selected. Its name or card
        // means the list.
        let mut take_focus = false;
        if let Some(FocusTarget::Named(n)) = self.focus.clone()
            && let Some((kind, key)) = n.split_once(':')
            && matches!(kind, "nvda" | "nvda-menu" | "nvda-details")
            && let Some((row, _)) = rows.iter().find(|(r, _)| r.key().eq_ignore_ascii_case(key))
        {
            self.nvda.selected = Some(row.key());
            if kind == "nvda-details" || self.nvda.list_focused {
                take_focus = true;
                self.focus = None;
            }
        }
        let height = crate::list_view::list_height(ui);
        let (action, list_focused) = crate::list_view::list_view(ui, "nvda", "NVDA add-ons", &items, &mut self.nvda.selected, height, take_focus);
        self.nvda.list_focused = list_focused;

        let selected = self.nvda.selected.clone();
        if let Some((row, here)) = rows.iter().find(|(r, _)| selected.as_deref() == Some(r.key().as_str())) {
            let key = row.key();
            ui.add_space(12.0);
            let dialog_before = self.dialog.is_some();
            let job_before = self.nvda.job_focus.is_some();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                let (_, details) = shortcut_button(ui, "Details", &format!("{} details", row.name), egui::Key::D, Kind::Secondary);
                if details {
                    self.open_nvda_details(&key);
                }
                self.addon_actions(ui, row, here.as_ref(), Where::ListView);
            });
            // Started with a shortcut in the list: focus comes back to the list after a dialog,
            // and when the job finishes.
            if list_focused {
                if !dialog_before && self.dialog.is_some() {
                    self.dialog_return = Some(details_target(&key));
                }
                if !job_before && self.nvda.job_focus.is_some() {
                    self.nvda.job_focus = Some(details_target(&key));
                }
            }
            let description = row.description.trim();
            if !description.is_empty() {
                ui.add_space(8.0);
                let t = theme::Tokens::get(ui.ctx());
                let r = ui.add(egui::Label::new(RichText::new(description).color(t.muted)).wrap());
                crate::a11y::reachable(ui, &r, description);
            }
        }
        match action {
            Some(ListAction::Activate(key)) => self.open_nvda_details(&key),
            Some(ListAction::Menu(key)) => self.open_menu_for = Some(key),
            None => {}
        }
    }

    /// Opens "Remove X?"; focus comes back to the button that asked.
    fn ask_to_remove(&mut self, key: &str, place: Where) {
        self.dialog = Some(Dialog::NvdaRemove(key.to_string()));
        self.dialog_opened = false;
        self.dialog_return = Some(place.action(key));
    }

    /// Starts a job on an add-on, unless another is running (then says to wait); focus goes to
    /// `back` when it finishes.
    fn start_nvda(&mut self, ctx: &egui::Context, row: &Row, work: Work, back: FocusTarget) {
        if let Some((other, doing)) = self.nvda.job.as_ref().map(|(k, w, _)| (k.clone(), *w)) {
            let other = self.nvda.name_of(&other);
            self.set_status(format!("Wait until {} {} finishes, then try again.", doing.doing().trim_end_matches('…').to_lowercase(), other));
            return;
        }
        let client = Arc::clone(&self.client);
        self.nvda.start(&client, row, work, ctx);
        self.nvda.job_focus = Some(back.clone());
        self.focus = Some(back);
        self.set_status(format!("{} {}.", match work {
            Work::Install => "Installing",
            Work::Update => "Updating",
            Work::Remove => "Removing",
            Work::Download => "Downloading",
        }, row.name));
    }

    /// The "More actions for X" menu, like the Apps page's: Details, the add-on's web pages, and
    /// Remove….
    fn nvda_more_menu(&mut self, ui: &mut Ui, row: &Row, here: Option<&Installed>, place: Where) {
        let key = row.key();
        let size = theme::control_h(ui);
        let (button, shortcut) = if place == Where::ListView {
            crate::list_view::shortcut_button(ui, "More actions", &format!("More actions for {}", row.name), egui::Key::M, Kind::Secondary)
        } else {
            (widgets::menu_square(ui, &row.name, size), false)
        };
        self.take_focus(&place.menu(&key), &button);
        let ctx = ui.ctx().clone();
        let popup_id = ui.make_persistent_id(("nvda-more-menu", &key));
        // Alt+M, or the Applications key or Shift+F10 in the list, opens it as a click does.
        if place == Where::ListView && ((shortcut && !button.clicked()) || self.open_menu_for.as_deref() == Some(key.as_str())) {
            self.open_menu_for = None;
            egui::Popup::open_id(&ctx, popup_id);
            if self.nvda.list_focused {
                self.menu_from_list = Some(key.clone());
            }
        }
        let shown_before = ctx.data(|d| d.get_temp::<bool>(popup_id.with("popup-was-open"))).unwrap_or(false);
        let was_open = egui::Popup::is_id_open(&ctx, popup_id) && shown_before;
        let links = self.nvda.links(row);
        let removable = here.is_some_and(|h| !matches!(h.status, Status::RemoveAtRestart)) && self.nvda.job.as_ref().is_none_or(|(k, _, _)| !k.eq_ignore_ascii_case(&key));
        let mut chosen: Option<MenuChoice> = None;
        widgets::menu_popup_id(&button, popup_id, |ui| {
            crate::a11y::region(ui, Role::Menu, &format!("More actions for {}", row.name));
            let mut first = !was_open;
            let mut item = |ui: &mut Ui, label: &str, danger: bool, choice: MenuChoice| {
                let r = widgets::menu_item(ui, label, danger);
                if first {
                    r.request_focus();
                    first = false;
                }
                if r.clicked() {
                    chosen = Some(choice);
                }
            };
            if place != Where::Panel {
                item(ui, "Details", false, MenuChoice::Details);
            }
            for (label, url) in &links {
                item(ui, &format!("{label} ↗"), false, MenuChoice::Open(url.clone()));
            }
            if removable {
                item(ui, "Remove…", true, MenuChoice::Remove);
            }
        });
        // Opened from the list: closing it, opening a page or a dialog from it, all go back to
        // the list.
        let from_list = self.menu_from_list.as_deref() == Some(key.as_str());
        if from_list && shown_before && !egui::Popup::is_id_open(&ctx, popup_id) {
            self.menu_from_list = None;
            if chosen.is_none() {
                self.focus = Some(details_target(&key));
            }
        }
        let back = if from_list { details_target(&key) } else { place.menu(&key) };
        match chosen {
            Some(MenuChoice::Details) => self.open_nvda_details(&key),
            Some(MenuChoice::Open(url)) => {
                self.focus = Some(back);
                self.open_target(&url);
            }
            Some(MenuChoice::Remove) => {
                self.ask_to_remove(&key, place);
                self.dialog_return = Some(back);
            }
            None => {}
        }
    }

    /// Opens an add-on's details panel, with focus on its Close button.
    pub(crate) fn open_nvda_details(&mut self, key: &str) {
        let name = self.nvda.name_of(key);
        self.screen = Screen::NvdaDetails { key: key.to_string() };
        self.focus = Some(FocusTarget::Named("details-top".into()));
        self.set_status(format!("{name} details."));
    }

    /// Closes the panel; focus goes back to the add-on's name or card, shown on the page.
    fn close_nvda_details(&mut self, key: &str) {
        self.screen = Screen::Catalog;
        self.focus = Some(details_target(key));
        self.set_status("NVDA add-ons.");
    }

    /// An add-on's details, in a panel over the page like an app's: Previous, Next and Close; its
    /// name, publisher and version with its buttons; where it stands; its whole description; its
    /// facts (NVDA versions, licence, channel, ID); what's new; its web pages along the bottom.
    /// A modal dialog for a screen reader; Esc closes it; every line of text is its own line to
    /// read (1.3.1, 2.1.1, 2.4.3).
    pub(crate) fn nvda_details(&mut self, ui: &mut Ui, area: egui::Rect, key: &str) {
        let Some((row, here)) = self.nvda.row_by_key(key) else {
            self.screen = Screen::Catalog;
            return;
        };
        let ctx = ui.ctx().clone();
        let t = theme::Tokens::get(&ctx);
        if self.dialog.is_none() && !egui::Popup::is_any_open(&ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_nvda_details(key);
            return;
        }
        let mut close = false;
        egui::Area::new(egui::Id::unique("nvda-details-scrim")).order(egui::Order::Middle).fixed_pos(area.min).constrain(false).show(&ctx, |ui| {
            // Clickable, but not a Tab stop (2.4.7).
            let (rect, resp) = ui.allocate_exact_size(area.size(), egui::Sense::CLICK);
            ui.painter().rect_filled(rect, 0.0, theme::scrim(&t));
            ui.ctx().accesskit_node_builder(resp.id, |node| node.set_hidden());
            close = resp.clicked();
        });
        if close {
            self.close_nvda_details(key);
            return;
        }
        let width = (area.width() - 32.0).clamp(320.0, 1120.0).min(area.width());
        let height = (area.height() - 16.0).clamp(1.0, 800.0);
        let panel = egui::Rect::from_center_size(area.center(), egui::vec2(width, height));
        let order = self.nvda.order_keys();
        let at = order.iter().position(|k| k.eq_ignore_ascii_case(key));
        let previous = at.and_then(|i| i.checked_sub(1)).and_then(|i| order.get(i)).cloned();
        let next = at.and_then(|i| order.get(i + 1)).cloned();
        let entry = self.nvda.entry(&row).cloned();
        let links = self.nvda.links(&row);
        egui::Area::new(egui::Id::unique("nvda-details-panel")).order(egui::Order::Foreground).fixed_pos(panel.min).constrain(false).show(&ctx, |ui| {
            ui.set_min_size(panel.size());
            ui.set_max_size(panel.size());
            crate::a11y::region(ui, Role::Dialog, &format!("Add-on details: {}", row.name));
            // Modal: the screen reader keeps to the panel (4.1.2).
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| node.set_modal());
            let painter = ui.painter();
            painter.add(theme::shadow(&t).as_shape(panel, 0.0));
            painter.rect_filled(panel, 0.0, t.surface);
            painter.rect_stroke(panel, 0.0, egui::Stroke::new(1.0, t.line_strong), egui::StrokeKind::Inside);
            let interior = panel.shrink(1.0);
            ui.scope_builder(UiBuilder::new().max_rect(interior), |ui| {
                ui.set_clip_rect(interior);
                // The links' row grows to two lines or more when they don't fit on one (1.4.4).
                let footer_id = egui::Id::unique("nvda-details-footer-height");
                let footer_h = if links.is_empty() { 0.0 } else { ui.ctx().data(|d| d.get_temp::<f32>(footer_id)).unwrap_or(64.0).max(64.0) };
                let body_h = (interior.height() - footer_h).max(1.0);
                let scroll = egui::ScrollArea::vertical().id_salt("nvda-details-scroll").max_height(body_h).auto_shrink([false, false]);
                widgets::keyboard_scroll(ui, scroll, &format!("{} details", row.name), |ui| {
                    ui.set_width(ui.available_width());
                    egui::Frame::new().inner_margin(egui::Margin::same(theme::PAD as i8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.horizontal(|ui| {
                            widgets::hud(ui, "Add-on details", t.faint);
                            // Previous, Next, then Close: in the order they are seen (2.4.3).
                            widgets::right_aligned(ui, "nvda-details-top", |ui| {
                                if let Some(k) = &previous {
                                    let name = self.nvda.name_of(k);
                                    if crate::details::step_button(ui, true, &format!("Previous add-on: {name}"), &t) {
                                        self.open_nvda_details(k);
                                    }
                                }
                                if let Some(k) = &next {
                                    let name = self.nvda.name_of(k);
                                    if crate::details::step_button(ui, false, &format!("Next add-on: {name}"), &t) {
                                        self.open_nvda_details(k);
                                    }
                                }
                                let size = theme::control_h(ui);
                                let r = widgets::square(ui, widgets::Mark::Drawn(widgets::Glyph::Close), widgets::Tone::Raised, false, size);
                                let r = widgets::name_button(ui, r, "Close (Esc)");
                                self.take_focus(&FocusTarget::Named("details-top".into()), &r);
                                if r.clicked() {
                                    close = true;
                                }
                            });
                        });
                        let heading = ui.add(egui::Label::new(RichText::new(&row.name).size(theme::PAGE_TITLE).family(theme::semibold()).color(t.ink_strong)).wrap());
                        // The name is a Tab stop read as a heading.
                        crate::a11y::reachable_heading(ui, &heading, &row.name, 2);
                        let mut line = Vec::new();
                        if !row.version.is_empty() {
                            line.push(format!("Version {}", row.version));
                        }
                        if let Some(ms) = entry.as_ref().and_then(|e| e.get("submissionTime")).and_then(Value::as_i64)
                            && let Some(when) = chrono::DateTime::from_timestamp_millis(ms)
                        {
                            line.push(format!("Released {}", when.format("%B %-d, %Y")));
                        }
                        if !row.publisher.is_empty() {
                            line.push(format!("By {}", row.publisher));
                        }
                        // The text is in read-only text boxes that Tab reaches and the arrow keys
                        // read line by line: in a program a screen reader reads only what has focus.
                        if !line.is_empty() {
                            let mut doc = crate::markdown::Doc::new(ui);
                            doc.note(&line.join(" · "));
                            doc.show(ui, ("nvda-line", &row.key()), &format!("{} version", row.name));
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| self.addon_actions(ui, &row, here.as_ref(), Where::Panel));
                        let mut doc = crate::markdown::Doc::new(ui);
                        doc.para(&status_text(&row, here.as_ref()));
                        // The whole description, not the shortened one in the list.
                        let description = entry.as_ref().and_then(|e| e.get("description")).and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()).map(str::to_string).unwrap_or_else(|| row.description.clone());
                        if !description.is_empty() {
                            doc.heading("Description");
                            for paragraph in description.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
                                doc.para(paragraph);
                            }
                        }
                        doc.heading("About this add-on");
                        doc.lines(&facts(&row, entry.as_ref(), here.as_ref()));
                        let changes = entry.as_ref().and_then(|e| e.get("changelog")).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
                        if !changes.is_empty() {
                            doc.heading(&format!("What's new in {}", row.version));
                            let (blocks, _) = crate::markdown::parse(&changes, "");
                            doc.blocks(&blocks, false);
                        }
                        ui.add_space(8.0);
                        if let Some(url) = doc.show(ui, ("nvda-about", &row.key()), &format!("About {}", row.name)) {
                            self.open_target(&url);
                        }
                    });
                });
                if !links.is_empty() {
                    let top = interior.bottom() - footer_h;
                    ui.painter().hline(interior.x_range(), top + 0.5, t.hairline());
                    let bar = egui::Rect::from_min_max(egui::pos2(interior.left() + theme::PAD, top + 14.0), egui::pos2(interior.right() - theme::PAD, interior.bottom()));
                    let mut strip = ui.new_child(UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true)));
                    strip.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for (label, url) in &links {
                        let r = widgets::labelled_button(&mut strip, &format!("{label} ↗"), &format!("{label}, {}", row.name), Kind::Secondary, 0.0).on_hover_text(url.as_str());
                        strip.ctx().accesskit_node_builder(r.id, |node| node.set_role(Role::Link));
                        if r.clicked() {
                            self.open_target(url);
                        }
                    }
                    let needed = strip.min_rect().height() + 28.0;
                    if (needed.max(64.0) - footer_h).abs() > 0.5 {
                        strip.ctx().data_mut(|d| d.insert_temp(footer_id, needed));
                        strip.ctx().request_repaint();
                    }
                }
            });
        });
        if close {
            self.close_nvda_details(key);
        }
    }

    /// "Remove X?": Keep X has focus first; Remove X now starts it (3.3.4).
    pub(crate) fn nvda_remove_dialog(&mut self, ui: &mut Ui, key: &str, first: bool) -> bool {
        let Some((row, here)) = self.nvda.row_by_key(key) else { return true };
        let name = row.name.clone();
        let title = format!("Remove {name}?");
        crate::a11y::name_container(ui, &title);
        crate::a11y::heading(ui, &title, 2);
        let what = here.as_ref().map_or_else(|| name.clone(), |h| if h.version.is_empty() { name.clone() } else { format!("{name} {}", h.version) });
        crate::a11y::text(ui, format!("{what} will be removed from NVDA. If NVDA is running, it is removed when NVDA restarts."));
        ui.add_space(6.0);
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            let keep = crate::a11y::button(ui, &format!("Keep {name}"), "Closes this question without removing anything.");
            if first {
                keep.request_focus();
            }
            if keep.clicked() {
                self.set_status(format!("{name} was kept."));
                done = true;
            }
            if crate::a11y::button(ui, &format!("Remove {name} now"), "Removes it from NVDA.").clicked() {
                let back = self.dialog_return.take().unwrap_or_else(|| Where::List.action(key));
                // The button that asked is the one that shows "Removing…".
                let back = match &back {
                    FocusTarget::Named(n) if n.starts_with("nvda-panel-menu:") => Where::Panel.action(key),
                    FocusTarget::Named(n) if n.starts_with("nvda-menu:") => Where::List.action(key),
                    _ => back,
                };
                let ctx = ui.ctx().clone();
                self.start_nvda(&ctx, &row, Work::Remove, back);
                done = true;
            }
        });
        done
    }

    /// Takes a finished job's result; true when one finished this frame.
    fn take_nvda_job(&mut self) -> bool {
        let Some((key, _, rx)) = &self.nvda.job else { return false };
        let key = key.clone();
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(format!("{key}: the job stopped without a result.")),
        };
        self.nvda.job = None;
        self.nvda.scanned = None;
        self.nvda.rescan();
        match result {
            Ok(text) => self.set_status(text),
            Err(text) => {
                self.set_status(text.clone());
                log::line(format!("nvda: {text}"));
            }
        }
        if let Some(back) = self.nvda.job_focus.take() {
            self.focus = Some(back);
        }
        true
    }
}

/// The add-on's facts, one line each: NVDA versions, licence, channel, ID, what's installed.
fn facts(row: &Row, entry: Option<&Value>, here: Option<&Installed>) -> Vec<String> {
    let version = |field: &str| {
        let v = entry?.get(field)?;
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Some(format!("{}.{}.{}", n("major"), n("minor"), n("patch")).trim_end_matches(".0").to_string())
    };
    let text = |field: &str| entry.and_then(|e| e.get(field)).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let mut out = Vec::new();
    if !row.category.is_empty() {
        out.push(format!("Category: {}", row.category));
    }
    if !row.publisher.is_empty() {
        out.push(format!("Publisher: {}", row.publisher));
    }
    if !row.version.is_empty() {
        out.push(format!("Latest version: {}", row.version));
    }
    if let Some(here) = here {
        out.push(format!("On this computer: {}", installed_text(here)));
    }
    if let Some(min) = version("minNVDAVersion") {
        out.push(format!("Needs NVDA {min} or newer"));
    }
    if let Some(tested) = version("lastTestedVersion") {
        out.push(format!("Tested with NVDA {tested}"));
    }
    if let Some(note) = &row.untested {
        let mut chars = note.chars();
        let note: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
        out.push(format!("{note} on this computer, so NVDA may not run it"));
    }
    if let Some(licence) = text("license") {
        out.push(format!("Licence: {licence}"));
    }
    match &row.source {
        Source::Store(_) if entry.is_some() => {
            if let Some(channel) = text("channel") {
                out.push(format!("From the NVDA Add-on Store, {channel} channel"));
            }
        }
        Source::Store(_) => out.push("Not in the launcher's list".to_string()),
        Source::GitHub { repo, problem, .. } => {
            out.push(format!("From github.com/{repo}, not the NVDA Add-on Store"));
            if let Some(problem) = problem {
                out.push(problem.clone());
            }
        }
    }
    if !row.id.is_empty() {
        out.push(format!("Add-on ID: {}", row.id));
    }
    out
}

/// What an add-on's status says: installed and where it stands, not installed, or why it can't be.
fn status_text(row: &Row, here: Option<&Installed>) -> String {
    let text = match (here, &row.source) {
        (Some(here), _) => installed_text(here),
        (None, Source::GitHub { problem: Some(problem), .. }) => return problem.clone(),
        (None, _) => "Not installed".to_string(),
    };
    match &row.untested {
        Some(note) => format!("{text}, {note}"),
        None => text,
    }
}

/// "Installed 1.2", with where it stands.
fn installed_text(here: &Installed) -> String {
    match &here.status {
        Status::Enabled => format!("Installed {}", here.version),
        Status::Disabled => format!("Installed {}, disabled in NVDA", here.version),
        Status::InstallAtRestart => format!("Version {} installs when NVDA restarts", here.version),
        Status::UpdateAtRestart { to } => format!("Installed {}, updates to {to} when NVDA restarts", here.version),
        Status::RemoveAtRestart => format!("Installed {}, removed when NVDA restarts", here.version),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blindcraft_core::catalog::ListedRepo;

    fn entry(id: &str, name: &str) -> Value {
        serde_json::json!({"addonId": id, "displayName": name, "publisher": "p", "addonVersionName": "1.0", "description": "Says\n  the time."})
    }

    fn installed(id: &str, version: &str) -> Installed {
        Installed { id: id.into(), summary: String::new(), version: version.into(), store_channel: None, version_number: None, status: Status::Enabled }
    }

    fn release(tag: &str, with_file: bool) -> Result<Option<(blindcraft_core::release::Release, Option<Asset>, bool)>, String> {
        let asset = with_file.then(|| Asset { name: "x.nvda-addon".into(), size: 0, download_url: "https://example.invalid/x".into(), sha256: Some("ab".into()) });
        let release = blindcraft_core::release::release_from_pages("someone/x", tag, &[]);
        Ok(Some((release, asset, false)))
    }

    fn page(list: Vec<Value>, nvda_md: &str, github: Vec<Row>) -> NvdaAddons {
        let categories = nvda_list::parse(nvda_md);
        let mut rows = rows_of(&list, &categories);
        rows.extend(github);
        rows.sort_by_cached_key(|r| r.name.to_lowercase());
        NvdaAddons {
            loaded: Some(Loaded { nvda: None, version: None, list: Fetched { value: list, stale: false, fetched: None }, categories, rows }),
            ..NvdaAddons::default()
        }
    }

    #[test]
    fn rows_take_their_category() {
        let categories = nvda_list::parse("## Time\n\nClocks.\n\n- `clock` Clock\n");
        let rows = rows_of(&[entry("clock", "Clock"), entry("abc", "Abc  Tool"), entry("", "No id")], &categories);
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Clock", "Abc Tool"]);
        assert_eq!(rows[0].category, "Time");
        assert_eq!(rows[0].description, "Says the time.");
        assert_eq!(rows[1].category, "");
    }

    #[test]
    fn long_descriptions_are_cut_at_a_word() {
        let text = "word ".repeat(100);
        let cut = short(&text);
        assert!(cut.ends_with("word…"));
        assert!(cut.chars().count() <= DESCRIPTION_CHARS + 1);
    }

    #[test]
    fn filters() {
        let mut page = page(vec![entry("clock", "Clock"), entry("wordNav", "WordNav")], "## Time\n\nClocks.\n\n- `clock` Clock\n", vec![]);
        assert_eq!(page.shown().len(), 2);
        page.category = "Time".into();
        assert_eq!(page.shown().len(), 1);
        page.category.clear();
        page.query = "time".into();
        assert_eq!(page.shown().len(), 2, "both descriptions say the time");
        page.query = "wordnav".into();
        assert_eq!(page.shown().len(), 1);
        page.query.clear();
        page.section = Section::Installed;
        assert!(page.shown().is_empty());
    }

    #[test]
    fn sorting_and_update_all() {
        let mut older = entry("clock", "Clock");
        older["submissionTime"] = 1.into();
        let mut newer = entry("wordNav", "WordNav");
        newer["submissionTime"] = 2.into();
        newer["addonVersionNumber"] = serde_json::json!({"major": 2, "minor": 0, "patch": 0});
        let mut page = page(vec![newer, older, entry("abc", "Abc")], "", vec![]);
        let names = |page: &NvdaAddons| page.shown().iter().map(|&i| page.loaded.as_ref().unwrap().rows[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&page), ["Abc", "Clock", "WordNav"]);
        page.sort = AddonSort::NameDesc;
        assert_eq!(names(&page), ["WordNav", "Clock", "Abc"]);
        page.sort = AddonSort::Newest;
        assert_eq!(names(&page), ["WordNav", "Clock", "Abc"], "newest release first; no date last");
        assert_eq!(page.order_keys(), ["wordNav", "clock", "abc"]);
        assert_eq!(page.name_of("clock"), "Clock");
        assert!(page.update_keys().is_empty());
        page.installed = vec![Installed { version_number: None, ..installed("wordNav", "1.0") }];
        assert_eq!(page.row_by_key("wordnav").map(|(r, h)| (r.name, h.is_some())), Some(("WordNav".to_string(), true)));
    }

    #[test]
    fn github_add_ons_are_listed_installed_and_updated_by_their_repository() {
        let listed = ListedRepo { repo: "someone/agh-nvda".into(), name: Some("Audio Game Hub".into()) };
        let row = github_row("Games", &listed, release("v1.2", true), None, None);
        assert_eq!((row.name.as_str(), row.version.as_str(), row.publisher.as_str()), ("Audio Game Hub", "v1.2", "someone"));
        let no_file = github_row("Games", &ListedRepo { repo: "a/b".into(), name: None }, release("v3", false), None, None);
        assert!(matches!(&no_file.source, Source::GitHub { problem: Some(p), .. } if p.contains("no .nvda-addon")));
        let failed = github_row("Games", &ListedRepo { repo: "a/c".into(), name: None }, Err("offline".into()), None, None);
        assert!(matches!(&failed.source, Source::GitHub { problem: Some(p), .. } if p.contains("offline")));
        // With the catalog's Store-form entry it reads as a store add-on does.
        let store_form = serde_json::json!({ "addonId": "aghub", "displayName": "AGH", "description": "Plays audio games.", "publisher": "Someone <s@x.y>", "addonVersionName": "1.2.0" });
        let full = github_row("Games", &ListedRepo { repo: "someone/agh-nvda".into(), name: None }, release("v1.2", true), Some(store_form), None);
        assert_eq!(
            (full.name.as_str(), full.description.as_str(), full.publisher.as_str(), full.version.as_str(), full.id.as_str()),
            ("AGH", "Plays audio games.", "Someone", "1.2.0", "aghub")
        );

        let mut page = page(vec![entry("clock", "Clock")], "## Games\n\nGames.\n\n- [Audio Game Hub](https://github.com/someone/agh-nvda)\n", vec![row.clone(), no_file]);
        page.category = "Games".into();
        assert_eq!(page.shown().len(), 2);
        assert!(page.installed_of(&row).is_none(), "not installed until the launcher knows its ID");

        // Installed from its repository: the launcher remembers which ID it is.
        page.installed = vec![installed("aghub", "1.1")];
        page.sources.insert("aghub".into(), "Someone/AGH-nvda".into());
        assert_eq!(page.installed_of(&row).map(|a| a.id.as_str()), Some("aghub"));
        assert!(page.has_update(&row));
        page.section = Section::Updates;
        assert_eq!(page.shown().len(), 1);
        page.installed = vec![installed("aghub", "1.2")];
        assert!(!page.has_update(&row));
        page.section = Section::Installed;
        page.category.clear();
        assert_eq!(page.shown().len(), 1);
        assert!(page.not_listed().is_empty(), "it isn't also shown as not listed");
    }

    #[test]
    fn github_add_ons_older_than_this_nvda_are_marked() {
        let v = |a: u64, b: u64| serde_json::json!({ "major": a, "minor": b, "patch": 0 });
        let form = |min: Value, tested: Value| serde_json::json!({ "addonId": "x", "minNVDAVersion": min, "lastTestedVersion": tested });
        let note = |e: Value, nvda: &str| untested_note(Some(&e), nvda);
        assert_eq!(note(form(v(2024, 1), v(2026, 1)), "2026.3.3"), None);
        assert_eq!(note(form(v(2024, 1), v(2027, 1)), "2026.3.3"), None);
        assert_eq!(note(form(v(2019, 3), v(2025, 4)), "2026.3.3").as_deref(), Some("not tested with NVDA 2026.3.3"));
        assert_eq!(note(form(v(2027, 1), v(2027, 1)), "2026.3.3").as_deref(), Some("needs NVDA 2027.1 or newer"));
        assert_eq!(note(serde_json::json!({ "addonId": "x" }), "2026.1").as_deref(), Some("not tested with NVDA 2026.1"));
        assert_eq!(untested_note(None, "2026.3.3"), None, "nothing to tell without the catalog's entry");

        let old = github_row("Games", &ListedRepo { repo: "a/old".into(), name: None }, release("v1", true), Some(form(v(2019, 3), v(2024, 1))), Some("2026.3.3"));
        assert_eq!(status_text(&old, None), "Not installed, not tested with NVDA 2026.3.3");
        assert_eq!(status_text(&old, Some(&installed("x", "1.0"))), "Installed 1.0, not tested with NVDA 2026.3.3");
        assert!(facts(&old, None, None).iter().any(|f| f == "Not tested with NVDA 2026.3.3 on this computer, so NVDA may not run it"));
        let unknown = github_row("Games", &ListedRepo { repo: "a/old".into(), name: None }, release("v1", true), Some(form(v(2019, 3), v(2024, 1))), None);
        assert_eq!(status_text(&unknown, None), "Not installed", "no NVDA found, nothing to compare");
    }
}
