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
use crate::settings::PageView;
use crate::theme;
use crate::widgets::{self, Kind};

/// The Craft apps' font preview server (ArtCraft Launcher's default), used while neither
/// `CRAFT_FONT_PREVIEW_URL` nor the font store's setting names another.
pub(crate) const DEFAULT_PREVIEW_SERVICE: &str = "https://fonts.artcraft.build";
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

/// One family on the page.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) family: String,
    /// The index's source id; empty for a family found only on this computer.
    pub(crate) source_id: String,
    /// The source's name (`Google Fonts`), or "On this computer".
    pub(crate) source: String,
    /// Lower case (`sans serif`); empty when unknown.
    pub(crate) category: String,
    pub(crate) designer: String,
    pub(crate) license: String,
    pub(crate) styles: usize,
    pub(crate) variable: bool,
    pub(crate) bytes: u64,
    pub(crate) scripts: Vec<String>,
    /// The family's folder in the store; empty for a family not in an index.
    pub(crate) dir: String,
    /// Installed on this computer (in the font store or the system's fonts).
    pub(crate) installed: bool,
    /// In the font store, so it can be removed here.
    pub(crate) in_store: bool,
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
    pub(crate) query: String,
    category: String,
    source: String,
    script: String,
    variable_only: bool,
    order: Order,
    job: Option<(String, Work, Receiver<Result<String, String>>)>,
    /// When a filter last changed, for announcing the number of matches.
    changed: Option<Instant>,
    downloads: Option<(bool, Instant)>,
    craft_only: Option<(bool, Instant)>,
    specimens: BTreeSet<String>,
    specimen_bytes: usize,
    /// The installed fonts have been marked once; later rescans keep the list on screen.
    marked: bool,
    /// The font selected in the list view ([`list_key`]).
    pub(crate) selected: Option<String>,
    /// The list view had focus last frame: focus sent to the selected font's buttons by an
    /// action started there (a shortcut) comes back to the list.
    list_focused: bool,
    /// The preview bar's text (empty for the default sentence) and size in points.
    sample: String,
    size: u16,
    /// Small previews of fonts not installed, fetched from the font store's preview service.
    previews: Option<craft_font_store::preview::Previews>,
    preview_ok: bool,
    check_preview_after: f64,
    pending_previews: std::collections::HashMap<craft_font_store::preview::PreviewKey, String>,
    requested: BTreeSet<String>,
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
            job: None,
            changed: None,
            downloads: None,
            craft_only: None,
            specimens: BTreeSet::new(),
            specimen_bytes: 0,
            marked: false,
            selected: None,
            list_focused: false,
            sample: String::new(),
            size: 36,
            previews: None,
            preview_ok: false,
            check_preview_after: 0.0,
            pending_previews: std::collections::HashMap::new(),
            requested: BTreeSet::new(),
        }
    }
}

/// The folders in the store that hold the index family whose folder is `dir` (as ArtCraft
/// Launcher finds them: the shallowest matches, so another source's `<source>/abel` isn't taken).
pub(crate) fn store_folder(families: Vec<(String, Vec<PathBuf>)>, dir: &str) -> Vec<PathBuf> {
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

pub(crate) fn rows_of(index: &Index) -> Vec<Row> {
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

pub(crate) fn license_name(code: &str) -> &str {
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
            // As ArtCraft Launcher: downloads are allowed until the user turns them off, and the
            // samples of fonts not installed come from ArtCraft's preview server, unless
            // `CRAFT_FONT_PREVIEW_URL` or the font store's own setting names another.
            Some(store) => Arc::new(store.with_default_preview_service(DEFAULT_PREVIEW_SERVICE).with_default_network(craft_font_store::Network::On)),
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

impl Fonts {
    /// The font to draw `row`'s sample in: the installed family itself, or a small preview of a
    /// family not installed (fetched once, in the background). Figtree until it has arrived.
    fn typeface(&mut self, ctx: &egui::Context, row: &Row) -> FontFamily {
        if row.installed {
            return self.specimen(ctx, &row.family).unwrap_or(FontFamily::Proportional);
        }
        let key = format!("preview/{}", row.family);
        let family = FontFamily::Name(key.clone().into());
        if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
            return family;
        }
        if self.requested.contains(&key) || self.specimen_bytes >= SPECIMEN_BYTES || !self.preview_ok {
            return FontFamily::Proportional;
        }
        use craft_font_store::preview::{Instance, PreviewKey, Subset};
        if let Some(pool) = &self.previews
            && let Some(f) = self.index.as_ref().and_then(|i| i.family_from(&row.source_id, &row.family))
            && f.is_curated()
            && let Some(file) = f.files.iter().min_by_key(|file| file.weight.abs_diff(400))
            && let Some(preview) = PreviewKey::new(&file.sha256, Instance::List, Subset::Ascii)
        {
            self.requested.insert(key.clone());
            self.pending_previews.insert(preview.clone(), key);
            pool.request(preview, 0);
        }
        FontFamily::Proportional
    }

    /// Starts the preview service once and takes in the previews that have arrived.
    fn poll_previews(&mut self, ctx: &egui::Context) {
        if self.previews.is_none() {
            let store = self.store();
            let wake = ctx.clone();
            self.previews = Some(
                craft_font_store::preview::Previews::new(store as Arc<dyn craft_font_store::PreviewStore>).on_ready(move || wake.request_repaint()),
            );
        }
        let Some(pool) = &self.previews else { return };
        let now = ctx.input(|i| i.time);
        if now >= self.check_preview_after {
            self.preview_ok = pool.available();
            self.check_preview_after = now + 3.0;
        }
        for result in pool.poll() {
            if let Some(name) = self.pending_previews.remove(&result.key)
                && let Ok(bytes) = result.font
                && self.specimen_bytes + bytes.len() <= SPECIMEN_BYTES
            {
                use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
                self.specimen_bytes += bytes.len();
                ctx.add_font(FontInsert::new(
                    &name,
                    egui::FontData::from_owned(bytes),
                    vec![InsertFontFamily { family: FontFamily::Name(name.clone().into()), priority: FontPriority::Highest }],
                ));
            }
        }
    }
}

/// Installs a family and, as its "available to all programs" choice asks, copies it into the
/// user's font folder (ArtCraft Launcher's steps).
pub(crate) fn install(store: &dyn Installer, index: &Index, source: &str, name: &str, dir: &str) -> Result<String, String> {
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
    /// The Fonts page, as ArtCraft Launcher's (`font_grid` there, MIT OR Apache-2.0): All fonts /
    /// Installed / Favorites with the count, categories, Filters and the view on one row; the
    /// preview bar; then the fonts as cards or rows, each drawn in its own typeface.
    pub(crate) fn fonts_page(&mut self, ui: &mut Ui) {
        let was_ready = self.fonts.ready();
        self.fonts.refresh();
        if !was_ready && self.fonts.ready() {
            // Said when it arrives, not only shown (4.1.3).
            self.set_status(format!("The list of fonts is ready: {} fonts.", self.fonts.rows.len()));
        }
        if !self.fonts.ready() || self.fonts.rescanning() || self.fonts.job.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        let ctx = ui.ctx().clone();
        self.fonts.poll_previews(&ctx);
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
        let before = (
            self.fonts.query.clone(),
            self.fonts.category.clone(),
            self.fonts.source.clone(),
            self.fonts.script.clone(),
            self.fonts.variable_only,
            self.fonts.order,
            self.fonts.section,
        );
        egui::ScrollArea::vertical().id_salt("fonts-page").auto_shrink([false, false]).show(ui, |ui| {
            crate::a11y::page_heading(ui, "Fonts");
            self.font_toolbar(ui, shown.len());
            ui.add_space(18.0);
            self.preview_bar(ui);
            if let Some(err) = self.fonts.error.clone() {
                ui.add_space(8.0);
                crate::a11y::error(ui, &err);
            }
            if !self.fonts.downloads_allowed() {
                ui.add_space(8.0);
                let r = ui.label(RichText::new("Font downloads are turned off. Turn them on in Settings, Fonts.").color(theme::Tokens::get(ui.ctx()).muted));
                a11y::reachable(ui, &r, "Font downloads are turned off. Turn them on in Settings, Fonts.");
            }
            ui.add_space(18.0);
            if !self.fonts.ready() {
                let r = ui.label(RichText::new("Reading the list of fonts…").color(theme::Tokens::get(ui.ctx()).muted));
                a11y::reachable(ui, &r, "Reading the list of fonts…");
                return;
            }
            if shown.is_empty() {
                let r = ui.label(RichText::new("No fonts found").color(theme::Tokens::get(ui.ctx()).muted));
                a11y::reachable(ui, &r, "No fonts found");
                if self.fonts.filtered() && widgets::button(ui, "Clear filters", Kind::Secondary, 0.0).clicked() {
                    self.fonts.clear_filters();
                }
                return;
            }
            // Every matching font is shown; previews load only for those on screen.
            match self.settings.fonts_view {
                PageView::List => self.font_list(ui, &shown, &favourites),
                PageView::Table => self.font_rows(ui, &shown, &favourites),
                PageView::Cards => self.font_cards(ui, &shown, &favourites),
            }
            ui.add_space(24.0);
        });
        let after = (
            self.fonts.query.clone(),
            self.fonts.category.clone(),
            self.fonts.source.clone(),
            self.fonts.script.clone(),
            self.fonts.variable_only,
            self.fonts.order,
            self.fonts.section,
        );
        if before != after {
            self.fonts.changed = Some(Instant::now());
        }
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
        let _ = work;
        self.focus = Some(FocusTarget::Named(format!("font:{family}")));
    }

    /// All fonts / Installed / Favorites at the left; the count, categories, Filters and the view
    /// at the right.
    fn font_toolbar(&mut self, ui: &mut Ui, shown: usize) {
        let installed = self.fonts.rows.iter().filter(|r| r.installed).count();
        let ready = self.fonts.ready();
        let mut wrap = false;
        ui.horizontal(|ui| {
            let sections = [
                (Section::All, widgets::Cell { label: "All fonts", tip: "", count: None }),
                (Section::Installed, widgets::Cell { label: "Installed", tip: "", count: ready.then_some(installed) }),
                (Section::Favourites, widgets::Cell { label: "Favorites", tip: "", count: None }),
            ];
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label("Font sections"), |ui| {
                widgets::cells(ui, &mut self.fonts.section, &sections, widgets::toolbar_h(ui));
            });
            // The count, Category, Filters, then the view: against the right edge and made in the
            // order they are seen, so Tab and the screen reader meet them that way (2.4.3). When
            // they don't fit beside the sections, they go on a row of their own (1.4.4).
            wrap = widgets::right_group_wraps(ui, "fonts-toolbar");
            if !wrap {
                widgets::right_aligned(ui, "fonts-toolbar", |ui| self.font_toolbar_right(ui, shown));
            }
        });
        if wrap {
            ui.add_space(8.0);
            ui.horizontal(|ui| widgets::right_aligned(ui, "fonts-toolbar", |ui| self.font_toolbar_right(ui, shown)));
        }
    }

    /// The count, Category, Filters and View, left to right.
    fn font_toolbar_right(&mut self, ui: &mut Ui, shown: usize) {
        let t = theme::Tokens::get(ui.ctx());
        let ready = self.fonts.ready();
            if ready {
                let total = self.fonts.rows.len();
                let count = if shown == total { format!("{total} fonts") } else { format!("{shown} of {total} fonts") };
                let r = ui.label(RichText::new(&count).small().color(t.muted));
                a11y::reachable(ui, &r, &count);
            }
            ui.scope(|ui| {
                widgets::dropdown_style(ui);
                let categories: BTreeSet<String> = self.fonts.rows.iter().map(|r| r.category.clone()).filter(|c| !c.is_empty()).collect();
                let shown_text = if self.fonts.category.is_empty() { "All categories".to_string() } else { self.fonts.category.clone() };
                let r = widgets::dropdown(ui, "font-category", |c| c.selected_text(RichText::new(shown_text).size(13.0)), |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    let r = crate::widgets::option(ui, &mut self.fonts.category, String::new(), "All categories");
                    a11y::focus_ring(ui, &r);
                    for c in &categories {
                        let r = crate::widgets::option(ui, &mut self.fonts.category, c.clone(), c.as_str());
                        a11y::focus_ring(ui, &r);
                    }
                });
                crate::a11y::name(ui, &r, "Category");
                widgets::paint_focus(ui, &r, &t);
            });
            self.filters_button(ui);
            let view = self.settings.fonts_view;
            let choices: Vec<(PageView, &str)> = PageView::ALL.into_iter().map(|v| (v, v.label())).collect();
            if let Some(choice) = widgets::view_menu(ui, view.glyph(), view, &choices) {
                self.settings.fonts_view = choice;
                self.save_settings();
                self.set_status(format!("Fonts as a {}.", choice.label().to_lowercase()).replace("a cards", "cards"));
            }
    }

    /// "Filters" (with the number in use), opening a panel: search, writing system, source, variable
    /// only, the order, and how many fonts match.
    fn filters_button(&mut self, ui: &mut Ui) {
        let t = theme::Tokens::get(ui.ctx());
        let active = usize::from(self.fonts.variable_only)
            + [&self.fonts.source, &self.fonts.script, &self.fonts.query].iter().filter(|v| !v.is_empty()).count();
        let label = if active == 0 { "Filters".to_string() } else { format!("Filters · {active}") };
        let button = widgets::button(ui, &label, Kind::Secondary, widgets::button_width(ui, &label, 90.0));
        if active > 0 {
            ui.painter().rect_stroke(button.rect, 0.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
        }
        let frame = egui::Frame::new().fill(t.sunken).stroke(egui::Stroke::new(1.0, t.line_strong));
        let favourites = self.settings.font_favourites.clone();
        egui::Popup::menu(&button)
            .align(egui::RectAlign::BOTTOM_END)
            .gap(8.0)
            .frame(frame)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(324.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                crate::a11y::region(ui, Role::Dialog, "Filters");
                egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 11)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Filters").size(14.0).strong().color(t.ink));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let r = ui.add(egui::Link::new(RichText::new("Reset").size(12.0).color(t.accent_ink)));
                            crate::a11y::name(ui, &r, "Reset filters");
                            if r.clicked() {
                                self.fonts.clear_filters();
                            }
                        });
                    });
                });
                ui.separator();
                egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let caption = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(11.0).color(t.muted));
                    let heading = caption(ui, "Search fonts");
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.fonts.query)
                            .hint_text(RichText::new("Search fonts").size(12.0).color(t.muted))
                            .desired_width(ui.available_width())
                            .min_size(egui::vec2(0.0, theme::table_control_h(ui))),
                    );
                    let _ = field.labelled_by(heading.id);
                    ui.add_space(10.0);
                    let scripts: Vec<(String, String)> =
                        self.fonts.index.as_ref().map(|i| i.scripts().iter().map(|s| (s.id.clone(), s.name.clone())).collect()).unwrap_or_default();
                    combo(ui, "Script", "Any script", &mut self.fonts.script, scripts.into_iter());
                    ui.add_space(10.0);
                    let sources: BTreeSet<String> = self.fonts.rows.iter().map(|r| r.source.clone()).collect();
                    combo(ui, "Source", "All sources", &mut self.fonts.source, sources.iter().map(|s| (s.clone(), s.clone())));
                    ui.add_space(10.0);
                    ui.separator();
                    let r = ui.checkbox(&mut self.fonts.variable_only, "Variable fonts only");
                    widgets::paint_focus(ui, &r, &t);
                    let r = ui.label(RichText::new("Continuous weight and optical axes").size(11.0).color(t.muted));
                    a11y::reachable(ui, &r, "Continuous weight and optical axes");
                    ui.separator();
                    caption(ui, "Sort by");
                    let orders = [
                        (Order::Catalog, widgets::Cell { label: "Catalog order", tip: "", count: None }),
                        (Order::Name, widgets::Cell { label: "Name (A–Z)", tip: "", count: None }),
                        (Order::Styles, widgets::Cell { label: "Styles", tip: "", count: None }),
                    ];
                    widgets::cells(ui, &mut self.fonts.order, &orders, 29.0);
                });
                ui.separator();
                egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 9)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let n = self.fonts.shown(&favourites).len();
                        let words = if n == 1 { "1 matching font".to_string() } else { format!("{n} matching fonts") };
                        let r = ui.label(RichText::new(&words).size(11.0).color(t.muted));
                        a11y::reachable(ui, &r, &words);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::sized_button(ui, "Done", "Done", Kind::Consent, egui::vec2(67.0, 28.0)).clicked() {
                                ui.close();
                            }
                        });
                    });
                });
            });
    }

    /// "Preview" with the sample text field, then the size slider (12 to 120 pt).
    fn preview_bar(&mut self, ui: &mut Ui) {
        let t = theme::Tokens::get(ui.ctx());
        // Narrow (large text, a small window): the size slider goes under the text, so nothing is
        // pushed past the window's edge (1.4.4).
        let stacked = ui.available_width() < 520.0;
        egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(egui::Margin::symmetric(13, 0)).show(ui, |ui| {
            let mut row = |ui: &mut Ui, part: u8| {
                ui.set_min_height(34.0);
                if part != 2 {
                let label = ui.label(RichText::new("Preview").size(11.0).color(t.muted));
                ui.separator();
                let size_w = if part == 1 { 0.0 } else { (ui.available_width() * 0.45).clamp(180.0, 244.0) };
                let text_w = (ui.available_width() - size_w - 2.0 * ui.spacing().item_spacing.x - 1.0).max(44.0);
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.fonts.sample)
                            .frame(egui::Frame::NONE)
                            .min_size(egui::vec2(0.0, 34.0))
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(text_w)
                            .hint_text(RichText::new(SPECIMEN_TEXT).color(t.muted)),
                    )
                    .labelled_by(label.id);
                widgets::paint_focus(ui, &r, &t);
                if part == 1 {
                    return;
                }
                widgets::rule(ui, 34.0);
                ui.add_space(4.0);
                }
                let size_label = ui.label(RichText::new("Size").size(11.0).color(t.muted));
                let rail = (ui.available_width() - 40.0 - ui.spacing().item_spacing.x).max(60.0);
                let slider = ui
                    .scope(|ui| {
                        ui.spacing_mut().slider_width = rail;
                        // At least 24 tall, so it's easy to hit (2.5.8).
                        ui.spacing_mut().interact_size.y = 24.0;
                        ui.add(egui::Slider::new(&mut self.fonts.size, 12..=120).step_by(1.0).show_value(false).trailing_fill(true))
                            .labelled_by(size_label.id)
                    })
                    .inner;
                widgets::paint_focus(ui, &slider, &t);
                // The slider uses the arrow keys itself.
                if slider.has_focus() {
                    crate::keys::claim_arrows(ui, slider.id);
                }
                ui.add_sized([40.0, 18.0], egui::Label::new(RichText::new(format!("{} pt", self.fonts.size)).monospace().size(11.0).color(t.muted)));
            };
            if stacked {
                ui.horizontal(|ui| row(ui, 1));
                ui.horizontal(|ui| row(ui, 2));
            } else {
                ui.horizontal(|ui| row(ui, 0));
            }
        });
    }

    fn sample_text(&self) -> String {
        if self.fonts.sample.trim().is_empty() { SPECIMEN_TEXT.to_string() } else { self.fonts.sample.clone() }
    }

    /// The list view: one list of the fonts ("Roboto, favorite, installed"), then the selected
    /// font's buttons (Install or Remove, Favorite, Details, each with an Alt shortcut) and its
    /// details in a read-only text box, with its preview. Fonts have no details page: Enter and
    /// Alt+D go to the details box.
    fn font_list(&mut self, ui: &mut Ui, shown: &[usize], favourites: &BTreeSet<String>) {
        use crate::list_view::{shortcut_button, ListAction, ListItem};
        use egui::Key;
        let busy = self.fonts.job.as_ref().map(|(f, w, _)| (f.clone(), *w));
        let items: Vec<ListItem> = shown
            .iter()
            .map(|&i| {
                let row = &self.fonts.rows[i];
                let mut state: Vec<&str> = Vec::new();
                if favourites.contains(&row.family) {
                    state.push("favorite");
                }
                state.push(match &busy {
                    Some((f, Work::Install)) if f == &row.family => "installing",
                    Some((f, Work::Remove)) if f == &row.family => "removing",
                    _ if row.in_store || row.installed || row.source_id.is_empty() => "installed",
                    _ => "not installed",
                });
                ListItem::new(list_key(row), row.family.clone(), state.join(", "))
            })
            .collect();
        // Focus sent to one of a font's controls: that font is selected. Its name means the list.
        let mut take_focus = false;
        if let Some(FocusTarget::Named(n)) = self.focus.clone()
            && let Some((kind, family)) = n.split_once(':')
            && matches!(kind, "font" | "fontfav" | "fonttitle" | "fontdetails")
            && let Some(&i) = shown.iter().find(|&&i| self.fonts.rows[i].family.eq_ignore_ascii_case(family))
        {
            self.fonts.selected = Some(list_key(&self.fonts.rows[i]));
            // Its name means the list; its buttons too, while the list had focus (a shortcut
            // pressed there, or a job it started finishing).
            if kind == "fonttitle" || (self.fonts.list_focused && matches!(kind, "font" | "fontfav")) {
                take_focus = true;
                self.focus = None;
            }
        }
        let height = crate::list_view::list_height(ui);
        let (action, list_focused) = crate::list_view::list_view(ui, "fonts", "Fonts", &items, &mut self.fonts.selected, height, take_focus);
        self.fonts.list_focused = list_focused;
        let Some(&i) = shown.iter().find(|&&i| self.fonts.selected.as_deref() == Some(list_key(&self.fonts.rows[i]).as_str())) else { return };
        let row = self.fonts.rows[i].clone();
        let mut details = matches!(action, Some(ListAction::Activate(_)));
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            let target = FocusTarget::Named(format!("font:{}", row.family));
            let other_job = busy.is_some();
            if let Some((family, work)) = &busy
                && family == &row.family
            {
                // The button stays while it works, so focus stays on it (2.4.3).
                let text = if *work == Work::Install { "Installing…" } else { "Removing…" };
                let r = widgets::labelled_button(ui, text, &format!("{text} {}", row.family), Kind::Secondary, 0.0);
                ui.ctx().accesskit_node_builder(r.id, |node| node.set_busy());
                self.take_focus(&target, &r);
            } else if row.in_store {
                let (r, remove) = ui.add_enabled_ui(!other_job, |ui| shortcut_button(ui, "Remove", &format!("Remove {}", row.family), Key::R, Kind::Secondary)).inner;
                self.take_focus(&target, &r);
                if remove {
                    self.fonts.start(&row, Work::Remove, ui.ctx());
                    self.set_status(format!("Removing {}.", row.family));
                }
            } else if !(row.installed || row.source_id.is_empty()) {
                let downloads = self.fonts.downloads_allowed();
                let enabled = downloads && !other_job && self.fonts.index.is_some();
                let (r, install) = ui.add_enabled_ui(enabled, |ui| shortcut_button(ui, "Install", &format!("Install {}", row.family), Key::I, Kind::Primary)).inner;
                if !downloads {
                    a11y::describe(ui, &r, "Alt+I. Font downloads are turned off in Settings, Fonts.");
                }
                self.take_focus(&target, &r);
                if install {
                    self.fonts.start(&row, Work::Install, ui.ctx());
                    self.set_status(format!("Installing {}.", row.family));
                }
            }
            let favourite = favourites.contains(&row.family);
            let text = if favourite { "Remove from Favorites" } else { "Add to Favorites" };
            let (r, star) = shortcut_button(ui, text, &format!("{text}, {}", row.family), Key::F, Kind::Secondary);
            self.take_focus(&FocusTarget::Named(format!("fontfav:{}", row.family)), &r);
            if star {
                if favourite {
                    self.settings.font_favourites.remove(&row.family);
                    self.set_status(format!("{} removed from Favorites.", row.family));
                } else {
                    self.settings.font_favourites.insert(row.family.clone());
                    self.set_status(format!("{} added to Favorites.", row.family));
                }
                self.save_settings();
            }
            let (_, pressed) = shortcut_button(ui, "Details", &format!("{} details", row.family), Key::D, Kind::Secondary);
            details |= pressed;
        });
        // Enter or Alt+D: the font's details in a dialog; closing it comes back to the list.
        if details {
            self.dialog = Some(crate::app::Dialog::FontDetails(list_key(&row)));
            self.dialog_opened = false;
            self.dialog_return = Some(FocusTarget::Named(format!("fonttitle:{}", row.family)));
        }
    }

    /// A font's details: a read-only text box the arrows read (as NVDA's Add-on Store shows an
    /// add-on's), with focus in it, then the preview in the font itself, then Close.
    pub(crate) fn font_details_dialog(&mut self, ui: &mut Ui, key: &str, first: bool) -> bool {
        let Some(row) = self.fonts.rows.iter().find(|r| list_key(r) == key).cloned() else { return true };
        let title = format!("{} details", row.family);
        a11y::name_container(ui, &title);
        a11y::heading(ui, &title, 2);
        let mut doc = crate::markdown::Doc::new(ui);
        doc.para(&font_details(&row));
        doc.para(if row.in_store || row.installed || row.source_id.is_empty() { "Installed." } else { "Not installed." });
        if !row.scripts.is_empty() {
            doc.para(&format!("Writing systems: {}", row.scripts.join(", ")));
        }
        let _ = doc.focus(first).show(ui, ("font-details", &row.family), &title);
        // The preview, in the font itself.
        let t = theme::Tokens::get(ui.ctx());
        let ctx = ui.ctx().clone();
        let family = self.fonts.typeface(&ctx, &row);
        let sample = self.sample_text();
        let r = ui.add(egui::Label::new(RichText::new(&sample).font(egui::FontId::new(f32::from(self.fonts.size), family)).color(t.ink)).wrap());
        let words = if row.installed { format!("Preview: {sample}, shown in {}", row.family) } else { format!("Preview: {sample}, a preview of {}", row.family) };
        a11y::reachable(ui, &r, &words);
        a11y::button(ui, "Close", "").clicked()
    }

    /// Cards, two or more across: the sample in the font's own typeface, a star, then the name,
    /// "category · styles · source" and Install (or Installed and Remove).
    fn font_cards(&mut self, ui: &mut Ui, shown: &[usize], favourites: &BTreeSet<String>) {
        let t = theme::Tokens::get(ui.ctx());
        let viewport = ui.ctx().content_rect().width();
        let gap = if viewport < 768.0 { 16.0 } else { 20.0 };
        let size = f32::from(self.fonts.size);
        let min_w = 340.0 * (size / 28.0).max(1.0);
        let width = ui.available_width();
        let cols = (((width + gap) / (min_w + gap)).floor() as usize).clamp(1, 6);
        let card_w = (width - (cols - 1) as f32 * gap) / cols as f32;
        let line = (size * 1.3).round();
        let foot = 64.0;
        let height = (line + 36.0 + foot).max(156.0);
        let sample = self.sample_text();
        let ctx = ui.ctx().clone();
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::List).accessibility_label("Fonts"), |ui| {
            for chunk in shown.chunks(cols) {
                let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                // Only cards on screen or near it are built (see `widgets::row_needed`).
                let wanted = chunk.iter().any(|&i| widgets::focus_wanted(self.focus.as_ref(), &self.fonts.rows[i].family));
                if !widgets::row_needed(ui, area, wanted) {
                    ui.add_space(16.0);
                    continue;
                }
                for (column, &i) in chunk.iter().enumerate() {
                    let row = self.fonts.rows[i].clone();
                    let rect = egui::Rect::from_min_size(area.min + egui::vec2((card_w + gap) * column as f32, 0.0), egui::vec2(card_w, height));
                    let hover = ui.ctx().animate_bool_with_time(ui.scope_id().with(("font-card", &row.family)), ui.rect_contains_pointer(rect), ui.style().animation_time);
                    ui.painter().rect(rect, 0.0, t.surface, egui::Stroke::new(1.0, t.line.lerp_to_gamma(t.card_hover_border, hover)), egui::StrokeKind::Inside);
                    let mut card = ui.new_child(
                        UiBuilder::new()
                            .id_salt(("font", &row.source_id, &row.family))
                            .max_rect(rect)
                            .accessibility_role(Role::ListItem)
                            .accessibility_label(row.family.clone()),
                    );
                    let rule = rect.bottom() - foot;
                    // The sample, drawn in the font: hidden from screen readers, which hear the name.
                    // The font is loaded only once its card is on screen.
                    let family = if ui.is_rect_visible(rect) { self.fonts.typeface(&ctx, &row) } else { FontFamily::Proportional };
                    let preview = egui::Rect::from_min_max(rect.min + egui::vec2(18.0, 0.0), egui::pos2(rect.right() - 54.0, rule));
                    let mut job = egui::text::LayoutJob::simple_singleline(sample.clone(), egui::FontId::new(size, family), t.ink);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(preview.width());
                    let galley = card.painter().layout_job(job);
                    card.painter().with_clip_rect(preview).galley(egui::pos2(preview.left(), preview.center().y - galley.size().y / 2.0), galley, t.ink);
                    card.painter().hline((rect.left() + 20.0)..=(rect.right() - 20.0), rule + 1.0, t.hairline());
                    let meta = egui::Rect::from_min_max(egui::pos2(rect.left() + 18.0, rule + 12.0), rect.right_bottom() - egui::vec2(116.0, 10.0));
                    card.scope_builder(UiBuilder::new().max_rect(meta), |ui| {
                        // The name is the card's first Tab stop; the details line under it is the next.
                        let name_rect = egui::Rect::from_min_size(meta.min, egui::vec2(meta.width(), 18.0));
                        self.font_title(ui, name_rect, &row, &row.family);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let name = ui.add(egui::Label::new(RichText::new(&row.family).strong()).truncate());
                        let family_name = row.family.clone();
                        ui.ctx().accesskit_node_builder(name.id, |node| {
                            node.set_role(Role::Heading);
                            node.set_level(2);
                            node.set_label(family_name);
                        });
                        let info = font_details(&row);
                        let r = ui.add(egui::Label::new(RichText::new(&info).small().color(t.muted)).truncate());
                        a11y::reachable(ui, &r, &info.replace(" · ", ", "));
                        r.on_hover_text(&info);
                    });
                    // The star after the name, so the screen reader hears which font it is first (1.3.2).
                    let star = egui::Rect::from_min_size(rect.right_top() + egui::vec2(-45.0, 11.0), egui::Vec2::splat(32.0));
                    self.font_star(&mut card, star, &row, favourites.contains(&row.family));
                    let action = egui::Rect::from_min_size(rect.right_bottom() - egui::vec2(110.0, 46.0), egui::vec2(92.0, 32.0));
                    card.scope_builder(UiBuilder::new().max_rect(action).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                        self.font_status(ui, &row, action.size());
                    });
                }
                ui.add_space(16.0);
            }
        });
    }

    /// The list: a table with Font, Preview, Styles & source and Status.
    fn font_rows(&mut self, ui: &mut Ui, shown: &[usize], favourites: &BTreeSet<String>) {
        let t = theme::Tokens::get(ui.ctx());
        let size = f32::from(self.fonts.size);
        let row_h = ((size * 1.3).round() + 2.0 * 14.0).max(64.0);
        let sample = self.sample_text();
        let ctx = ui.ctx().clone();
        // Narrower than its columns need (large text, a narrow window): it scrolls sideways (1.4.4).
        widgets::wide(ui, "font-table-scroll", 640.0, |ui| egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.table_outline)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let table = ui.scope_builder(UiBuilder::new().accessibility_role(Role::Table).accessibility_label(format!("Fonts, {} rows", shown.len())), |ui| {
                let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 33.0), egui::Sense::hover());
                ui.painter().rect_filled(head, 0.0, t.table_header);
                ui.painter().rect_filled(head.with_min_y(head.bottom() - 1.0), 0.0, t.table_outline);
                let w = head.width();
                let status = (head.right() - 24.0 - 120.0)..=(head.right() - 24.0);
                let star = (status.start() - 8.0 - 42.0)..=(status.start() - 8.0);
                let styles_on = w >= 760.0;
                let styles = (star.start() - 16.0 - 150.0)..=(star.start() - 16.0);
                let name = (head.left() + 24.0)..=(head.left() + 24.0 + (220.0f32).min(w * 0.3));
                let preview_end = if styles_on { *styles.start() - 16.0 } else { *star.start() - 16.0 };
                let preview = (*name.end() + 20.0)..=preview_end;
                // Every column, in the order seen: each has a header, and every row has a cell for
                // each, so a screen reader pairs each cell with its header (1.3.1).
                let mut columns: Vec<(&str, std::ops::RangeInclusive<f32>, bool)> = vec![("Font", name.clone(), false), ("Preview", preview.clone(), false)];
                if styles_on {
                    columns.push(("Styles & source", styles.clone(), false));
                }
                columns.push(("Favorite", star.clone(), true));
                columns.push(("Status", status.clone(), true));
                let mut head_row = ui.new_child(UiBuilder::new().id_salt("font-head").max_rect(head).accessibility_role(Role::Row).accessibility_label("Column headers"));
                let head_id = head_row.unique_id();
                ui.ctx().accesskit_node_builder(head_id, |node| node.set_row_index(0));
                for (column, (label, range, centre)) in columns.iter().enumerate() {
                    let rect = egui::Rect::from_x_y_ranges(range.clone(), head.y_range());
                    let layout = if *centre { egui::Layout::centered_and_justified(egui::Direction::LeftToRight) } else { egui::Layout::left_to_right(egui::Align::Center) };
                    let header = head_row.scope_builder(UiBuilder::new().max_rect(rect).layout(layout).accessibility_role(Role::ColumnHeader).accessibility_label(*label), |ui| {
                        // The star column has no room for its word on screen; it is still named.
                        if *label != "Favorite" {
                            let r = widgets::hud(ui, label, t.muted);
                            ui.ctx().accesskit_node_builder(r.id, |node| node.set_hidden());
                        }
                    });
                    ui.ctx().accesskit_node_builder(header.response.id, |node| {
                        node.set_row_index(0);
                        node.set_column_index(column);
                    });
                }
                for (n, &i) in shown.iter().enumerate() {
                    let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::hover());
                    // Only rows on screen or near it are built (see `widgets::row_needed`).
                    let wanted = widgets::focus_wanted(self.focus.as_ref(), &self.fonts.rows[i].family);
                    if !widgets::row_needed(ui, area, wanted) {
                        continue;
                    }
                    let row = self.fonts.rows[i].clone();
                    if ui.rect_contains_pointer(area) {
                        ui.painter().rect_filled(area, 0.0, t.table_row_hover);
                    }
                    if n + 1 < shown.len() {
                        ui.painter().rect_filled(area.with_min_y(area.bottom() - 1.0), 0.0, t.table_divider);
                    }
                    let mut r = ui.new_child(
                        UiBuilder::new().id_salt(("font-row", &row.source_id, &row.family)).max_rect(area).accessibility_role(Role::Row).accessibility_label(row.family.clone()),
                    );
                    let row_node = r.unique_id();
                    ui.ctx().accesskit_node_builder(row_node, |node| node.set_row_index(n + 1));
                    let centred = |range: std::ops::RangeInclusive<f32>, h: f32| egui::Rect::from_x_y_ranges(range, (area.center().y - h / 2.0)..=(area.center().y + h / 2.0));
                    let place = |ui: &Ui, cell: egui::Id, column: usize| {
                        ui.ctx().accesskit_node_builder(cell, |node| {
                            node.set_row_index(n + 1);
                            node.set_column_index(column);
                        });
                    };
                    let mut column = 0;
                    let mut kind = Vec::new();
                    if !row.category.is_empty() {
                        kind.push(sentence_case(&row.category));
                    }
                    if row.variable {
                        kind.push("Variable".to_string());
                    }
                    // Each cell's name is what it shows: a screen reader moving through the table speaks it.
                    let font_words = if kind.is_empty() { row.family.clone() } else { format!("{}, {}", row.family, kind.join(", ")) };
                    let cell = r.scope_builder(UiBuilder::new().max_rect(centred(name.clone(), 40.0)).accessibility_role(Role::Cell).accessibility_label(font_words.clone()), |ui| {
                        // Each text cell is a Tab stop read as the cell says (1.3.1, 2.1.1).
                        let title = ui.max_rect();
                        self.font_title(ui, title, &row, &font_words);
                        // In a narrow window the Styles & source column isn't shown; its text is
                        // still a Tab stop, after the name (1.3.1, 1.4.10).
                        if !styles_on {
                            let count = if row.styles == 1 { "1 style".to_string() } else { format!("{} styles", row.styles) };
                            widgets::readable(ui, title, "styles", &format!("{count}, {}", row.source));
                        }
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // The cell's name says it; the labels aren't read again.
                        let r = ui.add(egui::Label::new(RichText::new(&row.family).size(14.0).family(theme::semibold()).color(t.ink)).truncate());
                        a11y::said_already(ui, &r);
                        if !kind.is_empty() {
                            let r = ui.add(egui::Label::new(RichText::new(kind.join(" · ")).size(11.5).color(t.muted)).truncate());
                            a11y::said_already(ui, &r);
                        }
                    });
                    place(&r, cell.response.id, column);
                    column += 1;
                    // The preview is drawn in the font itself; its cell says in words what it shows.
                    // The font is loaded only once its row is on screen.
                    let family = if ui.is_rect_visible(area) { self.fonts.typeface(&ctx, &row) } else { FontFamily::Proportional };
                    let prect = egui::Rect::from_x_y_ranges(preview.clone(), area.y_range());
                    let shown_in = if row.installed { format!("{sample}, shown in {}", row.family) } else { format!("{sample}, a preview of {}", row.family) };
                    let cell = r.scope_builder(UiBuilder::new().max_rect(prect).accessibility_role(Role::Cell).accessibility_label(shown_in.clone()), |ui| {
                        widgets::readable(ui, prect, "preview", &shown_in);
                        let mut job = egui::text::LayoutJob::simple_singleline(sample.clone(), egui::FontId::new(size, family), t.ink);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(prect.width());
                        let galley = ui.painter().layout_job(job);
                        ui.painter().with_clip_rect(prect).galley(egui::pos2(prect.left(), prect.center().y - galley.size().y / 2.0), galley, t.ink);
                    });
                    place(&r, cell.response.id, column);
                    column += 1;
                    if styles_on {
                        let count = if row.styles == 1 { "1 style".to_string() } else { format!("{} styles", row.styles) };
                        let styles_words = format!("{count}, {}", row.source);
                        let cell = r.scope_builder(UiBuilder::new().max_rect(centred(styles.clone(), 34.0)).accessibility_role(Role::Cell).accessibility_label(styles_words.clone()), |ui| {
                            widgets::readable(ui, ui.max_rect(), "styles", &styles_words);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let r = ui.add(egui::Label::new(RichText::new(&count).size(12.5).color(t.muted)).truncate());
                            a11y::said_already(ui, &r);
                            let r = ui.add(egui::Label::new(RichText::new(&row.source).size(11.5).color(t.muted)).truncate());
                            a11y::said_already(ui, &r);
                        });
                        place(&r, cell.response.id, column);
                        column += 1;
                    }
                    let srect = centred(star.clone(), 34.0);
                    let favourite = favourites.contains(&row.family);
                    let star_words = if favourite { "Favorite" } else { "Not a favorite" };
                    let cell = r.scope_builder(UiBuilder::new().max_rect(srect).accessibility_role(Role::Cell).accessibility_label(star_words), |ui| {
                        self.font_star(ui, srect, &row, favourites.contains(&row.family));
                    });
                    place(&r, cell.response.id, column);
                    column += 1;
                    let srect = centred(status.clone(), 32.0);
                    let status_words = if row.in_store || row.installed || row.source_id.is_empty() { "Installed" } else { "Not installed" };
                    let cell = r.scope_builder(UiBuilder::new().max_rect(srect).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)).accessibility_role(Role::Cell).accessibility_label(status_words), |ui| {
                        self.font_status(ui, &row, srect.size());
                    });
                    place(&r, cell.response.id, column);
                }
                columns.len()
            });
            let (rows, cols) = (shown.len() + 1, table.inner);
            ui.ctx().accesskit_node_builder(table.response.id, |node| {
                node.set_row_count(rows);
                node.set_column_count(cols);
            });
        }));
    }

    /// The font's name as a Tab stop over `rect`, read as `words`, so Tab alone reaches it (1.3.1,
    /// 2.1.1). Fonts have no details panel, so it is text, not a button.
    fn font_title(&mut self, ui: &mut Ui, rect: egui::Rect, row: &Row, words: &str) {
        let resp = widgets::readable(ui, rect, ("font-title", &row.family), words);
        self.take_focus(&FocusTarget::Named(format!("fonttitle:{}", row.family)), &resp);
    }

    /// The star: Favorite on and off, read as a toggle named for the font.
    fn font_star(&mut self, ui: &mut Ui, rect: egui::Rect, row: &Row, favourite: bool) {
        let t = theme::Tokens::get(ui.ctx());
        let resp = ui.interact(rect, ui.scope_id().with(("star", &row.family)), egui::Sense::click());
        let (fill, border) = if resp.hovered() { (t.hover, t.hover_border) } else { (t.table_action, t.table_action_border) };
        ui.painter().rect(rect, 0.0, fill, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
        let icon = if favourite { "star-filled" } else { "star" };
        if let Some(image) = crate::icons::glyph(icon) {
            egui::Image::new(image).tint(if favourite { t.accent_ink } else { t.muted }).paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)));
        }
        widgets::paint_focus(ui, &resp, &t);
        let name = format!("Favorite {}", row.family);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, favourite, &name));
        ui.ctx().accesskit_node_builder(resp.id, |node| {
            node.set_toggled(if favourite { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
        });
        self.take_focus(&FocusTarget::Named(format!("fontfav:{}", row.family)), &resp);
        if resp.on_hover_text(if favourite { "Remove from Favorites" } else { "Add to Favorites" }).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if favourite {
                self.settings.font_favourites.remove(&row.family);
                self.set_status(format!("{} removed from Favorites.", row.family));
            } else {
                self.settings.font_favourites.insert(row.family.clone());
                self.set_status(format!("{} added to Favorites.", row.family));
            }
            self.save_settings();
        }
    }

    /// Install; a spinner while it works; "Installed" (and Remove, for a font from the store).
    fn font_status(&mut self, ui: &mut Ui, row: &Row, size: egui::Vec2) {
        let t = theme::Tokens::get(ui.ctx());
        let busy = self.fonts.job.as_ref().map(|(f, w, _)| (f == &row.family).then_some(*w)).unwrap_or(None);
        let target = FocusTarget::Named(format!("font:{}", row.family));
        let other_job = self.fonts.job.is_some();
        if let Some(work) = busy {
            // The button stays where it was while it works, so focus stays on it (2.4.3); the
            // status line says when it's done.
            let text = if work == Work::Install { "Installing…" } else { "Removing…" };
            let r = widgets::sized_button(ui, text, &format!("{text} {}", row.family), Kind::Secondary, size);
            ui.ctx().accesskit_node_builder(r.id, |node| node.set_busy());
            self.take_focus(&target, &r);
            let _ = t;
            return;
        }
        if row.in_store {
            let r = ui
                .add_enabled_ui(!other_job, |ui| widgets::labelled_button(ui, "Remove", &format!("Remove {}", row.family), Kind::Secondary, size.x))
                .inner;
            a11y::describe(ui, &r, "Removes the font from the font store and your font folder.");
            let r = r
                .on_hover_text("Removes the font from the font store and your font folder.");
            self.take_focus(&target, &r);
            if r.clicked() {
                self.fonts.start(row, Work::Remove, ui.ctx());
                self.focus = Some(target.clone());
                self.set_status(format!("Removing {}.", row.family));
            }
            return;
        }
        if row.installed || row.source_id.is_empty() {
            let r = ui.label(RichText::new("Installed").small().color(t.muted));
            a11y::reachable(ui, &r, &format!("{} is installed", row.family));
            return;
        }
        let downloads = self.fonts.downloads_allowed();
        let enabled = downloads && !other_job && self.fonts.index.is_some();
        let r = ui.add_enabled_ui(enabled, |ui| widgets::sized_button(ui, "Install", &format!("Install {}", row.family), Kind::Primary, size)).inner;
        if !downloads {
            a11y::describe(ui, &r, "Font downloads are turned off in Settings, Fonts.");
        }
        self.take_focus(&target, &r);
        if r.clicked() {
            self.fonts.start(row, Work::Install, ui.ctx());
            self.focus = Some(target.clone());
            self.set_status(format!("Installing {}.", row.family));
        }
    }

    /// Settings, Fonts: "Allow font downloads" and "Make fonts I install available to all programs".
    /// Settings › Fonts, as ArtCraft Launcher's: one card of switches for the font store every
    /// Craft app shares.
    pub(crate) fn fonts_settings(&mut self, ui: &mut Ui) {
        use crate::settings_parts::{note, rows_card, switch_row};
        let store = self.fonts.store();
        let mut downloads = self.fonts.downloads_allowed();
        let mut previews = store.previews_enabled();
        let all_supported = store.available_to_all_supported();
        let mut only = self.fonts.craft_apps_only();
        let mut changed = None;
        rows_card(ui, |ui| {
            let help = "Fonts download from their sources only when you install one. Every Craft app shares this setting.";
            if switch_row(ui, &mut downloads, "Allow font downloads", help, false).changed() {
                changed = Some(match store.allow_downloads(downloads) {
                    Ok(()) => if downloads { "Font downloads allowed.".to_string() } else { "Font downloads turned off.".to_string() },
                    Err(e) => format!("The choice was not saved: {e}"),
                });
            }
            let help = "Fonts you haven't installed show a preview from the font server.";
            if switch_row(ui, &mut previews, "Show font previews", help, !all_supported).changed() {
                changed = Some(match store.set_previews_enabled(previews) {
                    Ok(()) => if previews { "Font previews on.".to_string() } else { "Font previews off.".to_string() },
                    Err(e) => format!("The choice was not saved: {e}"),
                });
            }
            if all_supported {
                let help = "Off: installing also copies fonts to your own fonts folder, for every program. Fonts already installed keep their own setting.";
                if switch_row(ui, &mut only, "Keep fonts in Craft apps only", help, true).changed() {
                    changed = Some(match store.set_craft_apps_only(only) {
                        Ok(()) => if only { "New fonts are for the Craft apps only.".to_string() } else { "New fonts go to every program.".to_string() },
                        Err(e) => format!("The choice was not saved: {e}"),
                    });
                }
            }
        });
        if !all_supported && let Some(why) = store.available_to_all_unsupported() {
            ui.add_space(6.0);
            note(ui, &why);
        }
        if let Some(text) = changed {
            self.fonts.downloads = None;
            self.fonts.craft_only = None;
            self.set_status(text);
        }
    }

    /// The card beside Settings › Fonts: how many families the shared store holds, its folder,
    /// and a button that opens it.
    pub(crate) fn shared_fonts_card(&mut self, ui: &mut Ui) {
        use crate::settings_parts::{context_card, fact, folder, note};
        let store = self.fonts.store();
        let families = store.store_families();
        let bytes: u64 = families.iter().flat_map(|(_, files)| files.iter()).map(|p| blindcraft_native::system::folder_size(p)).sum();
        let dir = craft_font_store::FontStore::for_user(self.fonts.catalog.env()).map(|s| s.dir().to_path_buf());
        let mut open = false;
        context_card(ui, "Shared fonts", |ui| {
            let count = if families.len() == 1 { "1 family".to_string() } else { format!("{} families", families.len()) };
            fact(ui, "Installed", &format!("{count} · {}", human_size(bytes)));
            ui.separator();
            let Some(dir) = &dir else {
                note(ui, "This computer has no shared font folder.");
                return;
            };
            folder(ui, "Shared folder", &dir.display().to_string());
            ui.add_space(4.0);
            note(ui, "Every Craft app reads its fonts from this folder.");
            ui.add_space(10.0);
            let w = ui.available_width();
            open = widgets::labelled_button(ui, "Open fonts folder", "Open the shared fonts folder", widgets::Kind::Secondary, w).clicked();
        });
        if open && let Some(dir) = dir {
            let _ = std::fs::create_dir_all(&dir);
            self.open_target(&dir.to_string_lossy());
        }
    }
}

/// "sans serif · 4 styles · Variable · Google Fonts · By Erik Kennedy · SIL Open Font License · 1.2 MB"
/// A font's key in the list view: its source and family (a family can come from two sources).
fn list_key(row: &Row) -> String {
    format!("{}/{}", row.source_id, row.family)
}

fn font_details(row: &Row) -> String {
    let mut details = Vec::new();
    if !row.category.is_empty() {
        details.push(row.category.clone());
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
    details.join(" · ")
}

/// A labelled drop-down of `(value, label)` choices with an "any" choice (the empty value).
fn combo(ui: &mut Ui, label: &str, all: &str, value: &mut String, options: impl Iterator<Item = (String, String)>) {
    let t = theme::Tokens::get(ui.ctx());
    let options: Vec<(String, String)> = options.collect();
    let shown = options.iter().find(|(v, _)| v == value).map_or(all.to_string(), |(_, l)| l.clone());
    let heading = ui.label(RichText::new(label).size(11.0).color(t.muted));
    let width = ui.available_width();
    let response = crate::widgets::dropdown(ui, ("font-filter", label), |c| c.selected_text(RichText::new(shown).size(12.0)).width(width).height(260.0), |ui| {
        let r = crate::widgets::option(ui, value, String::new(), all);
        a11y::focus_ring(ui, &r);
        for (v, l) in &options {
            let r = crate::widgets::option(ui, value, v.clone(), l.as_str());
            a11y::focus_ring(ui, &r);
        }
    })
    .labelled_by(heading.id);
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
