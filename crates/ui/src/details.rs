//! An app's details, in a panel over the Apps page as ArtCraft Launcher's (`details.rs`,
//! `details_hero.rs` and `details_manage.rs` there, MIT OR Apache-2.0, see ATTRIBUTION.md): the
//! app's icon, name, headline and version with its main button; previous, next and close; four
//! tabs — Overview (its README and latest release), Gallery (the README's pictures, each with its
//! description), Release notes and Manage — and its links along the bottom.
//!
//! For a screen reader the panel is a dialog named "App details: {app}". Focus moves to its Close
//! button when it opens, stays in it (the page behind takes no focus), and goes back to the app's
//! card when it closes; Esc closes it (2.4.3, 2.1.2).

use egui::accesskit::Role;
use egui::{CornerRadius, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use blindcraft_core::platform;
use blindcraft_core::release::human_size;
use blindcraft_native::github::AppRelease;

use crate::app::{date_text, Dialog, FocusTarget, LauncherApp, Screen};
use crate::catalog::Place;
use crate::markdown;
use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind};

/// The panel's inner padding.
const PAD: f32 = theme::PAD;
/// The app icon's side in the header.
const ICON: f32 = 76.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Gallery,
    Notes,
    Manage,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Gallery => "Gallery",
            Self::Notes => "Release notes",
            Self::Manage => "Manage",
        }
    }
}

/// A README, once fetched.
#[derive(Clone, Debug)]
pub(crate) enum Readme {
    Loading,
    Loaded { blocks: Vec<markdown::Block>, pictures: Vec<markdown::Picture> },
    Failed(String),
}

/// A gallery picture, once fetched and decoded.
pub(crate) enum PictureState {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

impl LauncherApp {
    /// The details panel for `id`, over `area` (the page under the header).
    pub(crate) fn details_page(&mut self, ui: &mut Ui, area: Rect, id: &str, tab: Tab) {
        let Some(entry) = self.entry(id).cloned() else {
            self.screen = Screen::Catalog;
            return;
        };
        let ctx = ui.ctx().clone();
        self.ensure_readme(&ctx, &entry);
        let t = Tokens::get(&ctx);
        if self.dialog.is_none() && !egui::Popup::is_any_open(&ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_details(id);
            return;
        }
        // The page behind, dimmed; a click on it closes the panel.
        let mut close = false;
        egui::Area::new(egui::Id::unique("details-scrim")).order(egui::Order::Middle).fixed_pos(area.min).constrain(false).show(&ctx, |ui| {
            // Clickable, but not a Tab stop: an invisible control nobody can see focus on (2.4.7).
            let (rect, resp) = ui.allocate_exact_size(area.size(), Sense::CLICK);
            ui.painter().rect_filled(rect, CornerRadius::ZERO, theme::scrim(&t));
            ui.ctx().accesskit_node_builder(resp.id, |node| node.set_hidden());
            close = resp.clicked();
        });
        if close {
            self.close_details(id);
            return;
        }
        let width = (area.width() - 32.0).clamp(320.0, 1120.0).min(area.width());
        let height = (area.height() - 16.0).clamp(1.0, 800.0);
        let panel = Rect::from_center_size(area.center(), vec2(width, height));
        let wide = width >= theme::PAGE_COLUMNS_FROM;
        let order = self.visible_ids();
        let here = order.iter().position(|i| i == id);
        let previous = here.and_then(|i| i.checked_sub(1)).and_then(|i| order.get(i)).cloned();
        let next = here.and_then(|i| order.get(i + 1)).cloned();
        egui::Area::new(egui::Id::unique("details-panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.min)
            .constrain(false)
            .show(&ctx, |ui| {
                ui.set_min_size(panel.size());
                ui.set_max_size(panel.size());
                crate::a11y::region(ui, Role::Dialog, &format!("App details: {}", entry.app.name));
                // Modal: the screen reader keeps to the panel (4.1.2).
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| node.set_modal());
                let painter = ui.painter();
                painter.add(theme::shadow(&t).as_shape(panel, CornerRadius::ZERO));
                painter.rect_filled(panel, CornerRadius::ZERO, t.surface);
                painter.rect_stroke(panel, CornerRadius::ZERO, Stroke::new(1.0, t.line_strong), egui::StrokeKind::Inside);
                let interior = panel.shrink(1.0);
                ui.scope_builder(UiBuilder::new().max_rect(interior), |ui| {
                    ui.set_clip_rect(interior);
                    // The links' row grows to two lines or more when they don't fit on one (1.4.4).
                    let footer_id = egui::Id::unique("details-footer-height");
                    let footer_h = ui.ctx().data(|d| d.get_temp::<f32>(footer_id)).unwrap_or(64.0).max(64.0);
                    let body_h = (interior.height() - footer_h).max(1.0);
                    // One scroll area for every tab: changing tabs keeps the tabs (and the focused
                    // one) where they are, so focus isn't lost (2.4.3). A keyboard user can scroll
                    // it from its Tab stop after the contents (2.1.1).
                    let area = egui::ScrollArea::vertical().id_salt(("details-scroll", id.to_string())).max_height(body_h).auto_shrink([false, false]);
                    widgets::keyboard_scroll(ui, area, &format!("{} details", entry.app.name), |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 8.0;
                            self.details_hero(ui, &entry, (previous.as_deref(), next.as_deref()), wide, &t);
                            egui::Frame::new().inner_margin(egui::Margin { top: 14, ..egui::Margin::same(PAD as i8) }).show(ui, |ui| {
                                self.details_tabs(ui, &entry, tab);
                                ui.add_space(16.0);
                                ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabPanel).accessibility_label(tab.label()), |ui| match tab {
                                    Tab::Overview => self.overview(ui, &entry, wide, &t),
                                    Tab::Gallery => self.gallery(ui, &entry),
                                    Tab::Notes => self.release_notes(ui, &entry, &t),
                                    Tab::Manage => self.manage(ui, &entry, &t),
                                });
                            });
                        });
                    // The links, under a hairline along the bottom.
                    let top = interior.bottom() - footer_h;
                    ui.painter().hline(interior.x_range(), top + 0.5, t.hairline());
                    let bar = Rect::from_min_max(pos2(interior.left() + PAD, top + 14.0), pos2(interior.right() - PAD, interior.bottom()));
                    let mut links = ui.new_child(UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true)));
                    links.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    let issues = format!("{}/issues", entry.app.repo_url());
                    for (text, label, url) in [
                        ("GitHub ↗", format!("{} on GitHub", entry.app.name), entry.app.repo_url()),
                        ("Releases ↗", format!("All releases of {}", entry.app.name), entry.app.releases_url()),
                        ("Report a problem ↗", format!("Report a problem with {}", entry.app.name), issues),
                    ] {
                        let r = widgets::labelled_button(&mut links, text, &label, Kind::Secondary, 0.0).on_hover_text(url.as_str());
                        links.ctx().accesskit_node_builder(r.id, |node| node.set_role(Role::Link));
                        if r.clicked() {
                            self.open_target(&url);
                        }
                    }
                    let needed = links.min_rect().height() + 28.0;
                    if (needed.max(64.0) - footer_h).abs() > 0.5 {
                        links.ctx().data_mut(|d| d.insert_temp(footer_id, needed));
                        links.ctx().request_repaint();
                    }
                });
            });
    }

    /// Closes the panel; focus goes back to the app's card or row.
    fn close_details(&mut self, id: &str) {
        self.screen = Screen::Catalog;
        self.focus = Some(FocusTarget::Details(id.to_string()));
        self.set_status("Apps.");
    }

    /// The panel's top: "App details", previous / next / close; the icon, name, headline and version;
    /// the main button with Pin and "…" (beside the name when wide, under it when narrow).
    fn details_hero(&mut self, ui: &mut Ui, entry: &AppRelease, around: (Option<&str>, Option<&str>), wide: bool, t: &Tokens) {
        let id = entry.app.id.clone();
        let ctx = ui.ctx().clone();
        let ink = self.app_ink(&ctx, entry);
        let hero = egui::Frame::new().fill(t.surface).inner_margin(egui::Margin::same(PAD as i8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::hud(ui, "App details", t.faint);
                // Previous app, next app, then Close: in the order they are seen (2.4.3). Focus
                // still starts on Close when the panel opens ("details-top").
                widgets::right_aligned(ui, "details-top-buttons", |ui| {
                    if let (Some(previous), _) = around {
                        let name = self.app_name(previous);
                        if step_button(ui, true, &format!("Previous app: {name}"), t) {
                            self.open_details(previous);
                        }
                    }
                    if let (_, Some(next)) = around {
                        let name = self.app_name(next);
                        if step_button(ui, false, &format!("Next app: {name}"), t) {
                            self.open_details(next);
                        }
                    }
                    let size = theme::control_h(ui);
                    let r = widgets::square(ui, widgets::Mark::Drawn(widgets::Glyph::Close), widgets::Tone::Raised, false, size);
                    let r = widgets::name_button(ui, r, "Close (Esc)");
                    self.take_focus(&FocusTarget::Named("details-top".into()), &r);
                    if r.clicked() {
                        self.close_details(&id);
                    }
                });
            });
            let hero_w = ui.available_width();
            let action_w = 300.0;
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
                self.paint_icon(ui, entry, icon);
                ui.add_space(8.0);
                let text_w = if wide { (hero_w - ICON - 16.0 - action_w - 24.0).max(200.0) } else { (hero_w - ICON - 16.0).max(40.0) };
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let r = widgets::wordmark(ui, &entry.app.name, ink, theme::PAGE_TITLE);
                    // The name is a Tab stop read as a heading, as on an add-on's details.
                    crate::a11y::reachable_heading(ui, &r, &entry.app.name, 2);
                    // The description and version line, in a text box Tab reaches.
                    let mut about = markdown::Doc::new(ui);
                    about.para_in(&entry.app.description, t.ink, 15.0);
                    about.para_in(&self.version_line(entry), t.muted, 12.5);
                    about.show(ui, ("hero", &id), &format!("About {}", entry.app.name));
                });
                if wide {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.allocate_ui_with_layout(vec2(action_w, theme::control_h(ui)), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            self.hero_actions(ui, entry, action_w);
                        });
                    });
                }
            });
            if !wide {
                ui.add_space(14.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), theme::control_h(ui)), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let w = ui.available_width();
                    self.hero_actions(ui, entry, w);
                });
            }
            if let Some((text, true)) = self.notes.get(&id).cloned() {
                ui.add_space(6.0);
                crate::a11y::error(ui, &text);
            }
        });
        let r = hero.response.rect;
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, t.hairline());
    }

    /// The main button, Pin and "…", left to right in a `ui` `width` wide; or the transfer. Made
    /// in the order they are seen, so Tab and the screen reader meet the main button first.
    fn hero_actions(&mut self, ui: &mut Ui, entry: &AppRelease, width: f32) {
        let id = entry.app.id.clone();
        let size = theme::control_h(ui);
        if self.jobs.contains_key(&id) {
            self.transfer_controls(ui, entry, width);
            return;
        }
        ui.spacing_mut().item_spacing.x = 8.0;
        let pin_shown = !self.settings.hidden.contains(&id);
        let squares = size + 8.0 + if pin_shown { size + 8.0 } else { 0.0 };
        let rest = (width - squares).max(120.0);
        self.details_primary(ui, entry, rest);
        let pinned = self.settings.is_pinned(&id);
        let label = if pinned { format!("Unpin {}", entry.app.name) } else { format!("Pin {} to top", entry.app.name) };
        if pin_shown {
            let r = widgets::pin_button(ui, pinned, &label, size);
            // Pinning moves the app in the list, so focus is kept on the button by name.
            self.take_focus(&FocusTarget::Named(format!("pin:{id}")), &r);
            if r.clicked() {
                self.toggle_pin(&id);
                self.focus = Some(FocusTarget::Named(format!("pin:{id}")));
            }
        }
        self.more_menu(ui, entry, Place::Details, size);
    }

    /// Overview, Gallery (when the README has pictures), Release notes and Manage, as joined tabs.
    fn details_tabs(&mut self, ui: &mut Ui, entry: &AppRelease, tab: Tab) {
        let gallery = match self.readmes.get(&entry.app.id) {
            Some(Readme::Loaded { pictures, .. }) => pictures.len(),
            _ => 0,
        };
        let mut tabs = vec![(Tab::Overview, widgets::Cell { label: "Overview", tip: "", count: None })];
        if gallery > 0 {
            tabs.push((Tab::Gallery, widgets::Cell { label: "Gallery", tip: "", count: Some(gallery) }));
        }
        tabs.push((Tab::Notes, widgets::Cell { label: "Release notes", tip: "", count: None }));
        tabs.push((Tab::Manage, widgets::Cell { label: "Manage", tip: "", count: None }));
        let mut chosen = if tab == Tab::Gallery && gallery == 0 { Tab::Overview } else { tab };
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label(format!("{} details", entry.app.name)), |ui| {
            ui.horizontal(|ui| {
                if widgets::cells(ui, &mut chosen, &tabs, 34.0) {
                    self.screen = Screen::Details { id: entry.app.id.clone(), tab: chosen };
                    self.set_status(format!("{} details. {}.", entry.app.name, chosen.label()));
                }
            });
        });
    }

    /// The Overview: the README on the left, the latest release on the right (stacked when narrow).
    fn overview(&mut self, ui: &mut Ui, entry: &AppRelease, wide: bool, t: &Tokens) {
        if wide {
            let gap = theme::COLUMN_GAP;
            let total = ui.available_width();
            let left_w = ((total - gap) * 0.58).floor();
            let right_w = total - gap - left_w;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    self.readme_text(ui, entry, t);
                });
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    self.release_section(ui, entry, t);
                });
            });
        } else {
            self.readme_text(ui, entry, t);
            ui.add_space(14.0);
            self.release_section(ui, entry, t);
        }
    }

    fn readme_text(&mut self, ui: &mut Ui, entry: &AppRelease, t: &Tokens) {
        ui.spacing_mut().item_spacing.y = 8.0;
        match self.readmes.get(&entry.app.id).cloned() {
            Some(Readme::Loaded { blocks, .. }) => {
                // The README's own title repeats the app's name; leave it out.
                let blocks: Vec<markdown::Block> = blocks
                    .into_iter()
                    .skip_while(|b| matches!(b, markdown::Block::Heading(_, t) if t.eq_ignore_ascii_case(&entry.app.name)))
                    .collect();
                let mut doc = markdown::Doc::new(ui);
                doc.blocks(&blocks, false);
                if let Some(url) = doc.show(ui, ("readme", &entry.app.id), &format!("{} overview", entry.app.name)) {
                    self.open_target(&url);
                }
            }
            Some(Readme::Failed(e)) => {
                let mut doc = markdown::Doc::new(ui);
                doc.para(&entry.app.description);
                doc.note(&format!("More about this app could not be loaded: {e}"));
                doc.show(ui, ("readme", &entry.app.id), &format!("{} overview", entry.app.name));
            }
            _ => {
                { let r = ui.label(RichText::new("Loading the app's description from GitHub…").color(t.muted)); crate::a11y::reachable(ui, &r, "Loading the app's description from GitHub…"); }
            }
        }
    }

    /// "01 / Latest release": Version, Released, Download and Platforms in hairline boxes, two to a
    /// row; then "02 / What's changed" with the release's notes.
    fn release_section(&mut self, ui: &mut Ui, entry: &AppRelease, t: &Tokens) {
        widgets::eyebrow(ui, "01", "Latest release");
        ui.add_space(4.0);
        let Some(r) = entry.release.clone() else {
            { let r = ui.label(RichText::new("No release published yet").color(t.muted)); crate::a11y::reachable(ui, &r, "No release published yet"); }
            return;
        };
        let size = self.choice(entry).map(|(a, _)| human_size(a.size));
        let released = Some(date_text(&r.published_at)).filter(|d| !d.is_empty());
        let mut systems: Vec<String> = Vec::new();
        for (_, info) in platform::downloads(&r.assets) {
            let s = info.os.to_string();
            if !systems.contains(&s) {
                systems.push(s);
            }
        }
        let version = r.version_text();
        let platforms = systems.join(", ");
        let facts: Vec<(&str, String, bool)> = [
            ("Version", Some(version), false),
            ("Released", released, false),
            ("Download", size, false),
            ("Platforms", Some(platforms).filter(|p| !p.is_empty()), true),
        ]
        .into_iter()
        .filter_map(|(label, value, platforms)| value.map(|v| (label, v, platforms)))
        .collect();
        let margin = theme::Density::get(ui.ctx()).box_margin;
        for pair in facts.chunks(2) {
            let boxes = ui.columns(pair.len(), |cols| {
                cols.iter_mut()
                    .zip(pair)
                    .map(|(col, (label, value, platforms))| {
                        egui::Frame::new()
                            .inner_margin(margin)
                            .show(col, |ui| {
                                ui.set_width(ui.available_width());
                                ui.set_min_height(32.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                widgets::hud(ui, label, t.faint);
                                if *platforms {
                                    platform_icons(ui, value, t);
                                } else {
                                    ui.add(egui::Label::new(RichText::new(value).size(14.0).color(t.ink_strong)).wrap());
                                }
                                // The box is a Tab stop read as "Version: 1.2" (1.3.1, 2.1.1).
                                let rect = ui.min_rect();
                                widgets::readable(ui, rect, *label, &format!("{label}: {value}"));
                            })
                            .response
                            .rect
                    })
                    .collect::<Vec<_>>()
            });
            let bottom = boxes.iter().map(Rect::bottom).fold(f32::NEG_INFINITY, f32::max);
            for mut rect in boxes {
                rect.max.y = bottom;
                ui.painter().rect_stroke(rect, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
            }
        }
        ui.add_space(4.0);
        widgets::eyebrow(ui, "02", "What's changed");
        let mut doc = markdown::Doc::new(ui);
        if r.notes.trim().is_empty() {
            doc.note("No notes were published with this release.");
        } else {
            let base = format!("https://raw.githubusercontent.com/{}/HEAD/", entry.app.repo);
            let (blocks, _) = markdown::parse(&r.notes, &base);
            doc.blocks(&blocks, true);
        }
        if let Some(url) = doc.show(ui, ("changed", &entry.app.id), &format!("What's changed in {}", r.version_text())) {
            self.open_target(&url);
        }
    }

    fn gallery(&mut self, ui: &mut Ui, entry: &AppRelease) {
        let t = Tokens::get(ui.ctx());
        let pictures = match self.readmes.get(&entry.app.id) {
            Some(Readme::Loaded { pictures, .. }) => pictures.clone(),
            Some(Readme::Failed(e)) => {
                { let words = format!("Pictures could not be loaded: {e}"); let r = ui.label(RichText::new(&words).color(t.muted)); crate::a11y::reachable(ui, &r, &words); }
                return;
            }
            _ => {
                { let r = ui.label(RichText::new("Loading pictures…").color(t.muted)); crate::a11y::reachable(ui, &r, "Loading pictures…"); }
                return;
            }
        };
        if pictures.is_empty() {
            { let words = format!("{} has no pictures in its README yet.", entry.app.name); let r = ui.label(RichText::new(&words).color(t.muted)); crate::a11y::reachable(ui, &r, &words); }
            return;
        }
        let width = ui.available_width().min(720.0);
        for (i, picture) in pictures.iter().enumerate() {
            self.ensure_picture(ui.ctx(), &picture.url);
            let alt = if picture.alt.trim().is_empty() { format!("Picture {} of {}", i + 1, pictures.len()) } else { picture.alt.clone() };
            widgets::eyebrow(ui, &format!("{:02}", i + 1), &format!("Picture {} of {}", i + 1, pictures.len()));
            match self.pictures.get(&picture.url) {
                Some(PictureState::Ready(texture)) => {
                    let size = texture.size_vec2();
                    let scale = (width / size.x).min(1.0);
                    // Clickable with the mouse; the Enlarge button below is the one Tab stop for it (2.4.3).
                    let r = ui.add(egui::Image::new((texture.id(), size * scale)).alt_text(alt.clone()).sense(Sense::CLICK));
                    if r.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                        self.dialog = Some(Dialog::Picture { id: entry.app.id.clone(), index: i });
                        self.dialog_opened = false;
                    }
                }
                Some(PictureState::Failed) => {
                    { let r = ui.label(RichText::new("This picture could not be loaded.").color(t.muted)); crate::a11y::reachable(ui, &r, "This picture could not be loaded."); }
                }
                _ => {
                    { let r = ui.label(RichText::new("Loading…").color(t.muted)); crate::a11y::reachable(ui, &r, "Loading…"); }
                }
            }
            // The picture's description is a Tab stop of its own (1.1.1).
            let r = ui.add(egui::Label::new(RichText::new(&alt).color(t.muted)).wrap());
            crate::a11y::reachable(ui, &r, &alt);
            if widgets::labelled_button(ui, "Enlarge", &format!("Enlarge picture {}", i + 1), Kind::Secondary, 0.0).clicked() {
                self.dialog = Some(Dialog::Picture { id: entry.app.id.clone(), index: i });
                self.dialog_opened = false;
            }
            ui.add_space(14.0);
        }
    }

    fn release_notes(&mut self, ui: &mut Ui, entry: &AppRelease, t: &Tokens) {
        let Some(r) = &entry.release else {
            { let r = ui.label(RichText::new("No release published yet").color(t.muted)); crate::a11y::reachable(ui, &r, "No release published yet"); }
            return;
        };
        let r_heading = ui.label(RichText::new(format!("v{}", r.version_text())).size(24.0).family(theme::bold()).color(t.ink_strong));
        // A Tab stop read as a heading.
        crate::a11y::reachable_heading(ui, &r_heading, &format!("What's new in {}", r.version_text()), 3);
        let date = date_text(&r.published_at);
        let mut doc = markdown::Doc::new(ui);
        if !date.is_empty() {
            doc.note(&format!("Released {date}"));
        }
        if r.notes.trim().is_empty() {
            doc.note("No notes were published with this release.");
        } else {
            let base = format!("https://raw.githubusercontent.com/{}/HEAD/", entry.app.repo);
            let (blocks, _) = markdown::parse(&r.notes, &base);
            doc.blocks(&blocks, true);
        }
        if let Some(url) = doc.show(ui, ("notes", &entry.app.id), &format!("What's new in {}", r.version_text())) {
            self.open_target(&url);
        }
        ui.add_space(8.0);
        let page = r.page_url.clone();
        let link = widgets::labelled_button(ui, "Release page ↗", "Release page on GitHub", Kind::Secondary, 0.0);
        ui.ctx().accesskit_node_builder(link.id, |node| node.set_role(Role::Link));
        if link.clicked() {
            self.open_target(&page);
        }
    }

    /// Manage: the Installation facts in rows, then the Actions, then Uninstall apart in red.
    fn manage(&mut self, ui: &mut Ui, entry: &AppRelease, t: &Tokens) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        let ctx = ui.ctx().clone();
        let heading = |ui: &mut Ui, text: &str| {
            let r = ui.label(RichText::new(text).size(16.0).family(theme::semibold()).color(t.ink_strong));
            // A Tab stop read as a heading.
            crate::a11y::reachable_heading(ui, &r, text, 3);
        };
        heading(ui, "Installation");
        let record = self.installed.get(&id).cloned();
        let row = |ui: &mut Ui, label: &str, value: &str| {
            let r = ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(label).color(t.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(value).color(t.ink));
                });
            });
            // The row is a Tab stop read as "Version: 1.2" (1.3.1, 2.1.1).
            widgets::readable(ui, r.response.rect, label, &format!("{label}: {value}"));
        };
        match &record {
            Some(record) => {
                row(ui, "Version", record.version.as_deref().unwrap_or("not known"));
                row(ui, "Installed with", &record.how.describe());
                row(ui, "Updates", &format!("{} releases", self.settings.channel_of(&id).label()));
                if let Some(tag) = self.settings.pinned_versions.get(&id) {
                    row(ui, "Held at", tag);
                }
                if let Some(at) = &record.installed_at {
                    row(ui, "Installed on", at);
                }
                if let Some(path) = location_path(record) {
                    let place = ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("Location").color(t.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::labelled_button(ui, "Copy path", &format!("Copy path: {path}"), Kind::Secondary, 0.0).clicked() {
                                ui.ctx().copy_text(path.clone());
                                self.set_status(format!("Copied {path}"));
                            }
                            ui.add(egui::Label::new(RichText::new(&path).color(t.ink)).truncate());
                        });
                    });
                    // The whole path, even when cut short on screen, is a Tab stop after Copy path.
                    widgets::readable(ui, place.response.rect, "location", &format!("Location: {path}"));
                }
            }
            None => {
                row(ui, "Installed", "No");
                row(ui, "Updates", &format!("{} releases", self.settings.channel_of(&id).label()));
            }
        }
        if let Some(r) = &entry.release {
            row(ui, "Latest release", &r.version_text());
        }
        ui.add_space(12.0);
        heading(ui, "Actions");
        let installed = record.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            // Each button that opens a dialog gets focus back when the dialog closes (2.4.3).
            if !id.ends_with(crate::app::NIGHTLY_SUFFIX) {
                let r = widgets::button(ui, "Choose version", Kind::Secondary, 190.0);
                let back = FocusTarget::Named(format!("manage-versions:{id}"));
                self.take_focus(&back, &r);
                if r.clicked() {
                    self.ensure_releases(&ctx, &id);
                    self.dialog = Some(Dialog::Versions(id.clone()));
                    self.dialog_opened = false;
                    self.dialog_return = Some(back);
                }
            }
            if installed {
                let r = widgets::button(ui, "Launch options…", Kind::Secondary, 190.0);
                let back = FocusTarget::Named(format!("manage-launch:{id}"));
                self.take_focus(&back, &r);
                if r.clicked() {
                    self.field_launch = self.settings.launch_options.get(&id).cloned().unwrap_or_default();
                    self.dialog = Some(Dialog::LaunchOptions(id.clone()));
                    self.dialog_opened = false;
                    self.dialog_return = Some(back);
                }
            }
            if let Some(path) = record.as_ref().and_then(location_path)
                && widgets::button(ui, "Show in Files", Kind::Secondary, 190.0).clicked()
            {
                let folder = std::path::Path::new(&path)
                    .parent()
                    .filter(|_| std::path::Path::new(&path).is_file())
                    .map_or_else(|| path.clone(), |p| p.to_string_lossy().into_owned());
                self.open_target(&folder);
            }
            if installed && self.choice(entry).is_some() && widgets::labelled_button(ui, "Reinstall", &format!("Download {name} again and reinstall"), Kind::Secondary, 190.0).clicked() {
                self.install(&ctx, &id);
            }
            let hidden = self.settings.hidden.contains(&id);
            if widgets::button(ui, if hidden { "Unhide App" } else { "Hide App" }, Kind::Secondary, 190.0).clicked() {
                if hidden {
                    self.settings.unhide(&id);
                    self.set_status(format!("{name} is shown again."));
                } else {
                    self.settings.hide(&id);
                    self.set_status(format!("{name} is hidden."));
                }
                self.save_settings();
            }
        });
        if installed {
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(14.0);
            let r = widgets::labelled_button(ui, "Uninstall…", &format!("Uninstall {name}…"), Kind::Danger, 190.0);
            let back = FocusTarget::Named(format!("manage-uninstall:{id}"));
            self.take_focus(&back, &r);
            if r.clicked() {
                self.dialog = Some(Dialog::ConfirmUninstall(id.clone()));
                self.dialog_opened = false;
                self.dialog_return = Some(back);
            }
        }
    }

    /// Fetches the app's README once, in the background.
    fn ensure_readme(&mut self, ctx: &egui::Context, entry: &AppRelease) {
        if self.readmes.contains_key(&entry.app.id) {
            return;
        }
        self.readmes.insert(entry.app.id.clone(), Readme::Loading);
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        let (id, repo) = (entry.app.id.clone(), entry.app.repo.clone());
        std::thread::spawn(move || {
            let url = format!("https://raw.githubusercontent.com/{repo}/HEAD/README.md");
            let result = client.get_api(&url).map(|r| r.body).map_err(|e| e.to_string());
            let _ = tx.send(crate::app::Msg::Readme { id, repo, result });
            ctx.request_repaint();
        });
    }

    /// Fetches and decodes one picture once, in the background.
    pub(crate) fn ensure_picture(&mut self, ctx: &egui::Context, url: &str) {
        if self.pictures.contains_key(url) {
            return;
        }
        self.pictures.insert(url.to_string(), PictureState::Loading);
        let (client, tx, ctx, url) = (self.client.clone(), self.tx.clone(), ctx.clone(), url.to_string());
        std::thread::spawn(move || {
            let image = client.get_bytes(&url, 12 * 1024 * 1024).ok().and_then(|bytes| decode(&bytes));
            let _ = tx.send(crate::app::Msg::Picture { url, image });
            ctx.request_repaint();
        });
    }
}

/// A picture file → pixels.
fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, image.as_flat_samples().as_slice()))
}

/// The file or folder an installed copy lives in, when it has one.
fn location_path(record: &blindcraft_native::records::Record) -> Option<String> {
    use blindcraft_native::records::How;
    let path = match &record.how {
        How::Flatpak { .. } => return None,
        How::AppImage { file } => file.clone(),
        How::Unpacked { folder, .. } => folder.clone(),
        How::WindowsInstaller { location, executable, .. } => location.clone().or_else(|| executable.clone())?,
        How::MacApp { bundle } => bundle.clone(),
        How::SystemPackage { executable, .. } => executable.clone()?,
    };
    Some(path.to_string_lossy().into_owned())
}

/// A square button with a chevron: previous (`left`) or next app. True when clicked.
pub(crate) fn step_button(ui: &mut Ui, left: bool, name: &str, t: &Tokens) -> bool {
    let size = theme::control_h(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let (fill, ink) = if resp.hovered() { (t.invert_bg, t.invert_fg) } else { (egui::Color32::TRANSPARENT, t.muted) };
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::ZERO, fill, t.hairline(), egui::StrokeKind::Inside);
    let (c, s) = (rect.center(), if left { -1.0 } else { 1.0 });
    painter.add(egui::Shape::line(vec![pos2(c.x - s * 3.0, c.y - 5.5), pos2(c.x + s * 3.0, c.y), pos2(c.x - s * 3.0, c.y + 5.5)], Stroke::new(1.75, ink)));
    widgets::paint_focus(ui, &resp, t);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name).clicked()
}

/// The systems a release has builds for, as their logos; read as the list in words.
fn platform_icons(ui: &mut Ui, platforms: &str, t: &Tokens) {
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for name in platforms.split(", ") {
                if let Some(icon) = crate::icons::platform(name) {
                    ui.add(egui::Image::new(icon).tint(t.ink_strong).fit_to_exact_size(vec2(14.0, 14.0)));
                } else {
                    ui.label(RichText::new(name).size(14.0).color(t.ink_strong));
                }
            }
        })
        .response;
    let label = platforms.to_string();
    ui.ctx().accesskit_node_builder(r.id, |node| {
        node.set_role(Role::Label);
        node.set_label(label);
    });
}
