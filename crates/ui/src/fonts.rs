//! The Fonts page: the Craft apps' shared font store (Google Fonts, Noto and the sources added in
//! any Craft app), through ArtCraft's own font code (`craft-font-manager`, `craft-font-store`).
//! Fonts installed here are checked against their SHA-256 and, unless the user says otherwise,
//! copied into the user's font folder so every program can use them.
//!
//! Everything a sighted user gets is in words too: each family is a list item with a heading,
//! its details as text, and buttons named after the family ("Install Roboto").

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use craft_font_manager::Catalog;
use craft_font_manager::index::{Index, source_label};
use craft_font_manager::store::{Installer, MadeAvailable, NoStore, RemoveRequest, SuiteStore};
use egui::accesskit::Role;
use egui::{FontFamily, RichText, Ui, UiBuilder};

use blindcraft_core::release::human_size;
use blindcraft_native::log;

use crate::a11y;
use crate::app::{FocusTarget, LauncherApp};
use crate::theme;

/// Families shown at a time; "Show more" adds this many.
const PAGE: usize = 40;
/// How long after the last keystroke or filter change the number of matches is announced.
const ANNOUNCE_AFTER: Duration = Duration::from_millis(700);
/// How often the download and sharing choices are read again (another Craft app may change them).
const RECHECK: Duration = Duration::from_secs(3);
/// Font data loaded for the specimen lines, at most.
const SPECIMEN_BYTES: usize = 16 * 1024 * 1024;
const SPECIMEN_TEXT: &str = "The quick brown fox jumps over the lazy dog 0123456789";

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    #[default]
    All,
    Installed,
    Favourites,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Order {
    #[default]
    Catalog,
    Name,
    Styles,
}

impl Order {
    const ALL: [Order; 3] = [Order::Catalog, Order::Name, Order::Styles];

    fn label(self) -> &'static str {
        match self {
            Order::Catalog => "Default order",
            Order::Name => "Name",
            Order::Styles => "Most styles",
        }
    }
}

/// One family on the page.
#[derive(Clone, Debug)]
struct Row {
    family: String,
    /// The index's source id; empty for a family found only on this computer.
    source_id: String,
    /// The source's name (`Google Fonts`), or "On this computer".
    source: String,
    /// Lower case (`sans serif`); empty when unknown.
    category: String,
    designer: String,
    license: String,
    styles: usize,
    variable: bool,
    bytes: u64,
    scripts: Vec<String>,
    /// The family's folder in the store; empty for a family not in an index.
    dir: String,
    /// Installed on this computer (in the font store or the system's fonts).
    installed: bool,
    /// In the font store, so it can be removed here.
    in_store: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    Install,
    Remove,
}

pub(crate) struct Fonts {
    catalog: Arc<Catalog>,
    store: Option<Arc<dyn Installer>>,
    index: Option<Arc<Index>>,
    index_job: Option<Receiver<Result<Index, String>>>,
    rows: Vec<Row>,
    /// The catalog generation the installed marks were made from.
    generation: Option<u64>,
    started: bool,
    error: Option<String>,
    section: Section,
    query: String,
    category: String,
    source: String,
    script: String,
    variable_only: bool,
    order: Order,
    limit: usize,
    job: Option<(String, Work, Receiver<Result<String, String>>)>,
    /// When a filter last changed, for announcing the number of matches.
    changed: Option<Instant>,
    downloads: Option<(bool, Instant)>,
    craft_only: Option<(bool, Instant)>,
    specimens: BTreeSet<String>,
    specimen_bytes: usize,
    /// The installed fonts have been marked once; later rescans keep the list on screen.
    marked: bool,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            catalog: Arc::clone(Catalog::global()),
            store: None,
            index: None,
            index_job: None,
            rows: Vec::new(),
            generation: None,
            started: false,
            error: None,
            section: Section::All,
            query: String::new(),
            category: String::new(),
            source: String::new(),
            script: String::new(),
            variable_only: false,
            order: Order::Catalog,
            limit: PAGE,
            job: None,
            changed: None,
            downloads: None,
            craft_only: None,
            specimens: BTreeSet::new(),
            specimen_bytes: 0,
            marked: false,
        }
    }
}

/// The folders in the store that hold the index family whose folder is `dir` (as ArtCraft
/// Launcher finds them: the shallowest matches, so another source's `<source>/abel` isn't taken).
fn store_folder(families: Vec<(String, Vec<PathBuf>)>, dir: &str) -> Vec<PathBuf> {
    if dir.is_empty() {
        return Vec::new();
    }
    let matches: Vec<_> = families.into_iter().flat_map(|(_, folders)| folders).filter(|f| f.ends_with(dir)).collect();
    let depth = matches.iter().map(|f| f.components().count()).min();
    matches.into_iter().filter(|f| Some(f.components().count()) == depth).collect()
}

/// `text` with its first letter in upper case.
fn sentence_case(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn rows_of(index: &Index) -> Vec<Row> {
    index
        .families()
        .iter()
        .map(|f| Row {
            family: f.family.clone(),
            source_id: f.source.clone(),
            source: source_label(index, f).0.to_string(),
            category: f.categories.first().map(|c| c.replace('_', " ").to_lowercase()).unwrap_or_default(),
            designer: f.designer.clone(),
            license: f.license.clone(),
            styles: f.files.len(),
            variable: f.files.iter().any(|file| !file.axes.is_empty()),
            bytes: f.size(),
            scripts: f.scripts.clone(),
            dir: f.dir().to_string(),
            installed: false,
            in_store: false,
        })
        .collect()
}

fn license_name(code: &str) -> &str {
    match code {
        "OFL" => "SIL Open Font License",
        "APACHE2" => "Apache License 2.0",
        "UFL" => "Ubuntu Font Licence",
        other => other,
    }
}

impl Fonts {
    fn store(&mut self) -> Arc<dyn Installer> {
        let catalog = Arc::clone(&self.catalog);
        Arc::clone(self.store.get_or_insert_with(|| match SuiteStore::for_user(catalog) {
            // As ArtCraft Launcher: downloads are allowed until the user turns them off.
            Some(store) => Arc::new(store.with_default_network(craft_font_store::Network::On)),
            None => Arc::new(NoStore),
        }))
    }

    /// Starts reading the indexes and scanning the installed fonts, and takes them in once done.
    fn refresh(&mut self) {
        let store = self.store();
        if !self.started {
            self.started = true;
            log::line("fonts: reading the font indexes and scanning installed fonts");
            self.catalog.scan_in_background();
            let (tx, rx) = mpsc::channel();
            let reader = Arc::clone(&store);
            let _ = std::thread::Builder::new().name("font-index".into()).spawn(move || {
                let _ = tx.send(reader.indexes().map_err(|e| e.to_string()));
            });
            self.index_job = Some(rx);
        }
        if let Some(rx) = &self.index_job {
            match rx.try_recv() {
                Ok(Ok(index)) => {
                    log::line(format!("fonts: {} families in the indexes", index.families().len()));
                    self.rows = rows_of(&index);
                    self.index = Some(Arc::new(index));
                    self.index_job = None;
                    self.generation = None;
                }
                Ok(Err(e)) => {
                    log::line(format!("fonts: the indexes could not be read: {e}"));
                    self.error = Some(format!("The list of fonts could not be read. {e}"));
                    self.index_job = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("The list of fonts could not be read.".into());
                    self.index_job = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.index_job.is_some() {
            return;
        }
        if !self.catalog.is_ready() {
            self.catalog.scan_in_background();
            return;
        }
        let generation = self.catalog.generation();
        if self.generation == Some(generation) {
            return;
        }
        self.generation = Some(generation);
        self.mark_installed(&store);
    }

    /// Marks the installed families, and adds the installed ones no index lists.
    fn mark_installed(&mut self, store: &Arc<dyn Installer>) {
        let faces = self.catalog.faces();
        let groups = craft_font_manager::installed::group(&faces);
        let installed: BTreeSet<String> = groups.iter().map(|g| g.name.to_lowercase()).collect();
        let store_families = store.store_families();
        self.rows.retain(|r| !r.source_id.is_empty());
        for row in &mut self.rows {
            row.installed = installed.contains(&row.family.to_lowercase());
            row.in_store = !store_folder(store_families.clone(), &row.dir).is_empty();
            row.installed |= row.in_store;
        }
        let mut known: BTreeSet<String> = self.rows.iter().map(|r| r.family.to_lowercase()).collect();
        for group in groups {
            if known.insert(group.name.to_lowercase()) {
                self.rows.push(Row {
                    family: group.name.clone(),
                    source_id: String::new(),
                    source: "On this computer".into(),
                    category: String::new(),
                    designer: String::new(),
                    license: String::new(),
                    styles: group.faces.len(),
                    variable: false,
                    bytes: 0,
                    scripts: Vec::new(),
                    dir: String::new(),
                    installed: true,
                    in_store: false,
                });
            }
        }
        self.marked = true;
        log::line(format!("fonts: {} installed families marked", self.rows.iter().filter(|r| r.installed).count()));
    }

    /// The list is read and the installed fonts marked (a rescan after an install keeps it ready).
    fn ready(&self) -> bool {
        self.index_job.is_none() && self.marked
    }

    /// Waiting for a rescan of the installed fonts.
    fn rescanning(&self) -> bool {
        self.generation.is_none()
    }

    fn downloads_allowed(&mut self) -> bool {
        match self.downloads {
            Some((on, at)) if at.elapsed() < RECHECK => on,
            _ => {
                let on = self.store().downloads_allowed();
                self.downloads = Some((on, Instant::now()));
                on
            }
        }
    }

    fn craft_apps_only(&mut self) -> bool {
        match self.craft_only {
            Some((on, at)) if at.elapsed() < RECHECK => on,
            _ => {
                let on = self.store().craft_apps_only();
                self.craft_only = Some((on, Instant::now()));
                on
            }
        }
    }

    fn filtered(&self) -> bool {
        self.variable_only || [&self.query, &self.category, &self.source, &self.script].iter().any(|s| !s.is_empty())
    }

    fn clear_filters(&mut self) {
        self.query.clear();
        self.category.clear();
        self.source.clear();
        self.script.clear();
        self.variable_only = false;
    }

    fn matches(&self, row: &Row, favourites: &BTreeSet<String>, needle: &str) -> bool {
        (self.section != Section::Installed || row.installed)
            && (self.section != Section::Favourites || favourites.contains(&row.family))
            && (self.category.is_empty() || row.category == self.category)
            && (self.source.is_empty() || row.source == self.source)
            && (self.script.is_empty() || row.scripts.contains(&self.script))
            && (!self.variable_only || row.variable)
            && (needle.is_empty() || row.family.to_lowercase().contains(needle) || row.designer.to_lowercase().contains(needle))
    }

    /// The rows that pass the filters, in the chosen order.
    fn shown(&self, favourites: &BTreeSet<String>) -> Vec<usize> {
        let needle = self.query.trim().to_lowercase();
        let mut shown: Vec<usize> = (0..self.rows.len()).filter(|i| self.matches(&self.rows[*i], favourites, &needle)).collect();
        match self.order {
            Order::Catalog => {}
            Order::Name => shown.sort_by_cached_key(|i| self.rows[*i].family.to_lowercase()),
            Order::Styles => shown.sort_by_key(|i| std::cmp::Reverse(self.rows[*i].styles)),
        }
        shown
    }

    /// Installs or removes `row`'s family on a thread.
    fn start(&mut self, row: &Row, work: Work, ctx: &egui::Context) {
        let Some(index) = self.index.clone() else { return };
        let store = self.store();
        let (tx, rx) = mpsc::channel();
        let (name, source, dir) = (row.family.clone(), row.source_id.clone(), row.dir.clone());
        let ctx = ctx.clone();
        log::line(format!("fonts: {work:?} {name} ({source})"));
        let thread_name = name.clone();
        let spawned = std::thread::Builder::new().name("font-job".into()).spawn(move || {
            let name = thread_name;
            let result = match work {
                Work::Install => install(&*store, &index, &source, &name, &dir),
                Work::Remove => {
                    let folders = store_folder(store.store_families(), &dir);
                    store
                        .remove(&RemoveRequest::new(name.clone(), folders, true))
                        .map(|()| format!("{name} removed."))
                        .map_err(|e| format!("{name} was not removed: {e}"))
                }
            };
            log::line(format!("fonts: {work:?} {name}: {}", match &result {
                Ok(t) | Err(t) => t,
            }));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        match spawned {
            Ok(_) => self.job = Some((row.family.clone(), work, rx)),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Loads an installed family's first face for its specimen line. Returns the font family to
    /// draw it in, once loaded.
    fn specimen(&mut self, ctx: &egui::Context, family: &str) -> Option<FontFamily> {
        use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
        let key = format!("specimen/{family}");
        let font_family = FontFamily::Name(key.clone().into());
        if self.specimens.contains(&key) {
            return ctx.fonts(|f| f.definitions().families.contains_key(&font_family)).then_some(font_family);
        }
        if self.specimen_bytes >= SPECIMEN_BYTES {
            return None;
        }
        self.specimens.insert(key.clone());
        let faces = self.catalog.load_family(family);
        let face = faces.iter().find(|f| !f.info.italic && (f.info.weight - 400.0).abs() < 1.0).or_else(|| faces.first())?;
        if face.data.bytes.len() > 4 * 1024 * 1024 || self.specimen_bytes + face.data.bytes.len() > SPECIMEN_BYTES {
            return None;
        }
        self.specimen_bytes += face.data.bytes.len();
        let mut data = egui::FontData::from_owned(face.data.bytes.to_vec());
        data.index = face.data.index;
        ctx.add_font(FontInsert::new(&key, data, vec![InsertFontFamily { family: font_family, priority: FontPriority::Highest }]));
        None
    }
}

/// Installs a family and, as its "available to all programs" choice asks, copies it into the
/// user's font folder (ArtCraft Launcher's steps).
fn install(store: &dyn Installer, index: &Index, source: &str, name: &str, dir: &str) -> Result<String, String> {
    let family = index.family_from(source, name).ok_or_else(|| format!("{name} is no longer in the list of fonts."))?;
    store.install(index, family, &mut |_| {}).map_err(|e| format!("{name} was not installed: {e}"))?;
    let folder = store_folder(store.store_families(), dir);
    if folder.is_empty() {
        return Ok(format!("{name} installed, but the font store no longer lists it, so it was not copied to your font folder."));
    }
    if !store.available_to_all_supported() {
        return Ok(format!("{name} installed for the Craft apps."));
    }
    let share = store.shares(name, &folder);
    store.set_available_to_all_choice(name, &folder, share).map_err(|e| format!("{name} installed, but: {e}"))?;
    if !share {
        return Ok(format!("{name} installed for the Craft apps."));
    }
    match store.make_available(name, &folder).map_err(|e| format!("{name} installed, but it was not copied to your font folder: {e}"))? {
        MadeAvailable::Done => Ok(format!("{name} installed. Every program on this computer can use it.")),
        MadeAvailable::Refused(_) => Ok(format!(
            "{name} installed for the Craft apps only: a font on this computer already has the same name, so it was not copied to your font folder."
        )),
        _ => Ok(format!("{name} installed.")),
    }
}

impl LauncherApp {
    pub(crate) fn fonts_page(&mut self, ui: &mut Ui) {
        self.fonts.refresh();
        if !self.fonts.ready() || self.fonts.rescanning() || self.fonts.job.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        self.take_font_job();
        let favourites = self.settings.font_favourites.clone();
        let shown = self.fonts.shown(&favourites);
        if let Some(at) = self.fonts.changed {
            if at.elapsed() >= ANNOUNCE_AFTER {
                self.fonts.changed = None;
                let n = shown.len();
                self.set_status(if n == 1 { "1 font matches.".to_string() } else { format!("{n} fonts match.") });
            } else {
                ui.ctx().request_repaint_after(ANNOUNCE_AFTER);
            }
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            a11y::heading(ui, "Fonts", 2);
            a11y::secondary(
                ui,
                "Google Fonts and Noto, from the font store every Craft app shares. Fonts are checked before they are installed.",
            );
            ui.add_space(4.0);
            self.font_sections(ui, &favourites);
            self.font_filters(ui);
            self.font_choices(ui);
            if let Some(err) = self.fonts.error.clone() {
                a11y::error(ui, &err);
            }
            ui.add_space(6.0);
            if !self.fonts.ready() {
                a11y::text(ui, "Reading the list of fonts…");
                return;
            }
            let total = self.fonts.rows.len();
            let count = if shown.len() == total { format!("{total} fonts") } else { format!("{} of {total} fonts", shown.len()) };
            a11y::secondary(ui, &count);
            if shown.is_empty() {
                a11y::text(ui, "No fonts match.");
                if self.fonts.filtered() && a11y::button(ui, "Clear filters", "Shows every font again.").clicked() {
                    self.fonts.clear_filters();
                    self.fonts.changed = Some(Instant::now());
                }
                return;
            }
            self.font_list(ui, &shown, &favourites);
        });
    }

    fn take_font_job(&mut self) {
        let Some((family, work, rx)) = &self.fonts.job else { return };
        let (family, work) = (family.clone(), *work);
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(format!("{family}: the job stopped without a result.")),
        };
        self.fonts.job = None;
        self.fonts.generation = None;
        self.fonts.catalog.scan_in_background();
        match result {
            Ok(text) => {
                self.set_status(text);
                self.fonts.error = None;
            }
            Err(text) => {
                self.set_status(text.clone());
                self.fonts.error = Some(text);
            }
        }
        // Focus goes to the family's button again: Remove after an install, Install after a removal.
        let _ = work;
        self.focus = Some(FocusTarget::Named(format!("font:{family}")));
    }

    /// All fonts / Installed / Favourites, as tabs.
    fn font_sections(&mut self, ui: &mut Ui, favourites: &BTreeSet<String>) {
        let installed = self.fonts.rows.iter().filter(|r| r.installed).count();
        let ready = self.fonts.ready();
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label("Font sections"), |ui| {
            ui.horizontal_wrapped(|ui| {
                let sections = [
                    (Section::All, "All fonts".to_string()),
                    (Section::Installed, if ready { format!("Installed ({installed})") } else { "Installed".into() }),
                    (Section::Favourites, format!("Favourites ({})", favourites.len())),
                ];
                for (section, label) in sections {
                    let selected = self.fonts.section == section;
                    if a11y::tab(ui, &label, selected).clicked() && !selected {
                        self.fonts.section = section;
                        self.fonts.limit = PAGE;
                        self.fonts.changed = Some(Instant::now());
                    }
                }
            });
        });
    }

    /// Search, category, source, script, variable only and sort.
    fn font_filters(&mut self, ui: &mut Ui) {
        let before = (
            self.fonts.query.clone(),
            self.fonts.category.clone(),
            self.fonts.source.clone(),
            self.fonts.script.clone(),
            self.fonts.variable_only,
            self.fonts.order,
        );
        ui.horizontal_wrapped(|ui| {
            let hint = "Search fonts";
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.fonts.query)
                    .hint_text(hint)
                    .desired_width(240.0)
                    .min_size(egui::vec2(160.0, theme::TARGET)),
            );
            a11y::name(ui, &response, hint);
            a11y::describe(ui, &response, "Searches font names and designers.");
            a11y::focus_ring(ui, &response);
            if !self.fonts.query.is_empty() && a11y::button(ui, "Clear search", "Shows every font again.").clicked() {
                self.fonts.query.clear();
                response.request_focus();
            }
        });
        ui.horizontal_wrapped(|ui| {
            let categories: BTreeSet<String> = self.fonts.rows.iter().map(|r| r.category.clone()).filter(|c| !c.is_empty()).collect();
            combo(ui, "Category", "All categories", &mut self.fonts.category, categories.iter().map(|c| (c.clone(), sentence_case(c))));
            let sources: BTreeSet<String> = self.fonts.rows.iter().map(|r| r.source.clone()).collect();
            combo(ui, "Source", "All sources", &mut self.fonts.source, sources.iter().map(|s| (s.clone(), s.clone())));
            let scripts: Vec<(String, String)> =
                self.fonts.index.as_ref().map(|i| i.scripts().iter().map(|s| (s.id.clone(), s.name.clone())).collect()).unwrap_or_default();
            combo(ui, "Writing system", "All writing systems", &mut self.fonts.script, scripts.into_iter());
            ui.label("Sort");
            let response = egui::ComboBox::from_id_salt("font-sort")
                .selected_text(self.fonts.order.label())
                .show_ui(ui, |ui| {
                    for order in Order::ALL {
                        let r = ui.selectable_value(&mut self.fonts.order, order, order.label());
                        a11y::focus_ring(ui, &r);
                    }
                })
                .response;
            a11y::name(ui, &response, "Sort");
            a11y::focus_ring(ui, &response);
            let r = ui.checkbox(&mut self.fonts.variable_only, "Variable fonts only");
            a11y::describe(ui, &r, "Shows only fonts whose weight or width can be set to any value.");
            a11y::focus_ring(ui, &r);
            if self.fonts.filtered() && a11y::button(ui, "Clear filters", "Shows every font again.").clicked() {
                self.fonts.clear_filters();
            }
        });
        let after = (
            self.fonts.query.clone(),
            self.fonts.category.clone(),
            self.fonts.source.clone(),
            self.fonts.script.clone(),
            self.fonts.variable_only,
            self.fonts.order,
        );
        if before != after {
            self.fonts.limit = PAGE;
            self.fonts.changed = Some(Instant::now());
        }
    }

    /// "Allow font downloads" and "Make installed fonts available to all programs".
    fn font_choices(&mut self, ui: &mut Ui) {
        let mut downloads = self.fonts.downloads_allowed();
        if a11y::setting_toggle(ui, "Allow font downloads", &mut downloads, "Shared with ArtCraft and the other Craft apps.") {
            match self.fonts.store().allow_downloads(downloads) {
                Ok(()) => self.set_status(if downloads { "Font downloads allowed." } else { "Font downloads turned off." }),
                Err(e) => self.set_status(format!("The choice was not saved: {e}")),
            }
            self.fonts.downloads = None;
        }
        let store = self.fonts.store();
        if store.available_to_all_supported() {
            let mut all = !self.fonts.craft_apps_only();
            if a11y::setting_toggle(
                ui,
                "Make fonts I install available to all programs",
                &mut all,
                "Copies each font you install into your own font folder. Off: only the Craft apps can use them.",
            ) {
                match store.set_craft_apps_only(!all) {
                    Ok(()) => self.set_status(if all { "New fonts go to every program." } else { "New fonts are for the Craft apps only." }),
                    Err(e) => self.set_status(format!("The choice was not saved: {e}")),
                }
                self.fonts.craft_only = None;
            }
        } else if let Some(why) = store.available_to_all_unsupported() {
            a11y::secondary(ui, &why);
        }
    }

    fn font_list(&mut self, ui: &mut Ui, shown: &[usize], favourites: &BTreeSet<String>) {
        let limit = self.fonts.limit.min(shown.len());
        let downloads = self.fonts.downloads_allowed();
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::List).accessibility_label("Fonts"), |ui| {
            for &i in &shown[..limit] {
                let row = self.fonts.rows[i].clone();
                ui.push_id(("font", &row.source_id, &row.family), |ui| {
                    ui.scope_builder(UiBuilder::new().accessibility_role(Role::ListItem).accessibility_label(row.family.clone()), |ui| {
                        self.font_card(ui, &row, favourites.contains(&row.family), downloads);
                    });
                });
                ui.add_space(6.0);
            }
        });
        let left = shown.len() - limit;
        if left > 0 {
            let more = PAGE.min(left);
            let label = format!("Show {more} more ({left} not shown)");
            if a11y::button(ui, &label, "Adds more fonts to the end of the list.").clicked() {
                self.fonts.limit += PAGE;
                self.set_status(format!("{} fonts shown.", (limit + more)));
            }
        }
    }

    fn font_card(&mut self, ui: &mut Ui, row: &Row, favourite: bool, downloads: bool) {
        let p = theme::palette(ui.ctx().theme());
        egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.button_border))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                a11y::heading(ui, &row.family, 3);
                // The family drawn in itself, for those who can see it; the details below say
                // everything it shows, so the screen reader skips it.
                if row.installed
                    && let Some(family) = self.fonts.specimen(ui.ctx(), &row.family)
                {
                    let r = ui.add(egui::Label::new(RichText::new(SPECIMEN_TEXT).family(family).size(22.0)).truncate());
                    ui.ctx().accesskit_node_builder(r.id, |node| node.set_hidden());
                }
                let mut details = Vec::new();
                if !row.category.is_empty() {
                    details.push(sentence_case(&row.category));
                }
                details.push(if row.styles == 1 { "1 style".to_string() } else { format!("{} styles", row.styles) });
                if row.variable {
                    details.push("Variable".into());
                }
                details.push(row.source.clone());
                if !row.designer.is_empty() {
                    details.push(format!("By {}", row.designer));
                }
                if !row.license.is_empty() {
                    details.push(license_name(&row.license).to_string());
                }
                if row.bytes > 0 {
                    details.push(human_size(row.bytes));
                }
                a11y::secondary(ui, &details.join(" · "));
                let busy = self.fonts.job.as_ref().map(|(f, w, _)| (f == &row.family).then_some(*w)).unwrap_or(None);
                let state = match busy {
                    Some(Work::Install) => "Installing…",
                    Some(Work::Remove) => "Removing…",
                    None if row.in_store => "Installed from the font store.",
                    None if row.installed => "Installed on this computer.",
                    None => "Not installed.",
                };
                a11y::text(ui, state);
                ui.horizontal_wrapped(|ui| {
                    let target = FocusTarget::Named(format!("font:{}", row.family));
                    let other_job = self.fonts.job.is_some();
                    if busy.is_none() && !row.installed && !row.source_id.is_empty() {
                        let enabled = downloads && !other_job && self.fonts.index.is_some();
                        let r = ui
                            .add_enabled_ui(enabled, |ui| {
                                a11y::primary_button(ui, "Install", if downloads { "Downloads the font, checks it and installs it." } else { "Font downloads are turned off." })
                            })
                            .inner;
                        a11y::name(ui, &r, &format!("Install {}", row.family));
                        self.take_focus(&target, &r);
                        if r.clicked() {
                            self.fonts.start(row, Work::Install, ui.ctx());
                            self.focus = Some(FocusTarget::Named(format!("fontfav:{}", row.family)));
                            self.set_status(format!("Installing {}.", row.family));
                        }
                    }
                    if busy.is_none() && row.in_store {
                        let r = ui
                            .add_enabled_ui(!other_job, |ui| a11y::button(ui, "Remove", "Removes the font from the font store and your font folder."))
                            .inner;
                        a11y::name(ui, &r, &format!("Remove {}", row.family));
                        self.take_focus(&target, &r);
                        if r.clicked() {
                            self.fonts.start(row, Work::Remove, ui.ctx());
                            self.focus = Some(FocusTarget::Named(format!("fontfav:{}", row.family)));
                            self.set_status(format!("Removing {}.", row.family));
                        }
                    }
                    let r = a11y::toggle_button(ui, "Favourite", favourite, "Keeps the font in Favourites.");
                    a11y::name(ui, &r, &format!("Favourite {}", row.family));
                    self.take_focus(&FocusTarget::Named(format!("fontfav:{}", row.family)), &r);
                    // A family with no Install or Remove button takes the focus here.
                    if busy.is_none() && (row.source_id.is_empty() && !row.in_store) {
                        self.take_focus(&target, &r);
                    }
                    if r.clicked() {
                        if favourite {
                            self.settings.font_favourites.remove(&row.family);
                            self.set_status(format!("{} removed from Favourites.", row.family));
                        } else {
                            self.settings.font_favourites.insert(row.family.clone());
                            self.set_status(format!("{} added to Favourites.", row.family));
                        }
                        self.save_settings();
                    }
                });
            });
    }
}

/// A labelled drop-down of `(value, label)` choices with an "all" choice (the empty value).
fn combo(ui: &mut Ui, label: &str, all: &str, value: &mut String, options: impl Iterator<Item = (String, String)>) {
    let options: Vec<(String, String)> = options.collect();
    let shown = options.iter().find(|(v, _)| v == value).map_or(all.to_string(), |(_, l)| l.clone());
    ui.label(label);
    let response = egui::ComboBox::from_id_salt(("font-filter", label))
        .selected_text(shown)
        .height(320.0)
        .show_ui(ui, |ui| {
            let r = ui.selectable_value(value, String::new(), all);
            a11y::focus_ring(ui, &r);
            for (v, l) in &options {
                let r = ui.selectable_value(value, v.clone(), l.as_str());
                a11y::focus_ring(ui, &r);
            }
        })
        .response;
    a11y::name(ui, &response, label);
    a11y::focus_ring(ui, &response);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_folder_takes_the_shallowest_match() {
        let fams = vec![
            ("Abel".to_string(), vec![PathBuf::from("/s/abel")]),
            ("Abel".to_string(), vec![PathBuf::from("/s/other/abel")]),
        ];
        assert_eq!(store_folder(fams.clone(), "abel"), vec![PathBuf::from("/s/abel")]);
        assert!(store_folder(fams, "").is_empty());
    }

    #[test]
    fn bundled_index_gives_rows() {
        let index = craft_font_manager::index::bundled().expect("bundled index");
        let rows = rows_of(&index);
        assert!(rows.len() > 1000, "{} rows", rows.len());
        let roboto = rows.iter().find(|r| r.family == "Roboto").expect("Roboto");
        assert_eq!(roboto.category, "sans serif");
        assert_eq!(roboto.source, "Google Fonts");
        assert!(roboto.styles > 0 && !roboto.dir.is_empty());
    }

    #[test]
    fn filters() {
        let mut fonts = Fonts::default();
        let index = craft_font_manager::index::bundled().expect("bundled index");
        fonts.rows = rows_of(&index);
        let favourites = BTreeSet::new();
        let all = fonts.shown(&favourites).len();
        fonts.query = "roboto".into();
        let some = fonts.shown(&favourites);
        assert!(some.len() < all && !some.is_empty());
        assert!(some.iter().all(|i| fonts.rows[*i].family.to_lowercase().contains("roboto") || fonts.rows[*i].designer.to_lowercase().contains("roboto")));
        fonts.section = Section::Favourites;
        assert!(fonts.shown(&favourites).is_empty());
    }
}
