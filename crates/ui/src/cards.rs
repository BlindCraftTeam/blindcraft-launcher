//! The Apps page's cards and table, laid out as ArtCraft Launcher's (`views.rs`, `card_parts.rs`,
//! `catalog_layout.rs` and `table.rs` there, MIT OR Apache-2.0, see ATTRIBUTION.md).
//!
//! For a screen reader: every card is a button named "{app} details" that opens the app's details,
//! followed by its "More actions for {app}" button and its main button ("Open ScanCraft"). The
//! table is a table: a header row of column headings (App, Version sort it), then one row per
//! app. Short visible labels ("Open", "Install") start the longer accessible names
//! ("Open ScanCraft", "Install ScanCraft 0.1.0") (2.5.3). Cut-off descriptions are read in full.

use egui::accesskit::Role;
use egui::{Color32, CornerRadius, Rect, RichText, Sense, Stroke, Ui, UiBuilder, vec2};

use blindcraft_core::release::human_size;
use blindcraft_native::github::AppRelease;

use crate::app::{FocusTarget, Job, LauncherApp, Status};
use crate::catalog::Place;
use crate::settings::{Sort, View};
use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind};

/// The table's room between its frame and its first and last column.
const TABLE_SIDE: f32 = 19.0;
/// The table's heading row.
const TABLE_HEADER_H: f32 = 33.0;
/// A table row: one icon and up to two lines of text.
const TABLE_ROW_H: f32 = 54.0;
/// The gap between two rows of cards.
const CARD_ROW_GAP: f32 = 16.0;

/// What an app's main button does.
enum Primary {
    Install,
    /// Install a held version: (version).
    InstallHeld(String),
    /// Update to: (version).
    Update(String),
    Open,
    /// Open the release page (no build the launcher installs here).
    Download,
    /// Nothing to do yet: (words).
    Unavailable(&'static str),
}

impl LauncherApp {
    /// The colour of an app's "Craft" and version: from its icon, readable on the page.
    pub(crate) fn app_ink(&mut self, ctx: &egui::Context, entry: &AppRelease) -> Color32 {
        let t = Tokens::get(ctx);
        if self.custom_icons.contains_key(&entry.app.id) {
            return theme::app_ink(&t, self.picture_colours.get(&format!("custom:{}", entry.app.id)).copied());
        }
        let icon = entry.app.icon_url.clone().and_then(|url| {
            self.ensure_picture(ctx, &url);
            self.picture_colours.get(&url).copied()
        });
        theme::app_ink(&t, icon)
    }

    /// The app's icon in `rect`, rounded like ArtCraft's. Decorative for a screen reader: the name
    /// beside it says what it is.
    pub(crate) fn paint_icon(&mut self, ui: &mut Ui, entry: &AppRelease, rect: Rect) {
        if let Some(texture) = self.custom_icons.get(&entry.app.id) {
            egui::Image::new((texture.id(), rect.size())).corner_radius((rect.width() * 0.21).round() as u8).paint_at(ui, rect);
            return;
        }
        let Some(url) = entry.app.icon_url.clone() else {
            let t = Tokens::get(ui.ctx());
            ui.painter().rect_filled(rect, CornerRadius::same((rect.width() * 0.21) as u8), t.sunken);
            return;
        };
        self.ensure_picture(ui.ctx(), &url);
        if let Some(crate::details::PictureState::Ready(texture)) = self.pictures.get(&url) {
            egui::Image::new((texture.id(), rect.size())).corner_radius((rect.width() * 0.21).round() as u8).paint_at(ui, rect);
        } else {
            let t = Tokens::get(ui.ctx());
            ui.painter().rect_filled(rect, CornerRadius::same((rect.width() * 0.21) as u8), t.sunken);
        }
    }

    fn primary_of(&mut self, ctx: &egui::Context, entry: &AppRelease, status: Status) -> Primary {
        let id = &entry.app.id;
        let installed_version = self.installed.get(id).and_then(|r| r.version.clone());
        let held = self.settings.pinned_versions.get(id).cloned().filter(|tag| {
            let want = blindcraft_core::Version::parse(tag);
            want.is_some() && installed_version.as_deref().and_then(blindcraft_core::Version::parse) != want
        });
        if let Some(tag) = held {
            self.ensure_releases(ctx, id);
            return Primary::InstallHeld(blindcraft_core::Version::parse(&tag).map_or(tag, |v| v.to_string()));
        }
        let latest = entry.release.as_ref().map(|r| r.version_text()).unwrap_or_default();
        match status {
            Status::Available => Primary::Install,
            Status::UpdateAvailable => Primary::Update(latest),
            Status::UpToDate | Status::Installed => Primary::Open,
            Status::NotAvailable => Primary::Download,
            Status::Checking | Status::Offline | Status::ComingSoon => Primary::Unavailable(status.words()),
        }
    }

    /// Carries out an app's main action.
    fn do_primary(&mut self, ctx: &egui::Context, entry: &AppRelease, action: &Primary) {
        let id = entry.app.id.clone();
        match action {
            Primary::Install | Primary::InstallHeld(_) | Primary::Update(_) => self.install(ctx, &id),
            Primary::Open => self.open_app(&id),
            Primary::Download => {
                let url = entry.release.as_ref().map(|r| r.page_url.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| entry.app.releases_url());
                self.open_target(&url);
            }
            Primary::Unavailable(_) => {}
        }
    }

    /// (visible text, accessible name) of the main button.
    fn primary_labels(entry: &AppRelease, action: &Primary) -> (String, String) {
        let name = &entry.app.name;
        let latest = entry.release.as_ref().map(|r| r.version_text()).unwrap_or_default();
        match action {
            Primary::Install => ("Install".into(), format!("Install {name} {latest}").trim_end().to_string()),
            // The name starts with the visible text, so speech control finds it (2.5.3).
            Primary::InstallHeld(v) => (format!("Install {v}"), format!("Install {v}, {name}")),
            Primary::Update(v) => (format!("Update to {v}"), format!("Update to {v}, {name}")),
            Primary::Open => ("Open".into(), format!("Open {name}")),
            Primary::Download => ("Download".into(), format!("Download {name} from its release page")),
            Primary::Unavailable(words) => ((*words).into(), format!("{name}: {words}")),
        }
    }

    /// The list view's main button for an app: (visible text, accessible name, its Alt key), or
    /// None when there's nothing more to do than open it (Open is a button of its own there).
    pub(crate) fn primary_action(&mut self, ctx: &egui::Context, entry: &AppRelease, status: Status) -> Option<(String, String, egui::Key)> {
        let action = self.primary_of(ctx, entry, status);
        let key = match &action {
            Primary::Install | Primary::InstallHeld(_) => egui::Key::I,
            Primary::Update(_) => egui::Key::U,
            Primary::Download => egui::Key::L,
            Primary::Open | Primary::Unavailable(_) => return None,
        };
        let (text, label) = Self::primary_labels(entry, &action);
        Some((text, label, key))
    }

    /// Carries out the list view's main button.
    pub(crate) fn list_primary(&mut self, ctx: &egui::Context, entry: &AppRelease, status: Status) {
        let action = self.primary_of(ctx, entry, status);
        self.do_primary(ctx, entry, &action);
    }

    /// "12 MB" (and what kind of file) for an app not installed yet, when its download is known.
    fn download_size(&self, entry: &AppRelease) -> Option<(String, String)> {
        self.choice(entry).filter(|(a, _)| a.size > 0).map(|(a, info)| (human_size(a.size), format!("{}, {}", info.kind, human_size(a.size))))
    }

    // ---- cards ---------------------------------------------------------------------------

    /// Cards in rows, as many across as fit (at least 362, 410 or 470 wide by size), every card
    /// the same height.
    pub(crate) fn grid(&mut self, ui: &mut Ui, ids: &[String], name: &str) {
        let viewport = ui.ctx().content_rect().width();
        let gap = if viewport < 768.0 { 16.0 } else { 20.0 };
        let (minimum, limit, icon, height) = match self.settings.icon_size() {
            View::Small => (362.0, 7, 52.0, 160.0),
            View::Large => (470.0, 5, if viewport < 460.0 { 64.0 } else { 106.0 }, 196.0),
            View::Medium | View::Table | View::List => (410.0, 6, if viewport < 400.0 { 56.0 } else { 76.0 }, 168.0),
        };
        let icon = if viewport < 360.0 { 52.0 } else { icon };
        let height = height - if theme::Density::get(ui.ctx()).compact { 12.0 } else { 0.0 };
        let width = ui.available_width();
        let cols = (((width + gap) / (minimum + gap)).floor() as usize).clamp(1, limit);
        let card_w = (width - (cols - 1) as f32 * gap) / cols as f32;
        let list_name = format!("{name}, {}", ids.len());
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::List).accessibility_label(list_name), |ui| {
            let mut rows = ids.chunks(cols).peekable();
            while let Some(row) = rows.next() {
                let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                for (column, id) in row.iter().enumerate() {
                    let rect = Rect::from_min_size(area.min + vec2(column as f32 * (card_w + gap), 0.0), vec2(card_w, height));
                    let Some(entry) = self.entry(id).cloned() else { continue };
                    let mut card = ui.new_child(UiBuilder::new().id_salt(("card", id)).max_rect(rect).accessibility_role(Role::ListItem).accessibility_label(entry.app.name.clone()));
                    self.card(&mut card, &entry, rect, icon);
                }
                if rows.peek().is_some() {
                    ui.add_space((CARD_ROW_GAP - ui.spacing().item_spacing.y).max(0.0));
                }
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, entry: &AppRelease, rect: Rect, icon_size: f32) {
        let t = Tokens::get(ui.ctx());
        let ctx = ui.ctx().clone();
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let status = self.status_of(entry);
        let ink = self.app_ink(&ctx, entry);
        let content = rect.shrink2(vec2(20.0, 0.0));
        let icon = Rect::from_min_size(rect.min + vec2(24.0, 24.0), vec2(icon_size, icon_size));
        let info = Rect::from_min_max(icon.right_top() + vec2(16.0, 0.0), rect.right_bottom() - vec2(52.0, 54.0));

        // The whole card opens the app's details.
        let open = ui.interact(rect, ui.scope_id().with("card-open"), Sense::click());
        open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name} details")));
        self.take_focus(&FocusTarget::Details(id.clone()), &open);
        if open.gained_focus() {
            open.scroll_to_me(None);
        }
        let hover = ui.ctx().animate_bool_with_time(ui.scope_id().with("card-hover"), ui.rect_contains_pointer(rect), ui.style().animation_time);
        let edge = if open.has_focus() { Stroke::new(2.0, t.accent_ink) } else { Stroke::new(1.0, t.line.lerp_to_gamma(t.card_hover_border, hover)) };
        ui.painter().rect(rect, CornerRadius::ZERO, t.surface, edge, egui::StrokeKind::Inside);
        if open.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.open_details(&id);
        }

        self.paint_icon(ui, entry, icon);

        // Name, one line of description, then publisher and version on one line.
        let mut identity = ui.new_child(UiBuilder::new().id_salt("identity").max_rect(info).layout(egui::Layout::top_down(egui::Align::Min)));
        identity.spacing_mut().item_spacing.y = 8.0;
        identity.spacing_mut().interact_size.y = 0.0;
        let title = widgets::wordmark(&mut identity, &name, ink, if icon_size > 76.0 { 17.0 } else { 16.0 });
        // The app's name is the card's heading, so heading navigation moves card to card (1.3.1).
        let heading = name.clone();
        identity.ctx().accesskit_node_builder(title.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(2);
            node.clear_value();
            node.set_label(heading);
        });
        blurb(&mut identity, &entry.app.description, t.muted);
        let top = (rect.top() + 80.0).min(rect.bottom() - 74.0).max(identity.min_rect().bottom() + 2.0);
        let meta_rect = Rect::from_min_size(egui::pos2(info.left(), top), vec2(content.right() - info.left(), 18.0));
        let mut meta = ui.new_child(UiBuilder::new().id_salt("meta").max_rect(meta_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        meta.spacing_mut().interact_size.y = 0.0;
        meta.add(egui::Label::new(byline(&entry.app.publisher, &t)).selectable(false).truncate());
        let installed = self.installed.get(&id).and_then(|r| r.version.clone());
        let latest = entry.release.as_ref().map(|r| r.version_text());
        let note = match (&status, &installed, &latest) {
            (Status::UpdateAvailable, Some(i), Some(l)) => Some(("Current Version · ", format!("{i} → {l}"))),
            (_, Some(i), _) => Some(("Current Version · ", i.clone())),
            (_, None, Some(l)) if !self.installed.contains_key(&id) => Some(("Available Version · ", l.clone())),
            _ => None,
        };
        if let Some((prefix, version)) = note {
            meta.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(two_tone(&format!("{prefix}{version}"), prefix.len()..prefix.len() + version.len(), ink, t.muted));
            });
        }
        // The publisher and version line is its own Tab stop (1.3.1, 2.1.1).
        let meta_words = format!("By {}. {}", entry.app.publisher, self.version_words(entry, status));
        widgets::readable(&meta, meta.min_rect(), "meta", &meta_words);

        let busy = self.jobs.contains_key(&id);

        // The action row along the bottom.
        let action_h = theme::control_h(ui) + 2.0;
        let footer = Rect::from_min_size(content.left_bottom() + vec2(0.0, -16.0 - action_h), vec2(content.width(), action_h));
        let mut actions = ui.new_child(UiBuilder::new().id_salt("actions").max_rect(footer).layout(egui::Layout::left_to_right(egui::Align::Center)));
        actions.spacing_mut().item_spacing.x = 8.0;
        actions.spacing_mut().interact_size.y = action_h;
        if busy {
            self.transfer_controls(&mut actions, entry, footer.width());
            return;
        }
        if let Some((text, is_error)) = self.notes.get(&id).cloned().filter(|(_, e)| *e) {
            let _ = is_error;
            let w = (footer.width() * 0.5).floor();
            actions.allocate_ui_with_layout(vec2(w, action_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(w);
                // "Problem:" is shown too, so it isn't told by colour alone (1.4.1).
                let r = ui.add(egui::Label::new(RichText::new(format!("Problem: {text}")).size(12.0).color(t.bad)).truncate());
                crate::a11y::reachable(ui, &r, &format!("Problem: {text}"));
            });
        } else if !status.is_installed()
            && let Some((size, tip)) = self.download_size(entry)
        {
            if let Some(image) = crate::icons::glyph("download") {
                actions.add(egui::Image::new(image).fit_to_exact_size(vec2(12.0, 12.0)).tint(t.muted));
            }
            let r = actions.add(egui::Label::new(RichText::new(size).size(12.0).color(t.muted)).selectable(false));
            // What the hover text says ("AppImage, 12 MB") is what Tab reads.
            crate::a11y::reachable(&actions, &r, &format!("Download size: {tip}"));
            r.on_hover_text(tip);
        }
        let action = self.primary_of(&ctx, entry, status);
        let width = actions.available_width();
        self.primary_button(&mut actions, entry, &action, width, Kind::Secondary);
        // "…" at the top right, made last: Tab and the screen reader meet the card's details
        // button, its main button, then "…" (2.4.3).
        let menu_size = 32.0;
        let slot = Rect::from_min_size(content.right_top() + vec2(-menu_size, 11.0), egui::Vec2::splat(menu_size));
        let mut menu = ui.new_child(UiBuilder::new().id_salt("menu").max_rect(slot).layout(egui::Layout::left_to_right(egui::Align::Center)));
        self.more_menu(&mut menu, entry, Place::Card, menu_size);
    }

    /// The details panel's main button, `width` wide.
    pub(crate) fn details_primary(&mut self, ui: &mut Ui, entry: &AppRelease, width: f32) {
        let ctx = ui.ctx().clone();
        let status = self.status_of(entry);
        let action = self.primary_of(&ctx, entry, status);
        self.primary_button(ui, entry, &action, width, Kind::Primary);
    }

    /// The main button, `width` wide; beside a waiting update an Open button shares the room.
    fn primary_button(&mut self, ui: &mut Ui, entry: &AppRelease, action: &Primary, width: f32, kind: Kind) {
        let ctx = ui.ctx().clone();
        let h = ui.spacing().interact_size.y.max(theme::table_control_h(ui));
        let (text, label) = Self::primary_labels(entry, action);
        let focus = FocusTarget::Primary(entry.app.id.clone());
        if let Primary::Unavailable(_) = action {
            ui.add_enabled_ui(false, |ui| widgets::sized_button(ui, &text, &label, kind, vec2(width, h)));
            return;
        }
        if let Primary::Update(_) = action {
            let gap = ui.spacing().item_spacing.x;
            let half = ((width - gap) / 2.0).floor();
            let r = widgets::sized_button(ui, &text, &label, Kind::TableUpdate, vec2(half, h));
            self.take_focus(&focus, &r);
            if r.clicked() {
                self.do_primary(&ctx, entry, action);
            }
            let open = format!("Open {}", entry.app.name);
            let r = widgets::sized_button(ui, "Open", &open, kind, vec2(width - half - gap, h));
            crate::a11y::describe(ui, &r, "Opens the version installed now");
            if r.on_hover_text("Opens the version installed now").clicked() {
                self.open_app(&entry.app.id);
            }
            return;
        }
        let kind = if matches!(action, Primary::InstallHeld(_)) { Kind::TableUpdate } else { kind };
        let r = widgets::sized_button(ui, &text, &label, kind, vec2(width, h));
        self.take_focus(&focus, &r);
        if r.clicked() {
            self.do_primary(&ctx, entry, action);
        }
    }

    /// While an app downloads, waits, installs or is paused: its progress and the squares that
    /// pause, resume or stop it.
    pub(crate) fn transfer_controls(&mut self, ui: &mut Ui, entry: &AppRelease, width: f32) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let size = theme::table_control_h(ui);
        let (fraction, caption, buttons): (Option<f32>, String, Vec<(widgets::Glyph, String)>) = match self.jobs.get(&id) {
            Some(Job::Queued) => (None, "Waiting for another download…".into(), vec![(widgets::Glyph::Close, format!("Remove {name} from the queue"))]),
            Some(Job::Downloading { done, total, .. }) => {
                let (done, total) = (*done, *total);
                let caption = if total > 0 {
                    format!("Downloading {} of {}", human_size(done), human_size(total))
                } else {
                    "Downloading…".into()
                };
                (
                    (total > 0).then(|| done as f32 / total as f32),
                    caption,
                    vec![(widgets::Glyph::Pause, format!("Pause download of {name}")), (widgets::Glyph::Close, format!("Cancel download of {name}"))],
                )
            }
            Some(Job::Paused { done, total, .. }) => {
                let (done, total) = (*done, *total);
                (
                    (total > 0).then(|| done as f32 / total as f32),
                    format!("Paused at {} of {}", human_size(done), human_size(total)),
                    vec![(widgets::Glyph::Play, format!("Resume download of {name}")), (widgets::Glyph::Close, format!("Discard download of {name}"))],
                )
            }
            Some(Job::Installing { .. }) => (None, "Installing…".into(), Vec::new()),
            Some(Job::Removing) => (None, "Removing…".into(), Vec::new()),
            None => return,
        };
        let buttons_w = buttons.len() as f32 * (size + 8.0);
        widgets::progress(ui, fraction, &caption, (width - buttons_w).max(60.0));
        for (glyph, label) in buttons {
            let r = widgets::square(ui, widgets::Mark::Drawn(glyph), widgets::Tone::Raised, false, size);
            let r = widgets::name_button(ui, r, &label);
            if glyph != widgets::Glyph::Pause {
                self.take_focus(&FocusTarget::Cancel(id.clone()), &r);
            }
            if r.clicked() {
                let ctx = ui.ctx().clone();
                match (glyph, self.jobs.get(&id)) {
                    (widgets::Glyph::Pause, _) => self.pause(&id),
                    (widgets::Glyph::Play, _) => self.resume(&ctx, &id),
                    (widgets::Glyph::Close, Some(Job::Paused { .. })) => self.discard(&id),
                    (widgets::Glyph::Close, _) => self.cancel(&id),
                    _ => {}
                }
            }
        }
    }

    // ---- table ---------------------------------------------------------------------------

    /// One table in a hairline frame: a heading row (App and Version sort it), then a row per app
    /// with its icon, two-colour name, description, publisher, version and actions. Narrow
    /// windows drop Description, then Publisher.
    pub(crate) fn table(&mut self, ui: &mut Ui, ids: &[String], name: &str) {
        let t = Tokens::get(ui.ctx());
        let ctx = ui.ctx().clone();
        let avail = ui.available_width() - 2.0 * TABLE_SIDE;
        let row_h = theme::row_h(ui, TABLE_ROW_H);
        let ctl_h = theme::table_control_h(ui);
        let open_w = widgets::button_width(ui, "Install", 76.0).max(widgets::button_width(ui, "Open", 76.0));
        let update_w = widgets::button_width(ui, "Update", 132.0);
        let controls_w = (update_w + open_w + 24.0 + 2.0 * ctl_h + 8.0).ceil();
        let show_description = avail >= 920.0;
        let show_publisher = avail >= 740.0;
        let app_w = (avail * (256.0 / 1320.0)).max(180.0).round();
        let publisher_w = if show_publisher { (avail * (252.0 / 1320.0)).max(140.0).round() } else { 0.0 };
        let version_w = (avail * (174.0 / 1320.0)).max(118.0).round();
        let description_w = if show_description { (avail - app_w - publisher_w - version_w - controls_w).max(100.0) } else { 0.0 };
        let app_w = if show_description { app_w } else { (avail - publisher_w - version_w - controls_w).max(app_w) };
        let mut columns: Vec<(&str, f32)> = vec![("App", app_w)];
        if show_description {
            columns.push(("Description", description_w));
        }
        if show_publisher {
            columns.push(("Publisher", publisher_w));
        }
        columns.push(("Version", version_w));
        columns.push(("Actions", controls_w));
        let total_w: f32 = columns.iter().map(|(_, w)| w).sum::<f32>() + 2.0 * TABLE_SIDE;
        let table_name = format!("{name}, {} rows", ids.len());
        // Wider than the room (large text, a narrow window): it scrolls sideways (1.4.4).
        let outer = ui.available_width();
        widgets::wide(ui, &format!("table-scroll-{name}"), total_w + 2.0, |ui| egui::Frame::new().fill(t.surface).stroke(Stroke::new(1.0, t.table_outline)).show(ui, |ui| {
            ui.set_width(total_w.max(outer - 2.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let table = ui.scope_builder(UiBuilder::new().accessibility_role(Role::Table).accessibility_label(table_name), |ui| {
                // The heading row: row 0, a column header per column with its index and, on the
                // sorted column, the sort direction (1.3.1, 4.1.2).
                let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), TABLE_HEADER_H), Sense::hover());
                ui.painter().rect_filled(head, 0.0, t.table_header);
                ui.painter().rect_filled(head.with_min_y(head.bottom() - 1.0), 0.0, t.table_outline);
                let mut head_ui = ui.new_child(UiBuilder::new().max_rect(head).layout(egui::Layout::left_to_right(egui::Align::Center)).accessibility_role(Role::Row));
                let head_id = head_ui.unique_id();
                ui.ctx().accesskit_node_builder(head_id, |node| node.set_row_index(0));
                head_ui.spacing_mut().item_spacing.x = 0.0;
                head_ui.add_space(TABLE_SIDE);
                for (column, (label, w)) in columns.iter().enumerate() {
                    head_ui.allocate_ui_with_layout(vec2(*w, TABLE_HEADER_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(*w);
                        let header = ui.scope_builder(UiBuilder::new().accessibility_role(Role::ColumnHeader).accessibility_label(*label), |ui| match *label {
                            "App" => self.sort_heading(ui, "App", Sort::NameAsc, Sort::NameDesc, *w - 12.0),
                            "Version" => self.sort_heading(ui, "Version", Sort::RecentlyUpdated, Sort::RecentlyUpdated, *w - 12.0),
                            "Actions" => {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| widgets::hud(ui, label, t.muted));
                            }
                            _ => {
                                widgets::hud(ui, label, t.muted);
                            }
                        });
                        let sort = match (*label, self.settings.sort) {
                            ("App", Sort::NameAsc) => Some(egui::accesskit::SortDirection::Ascending),
                            ("App", Sort::NameDesc) => Some(egui::accesskit::SortDirection::Descending),
                            ("Version", Sort::RecentlyUpdated) => Some(egui::accesskit::SortDirection::Descending),
                            _ => None,
                        };
                        ui.ctx().accesskit_node_builder(header.response.id, |node| {
                            node.set_row_index(0);
                            node.set_column_index(column);
                            if let Some(sort) = sort {
                                node.set_sort_direction(sort);
                            }
                        });
                    });
                }
                // The rows.
                for (index, id) in ids.iter().enumerate() {
                    let Some(entry) = self.entry(id).cloned() else { continue };
                    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                    if ui.rect_contains_pointer(row) {
                        ui.painter().rect_filled(row, 0.0, t.table_row_hover);
                    }
                    if index + 1 < ids.len() {
                        ui.painter().rect_filled(row.with_min_y(row.bottom() - 1.0), 0.0, t.table_divider);
                    }
                    let mut row_ui = ui.new_child(
                        UiBuilder::new()
                            .id_salt(("row", id))
                            .max_rect(row)
                            .layout(egui::Layout::left_to_right(egui::Align::Center))
                            .accessibility_role(Role::Row)
                            .accessibility_label(entry.app.name.clone()),
                    );
                    let row_node = row_ui.unique_id();
                    ui.ctx().accesskit_node_builder(row_node, |node| node.set_row_index(index + 1));
                    row_ui.spacing_mut().item_spacing.x = 0.0;
                    row_ui.add_space(TABLE_SIDE);
                    self.table_row(&mut row_ui, &entry, &columns, row_h, &ctx, index + 1);
                }
            });
            // The size of the table, for a screen reader's table commands (1.3.1).
            let (rows, cols) = (ids.len() + 1, columns.len());
            ui.ctx().accesskit_node_builder(table.response.id, |node| {
                node.set_row_count(rows);
                node.set_column_count(cols);
            });
        }));
    }

    fn sort_heading(&mut self, ui: &mut Ui, label: &str, first: Sort, second: Sort, width: f32) {
        let t = Tokens::get(ui.ctx());
        let active = self.settings.sort == first || self.settings.sort == second;
        let descending = match self.settings.sort {
            s if s == second && first != second => Some(true),
            s if s == first && first == second => Some(true),
            s if s == first => Some(false),
            _ => None,
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width.max(40.0), TABLE_HEADER_H), Sense::click());
        let color = if active || response.hovered() { t.accent_ink } else { t.muted };
        let galley = widgets::hud_galley(ui, label, color);
        let gw = galley.size().x;
        ui.painter().galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, color);
        if let Some(down) = descending.filter(|_| active) {
            let center = egui::pos2((rect.left() + gw + 10.0).min(rect.right() - 7.0), rect.center().y);
            let y = if down { 2.0 } else { -2.0 };
            ui.painter().add(egui::Shape::line(vec![center + vec2(-3.0, -y), center + vec2(0.0, y), center + vec2(3.0, -y)], Stroke::new(1.5, color)));
        }
        widgets::paint_focus(ui, &response, &t);
        // The sort direction is on the column header (set by the table); the button says what it does.
        let name = if first == second { format!("{label}, sort by newest release") } else { format!("{label}, sort") };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name.as_str()).clicked() {
            self.settings.sort = if self.settings.sort == first && first != second { second } else { first };
            self.save_settings();
            self.set_status(format!("Sorted by {}.", self.settings.sort.label().to_lowercase()));
        }
    }

    fn table_row(&mut self, ui: &mut Ui, entry: &AppRelease, columns: &[(&str, f32)], row_h: f32, ctx: &egui::Context, row_index: usize) {
        let t = Tokens::get(ctx);
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let status = self.status_of(entry);
        let ink = self.app_ink(ctx, entry);
        for (column_index, (column, w)) in columns.iter().enumerate() {
            // Every cell carries its row and column, so a screen reader can say where it is and
            // read its column header (1.3.1).
            // What the cell shows, as its name: a screen reader moving through the table speaks it.
            let words = match *column {
                "App" => name.clone(),
                "Description" => entry.app.description.clone(),
                "Publisher" => format!("by {}", entry.app.publisher),
                "Version" => self.version_words(entry, status),
                _ => String::new(),
            };
            let cell = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| {
                ui.allocate_ui_with_layout(vec2(*w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(*w);
                    ui.set_max_width(*w);
                    // 16 px clear before the next column, so cut-off text never runs into it.
                    let inner = ui.max_rect().with_max_x(ui.max_rect().right() - 16.0);
                    let cell = ui.scope_builder(
                        UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)).accessibility_role(Role::Cell),
                        |ui| f(ui),
                    );
                    let words = words.clone();
                    ui.ctx().accesskit_node_builder(cell.response.id, |node| {
                        node.set_row_index(row_index);
                        node.set_column_index(column_index);
                        if !words.is_empty() {
                            node.set_label(words);
                        }
                    });
                });
            };
            match *column {
                "App" => cell(ui, &mut |ui| {
                    // The name opens the details: the cell is the button.
                    let rect = ui.max_rect();
                    let open = ui.interact(rect, ui.scope_id().with(("row-open", &id)), Sense::click());
                    open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name} details")));
                    self.take_focus(&FocusTarget::Details(id.clone()), &open);
                    if open.gained_focus() {
                        open.scroll_to_me(None);
                    }
                    if open.has_focus() {
                        ui.painter().rect_stroke(rect.shrink(1.0), CornerRadius::ZERO, Stroke::new(2.0, t.accent_ink), egui::StrokeKind::Inside);
                    }
                    if open.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.open_details(&id);
                    }
                    let (icon, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    self.paint_icon(ui, entry, icon);
                    ui.add_space(12.0);
                    let label = ui.add(egui::Label::new(widgets::wordmark_text(ui, &name, ink, 15.0)).selectable(false).truncate());
                    // The button covering the cell already says the name: once is enough.
                    ui.ctx().accesskit_node_builder(label.id, |node| node.set_hidden());
                    // In a narrow window the Description and Publisher columns aren't shown; their
                    // text is still a Tab stop, after the name (1.3.1, 1.4.10).
                    let has = |name: &str| columns.iter().any(|(c, _)| *c == name);
                    let mut hidden = Vec::new();
                    if !has("Description") && !entry.app.description.trim().is_empty() {
                        hidden.push(entry.app.description.trim().to_string());
                    }
                    if !has("Publisher") && !entry.app.publisher.trim().is_empty() {
                        hidden.push(format!("By {}", entry.app.publisher.trim()));
                    }
                    if !hidden.is_empty() {
                        widgets::readable(ui, rect, "about", &hidden.join(". "));
                    }
                }),
                // Each cell is named by its text and is a Tab stop read the same, the whole text even
                // when it is cut short on screen (1.3.1, 2.1.1).
                "Description" => cell(ui, &mut |ui| {
                    widgets::readable(ui, ui.max_rect(), *column, &words);
                    let r = ui.add(egui::Label::new(RichText::new(&entry.app.description).color(t.muted)).truncate().selectable(false));
                    crate::a11y::said_already(ui, &r);
                }),
                "Publisher" => cell(ui, &mut |ui| {
                    widgets::readable(ui, ui.max_rect(), *column, &words);
                    let r = ui.add(egui::Label::new(format!("by {}", entry.app.publisher)).truncate().selectable(false));
                    crate::a11y::said_already(ui, &r);
                }),
                "Version" => cell(ui, &mut |ui| {
                    widgets::readable(ui, ui.max_rect(), *column, &words);
                    let inner = ui.scope_builder(UiBuilder::new().accessibility_role(Role::GenericContainer), |ui| self.version_cell(ui, entry, status, ink, &t));
                    crate::a11y::said_already(ui, &inner.response);
                }),
                _ => cell(ui, &mut |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.spacing_mut().interact_size.y = theme::table_control_h(ui);
                    if self.jobs.contains_key(&id) {
                        let width = ui.available_width();
                        self.transfer_controls(ui, entry, width);
                        return;
                    }
                    // The main button, Open, Pin, then "…", against the right edge and made in the
                    // order they are seen, so Tab and the screen reader meet them that way (2.4.3).
                    widgets::right_aligned(ui, &format!("row-actions-{id}"), |ui| {
                        let size = theme::table_control_h(ui);
                        let action = self.primary_of(ctx, entry, status);
                        let (text, label) = Self::primary_labels(entry, &action);
                        let open_w = widgets::button_width(ui, "Install", 76.0).max(widgets::button_width(ui, "Open", 76.0));
                        let focus = FocusTarget::Primary(id.clone());
                        match &action {
                            Primary::Update(_) => {
                                let r = widgets::sized_button(ui, "Update", &label, Kind::TableUpdate, vec2(widgets::button_width(ui, "Update", 132.0), size))
                                    .on_hover_text(&label);
                                self.take_focus(&focus, &r);
                                if r.clicked() {
                                    self.do_primary(ctx, entry, &action);
                                }
                                let open = format!("Open {name}");
                                if widgets::sized_button(ui, "Open", &open, Kind::TableAction, vec2(open_w, size)).clicked() {
                                    self.open_app(&id);
                                }
                            }
                            Primary::Unavailable(_) => {
                                ui.add_enabled_ui(false, |ui| widgets::sized_button(ui, &text, &label, Kind::TableAction, vec2(open_w, size)));
                            }
                            _ => {
                                let kind = if matches!(action, Primary::InstallHeld(_)) { Kind::TableUpdate } else { Kind::TableAction };
                                let r = widgets::sized_button(ui, &text, &label, kind, vec2(open_w, size));
                                self.take_focus(&focus, &r);
                                if r.clicked() {
                                    self.do_primary(ctx, entry, &action);
                                }
                            }
                        }
                        if !self.settings.hidden.contains(&id) {
                            let pinned = self.settings.is_pinned(&id);
                            let label = if pinned { format!("Unpin {name}") } else { format!("Pin {name} to top") };
                            let r = widgets::pin_button(ui, pinned, &label, size);
                            // Pinning moves the row, so focus follows the button by name.
                            self.take_focus(&FocusTarget::Named(format!("pin:{id}")), &r);
                            if r.clicked() {
                                self.toggle_pin(&id);
                                self.focus = Some(FocusTarget::Named(format!("pin:{id}")));
                            }
                        }
                        self.more_menu(ui, entry, Place::Row, size);
                    });
                }),
            }
        }
    }

    /// The version column in words, for the cell's name.
    fn version_words(&self, entry: &AppRelease, status: Status) -> String {
        let id = &entry.app.id;
        if let Some((text, true)) = self.notes.get(id) {
            return format!("Problem: {text}");
        }
        let installed = self.installed.get(id).and_then(|r| r.version.clone());
        let latest = entry.release.as_ref().map(|r| r.version_text());
        match (status, installed, latest) {
            (Status::UpdateAvailable, Some(i), Some(l)) => format!("{i}, update to {l} available"),
            (_, Some(i), _) => i,
            (_, None, _) if self.installed.contains_key(id) => "Installed".into(),
            (Status::Available, None, _) if self.download_size(entry).is_some() => self.download_size(entry).map(|(_, tip)| tip).unwrap_or_default(),
            (_, None, Some(l)) => l,
            (s, None, None) => s.words().to_string(),
        }
    }

    /// The version column: what is installed, in the app's colour, with an arrow to the new one
    /// when an update waits; the download size for an app not installed; a problem, in red.
    fn version_cell(&mut self, ui: &mut Ui, entry: &AppRelease, status: Status, ink: Color32, t: &Tokens) {
        let id = &entry.app.id;
        if let Some((text, true)) = self.notes.get(id).cloned() {
            let r = ui.add(egui::Label::new(RichText::new(&text).size(12.0).color(t.bad)).truncate());
            crate::a11y::name(ui, &r, &format!("Problem: {text}"));
            return;
        }
        let installed = self.installed.get(id).and_then(|r| r.version.clone());
        let latest = entry.release.as_ref().map(|r| r.version_text());
        let mut job = egui::text::LayoutJob::default();
        let format = |c| egui::TextFormat::simple(egui::FontId::proportional(theme::BODY_SIZE), c);
        match (status, installed, latest) {
            (Status::UpdateAvailable, Some(i), Some(l)) => {
                job.append(&i, 0.0, format(ink));
                job.append(&format!(" → {l}"), 0.0, format(t.muted));
                // The arrow means "an update waits": said in words too (1.3.1).
                let r = ui.add(egui::Label::new(job).truncate());
                crate::a11y::name(ui, &r, &format!("{i}, update to {l} available"));
                return;
            }
            (_, Some(i), _) => job.append(&i, 0.0, format(ink)),
            (_, None, _) if self.installed.contains_key(id) => job.append("Installed", 0.0, format(ink)),
            (Status::Available, None, _) => {
                if let Some((size, tip)) = self.download_size(entry) {
                    let r = ui.add(egui::Label::new(RichText::new(size).size(12.0).color(t.muted)));
                    crate::a11y::name(ui, &r, &tip);
                    r.on_hover_text(tip);
                    return;
                }
            }
            (_, None, Some(l)) => job.append(&l, 0.0, format(t.faint)),
            (s, None, None) => job.append(s.words(), 0.0, format(t.faint)),
        }
        ui.add(egui::Label::new(job).truncate());
    }
}

/// "By **Publisher**", the name in the stronger weight; read as one label.
fn byline(publisher: &str, t: &Tokens) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append("By ", 0.0, egui::TextFormat::simple(egui::FontId::proportional(12.0), t.muted));
    job.append(publisher, 0.0, egui::TextFormat::simple(egui::FontId::new(12.0, theme::semibold()), t.ink));
    job
}

/// `text` in the card's small muted type, with the byte range `highlight` in `ink`.
fn two_tone(text: &str, highlight: std::ops::Range<usize>, ink: Color32, muted: Color32) -> egui::text::LayoutJob {
    let format = |color| egui::TextFormat::simple(egui::FontId::proportional(12.0), color);
    let mut job = egui::text::LayoutJob::default();
    match (text.get(..highlight.start), text.get(highlight.clone()), text.get(highlight.end..)) {
        (Some(before), Some(marked), Some(after)) => {
            job.append(before, 0.0, format(muted));
            job.append(marked, 0.0, format(ink));
            job.append(after, 0.0, format(muted));
        }
        _ => job.append(text, 0.0, format(muted)),
    }
    job
}

/// One line of description, ending in "…" when cut; the screen reader reads all of it.
fn blurb(ui: &mut Ui, text: &str, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), egui::FontId::proportional(13.0), color, ui.available_width());
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    let r = ui.add(egui::Label::new(job).selectable(false));
    // A Tab stop read as the whole description, even when cut to one line on screen.
    crate::a11y::reachable(ui, &r, text);
}
