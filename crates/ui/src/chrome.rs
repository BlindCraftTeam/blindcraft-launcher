//! The header, the launcher-update banner, the Apps toolbar and the footer, laid out as ArtCraft
//! Launcher's (`views.rs` and `app.rs` there, MIT OR Apache-2.0, see ATTRIBUTION.md).
//!
//! Accessibility changes from ArtCraft's layout:
//! - The footer's status line also carries the launcher's spoken results ("Installed TagCraft
//!   0.1.0.") as a live region, so they are announced without moving focus (4.1.3). ArtCraft shows
//!   these as toasts.
//! - The search field filters the page in place instead of opening a results popup, so focus and
//!   the reading order never leave the page.

use egui::{Color32, Rect, RichText, Sense, Ui, vec2};

use blindcraft_core::catalog;

use crate::app::{FocusTarget, LauncherApp, Page, Screen};
use crate::settings::{Sort, View};
use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind};

/// Height of the header bar.
pub(crate) const HEADER_H: f32 = 62.0;
/// Height of the footer bar.
pub(crate) const FOOTER_H: f32 = 34.0;
/// Width of the header's Bell and Gear cells.
const UTILITY_W: f32 = 40.0;
/// Below this width the search field leaves the header for a row of its own.
const MIN_HEADER_SEARCH_W: f32 = 200.0;

/// Which apps the toolbar's first tabs show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Origin {
    #[default]
    All,
    /// The BlindCraft Team's own apps.
    Team,
    /// Projects listed in apps.md.
    Community,
}

/// The page column's side padding in a window `width` wide.
pub(crate) fn side_padding(width: f32) -> f32 {
    if width < 768.0 {
        16.0
    } else if width < 1024.0 {
        24.0
    } else {
        40.0
    }
}

impl LauncherApp {
    /// The header bar. Returns whether the search field fit in it.
    pub(crate) fn header(&mut self, ui: &mut Ui) -> bool {
        let t = Tokens::get(ui.ctx());
        let width = ui.available_width();
        let pad = side_padding(width);
        let mut has_search = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.set_height(HEADER_H);
            self.brand(ui, pad, &t);
            // Drawn in reading order, so Tab goes logo, pages, search, bell, Settings (2.4.3):
            // the middle first, in the room the two icons at the right leave it.
            let row = ui.available_rect_before_wrap();
            let icons_w = 2.0 * UTILITY_W + pad;
            let middle = row.with_max_x(row.right() - icons_w);
            ui.scope_builder(egui::UiBuilder::new().max_rect(middle).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                self.page_tabs(ui);
                let remaining = ui.available_width() - 12.0;
                let gap = ((remaining - 480.0) * 0.5).max(12.0);
                let field_width = (remaining - gap).min(480.0);
                if field_width >= MIN_HEADER_SEARCH_W {
                    ui.add_space(gap);
                    self.search_field(ui, field_width);
                    has_search = true;
                }
            });
            let icons = row.with_min_x(row.right() - icons_w).with_max_x(row.right() - pad);
            ui.scope_builder(egui::UiBuilder::new().max_rect(icons).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                self.bell_cell(ui, &t);
                self.settings_cell(ui, &t);
            });
        });
        has_search
    }

    /// The BLINDCRAFT logo in the style chosen in Settings › Appearance. A button that goes back to
    /// the Apps page.
    fn brand(&mut self, ui: &mut Ui, pad: f32, t: &Tokens) {
        let style = self.settings.logo;
        let logo_size = crate::brand::size(ui, style);
        let cell_w = pad + logo_size.x + 24.0;
        let (cell, resp) = ui.allocate_exact_size(vec2(cell_w, HEADER_H), Sense::click());
        let logo = Rect::from_min_size(egui::pos2(cell.left() + pad, cell.center().y - logo_size.y / 2.0), logo_size);
        crate::brand::paint(ui, style, logo, t);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "BlindCraft, go to Apps"));
        if resp.has_focus() {
            widgets::paint_focus_ring(ui, logo.expand(4.0), t);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.page = Page::Apps;
            self.screen = Screen::Catalog;
            self.set_status("Apps page.");
        }
    }

    /// Apps and Fonts (and Nightly while it is on), as joined tabs.
    fn page_tabs(&mut self, ui: &mut Ui) {
        let mut pages = vec![(Page::Apps, widgets::Cell { label: "Apps", tip: "", count: None })];
        if self.settings.nightly {
            pages.push((Page::Nightly, widgets::Cell { label: "Nightly", tip: "Pre-release builds", count: None }));
        } else if self.page == Page::Nightly {
            self.page = Page::Apps;
        }
        pages.push((Page::Fonts, widgets::Cell { label: "Fonts", tip: "", count: None }));
        // No tab is chosen while Settings covers the pages.
        let mut active = if matches!(self.screen, Screen::Settings(_)) { None } else { Some(self.page) };
        let options: Vec<_> = pages.into_iter().map(|(p, c)| (Some(p), c)).collect();
        ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::TabList).accessibility_label("Pages"), |ui| {
            if widgets::cells(ui, &mut active, &options, 38.0)
                && let Some(page) = active
            {
                self.page = page;
                self.screen = Screen::Catalog;
                let label = match page {
                    Page::Apps => "Apps",
                    Page::Fonts => "Fonts",
                    Page::Nightly => "Nightly",
                };
                self.set_status(format!("{label} page."));
            }
        });
    }

    /// The search field: a magnifier inside on the left, Ctrl+K on the right. Ctrl+K puts focus in
    /// it from anywhere. It searches the page shown: apps, or fonts on the Fonts page.
    pub(crate) fn search_field(&mut self, ui: &mut Ui, width: f32) {
        let t = Tokens::get(ui.ctx());
        let id = egui::Id::unique("search-field");
        if self.dialog.is_none() && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            ui.memory_mut(|m| m.request_focus(id));
            if self.page == Page::Nightly || !matches!(self.screen, Screen::Catalog) {
                self.page = if self.page == Page::Fonts { Page::Fonts } else { Page::Apps };
                self.screen = Screen::Catalog;
            }
        }
        let fonts = self.page == Page::Fonts;
        let show_shortcut = width >= 220.0;
        let margin = egui::Margin { left: 32, right: if show_shortcut { 54 } else { 10 }, top: 0, bottom: 0 };
        let (hint, name) = if fonts { ("Search fonts", "Search fonts") } else { ("Search apps, fonts", "Search apps") };
        let text = if fonts { &mut self.fonts.query } else { &mut self.search };
        let field = ui.add(
            egui::TextEdit::singleline(text)
                .id(id)
                .hint_text(RichText::new(hint).color(t.muted))
                .desired_width(width)
                .min_size(vec2(0.0, 38.0))
                .align(egui::Align2::LEFT_CENTER)
                .margin(margin),
        );
        crate::a11y::name(ui, &field, name);
        widgets::paint_focus(ui, &field, &t);
        if let Some(icon) = crate::icons::glyph("search") {
            egui::Image::new(icon)
                .tint(t.muted)
                .paint_at(ui, Rect::from_center_size(egui::pos2(field.rect.left() + 16.0, field.rect.center().y), vec2(14.0, 14.0)));
        }
        if show_shortcut {
            let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::K));
            ui.painter().text(
                field.rect.right_center() - vec2(10.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                shortcut,
                egui::FontId::new(11.0, theme::medium()),
                t.muted,
            );
        }
        if field.changed() {
            self.search_changed = Some(std::time::Instant::now());
            if !fonts {
                self.screen = Screen::Catalog;
            }
        }
    }

    /// A header cell 40 wide with a 16 px icon and a hairline on its left.
    fn header_cell(ui: &mut Ui, icon: &str, name: &str, selected: bool, t: &Tokens) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(UTILITY_W, UTILITY_W), Sense::click());
        let p = ui.painter();
        let hovered = resp.hovered();
        if selected {
            p.rect_filled(rect, egui::CornerRadius::ZERO, t.segment_selected);
            p.rect_filled(rect.with_min_y(rect.bottom() - 2.0), egui::CornerRadius::ZERO, t.accent);
        } else if hovered {
            p.rect_filled(rect, egui::CornerRadius::ZERO, t.hover);
        }
        p.vline(rect.left() + 0.5, rect.y_range(), t.hairline());
        if let Some(image) = crate::icons::glyph(icon) {
            let tint = if hovered || selected { t.ink_strong } else { t.muted };
            egui::Image::new(image).tint(tint).paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
        }
        widgets::paint_focus(ui, &resp, t);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, name));
        resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn settings_cell(&mut self, ui: &mut Ui, t: &Tokens) {
        let in_settings = matches!(self.screen, Screen::Settings(_));
        let r = Self::header_cell(ui, "settings", "Settings", in_settings, t);
        self.take_focus(&FocusTarget::Named("Settings".into()), &r);
        if r.clicked() {
            self.screen = if in_settings { Screen::Catalog } else { Screen::Settings(crate::settings_page::Section::General) };
            self.set_status(if in_settings { "Settings closed." } else { "Settings. General." });
        }
    }

    /// The bell: announcements, with a blue dot while some are unread (and "3 unread" in its name).
    fn bell_cell(&mut self, ui: &mut Ui, t: &Tokens) {
        let unread = self.unread_announcements();
        let name = if unread > 0 { format!("Announcements, {unread} unread") } else { "Announcements".to_string() };
        let open = matches!(self.dialog, Some(crate::app::Dialog::Announcements));
        let r = Self::header_cell(ui, "bell", &name, open, t);
        if unread > 0 {
            ui.painter().circle_filled(r.rect.center() + vec2(6.0, -6.0), 3.5, t.accent);
        }
        self.take_focus(&FocusTarget::Named("Announcements".into()), &r);
        if r.clicked() {
            self.dialog = Some(crate::app::Dialog::Announcements);
            self.dialog_opened = false;
        }
    }

    /// The banner over the toolbar when a newer BlindCraft Launcher is out.
    pub(crate) fn launcher_banner(&mut self, ui: &mut Ui) {
        let Some(release) = self.launcher_update.clone() else { return };
        if self.launcher_update_dismissed {
            return;
        }
        let t = Tokens::get(ui.ctx());
        egui::Frame::new()
            .fill(theme::tint(t.accent, if t.dark { 0.10 } else { 0.07 }))
            .stroke(egui::Stroke::new(1.0, theme::tint(t.accent, 0.6)))
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let tag = widgets::caps(ui, "Update", theme::HUD_SIZE, theme::bold(), theme::HUD_SPACING, Color32::WHITE);
                    let (rect, _) = ui.allocate_exact_size(tag.size() + vec2(16.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, t.consent_action);
                    ui.painter().galley(rect.center() - tag.size() / 2.0, tag, Color32::WHITE);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{} {} is available.", catalog::LAUNCHER_NAME, release.version_text())).family(theme::medium()).color(t.ink_strong),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let size = theme::control_h(ui);
                        let close = widgets::square(ui, widgets::Mark::Drawn(widgets::Glyph::Close), widgets::Tone::Raised, false, size);
                        if widgets::name_button(ui, close, "Dismiss the update").clicked() {
                            self.launcher_update_dismissed = true;
                            self.set_status("Launcher update hidden.");
                        }
                        if self.can_self_update() {
                            if widgets::button(ui, "Update and restart", Kind::Primary, 0.0)
                                .on_hover_text("Downloads the new version, replaces this one and opens it again.")
                                .clicked()
                            {
                                let ctx = ui.ctx().clone();
                                self.self_update(&ctx);
                            }
                        } else if widgets::button(ui, "Download", Kind::Primary, 0.0).clicked() {
                            self.open_target(&release.page_url.clone());
                        }
                        ui.add_space(8.0);
                        let link = widgets::hud(ui, "What's new ↗", t.muted).interact(Sense::click());
                        link.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, "What's new"));
                        widgets::paint_focus(ui, &link, &t);
                        if link.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.open_target(&release.page_url.clone());
                        }
                    });
                });
            });
        ui.add_space(14.0);
    }

    /// The Apps toolbar: All apps / BlindCraft / Community on the left; Sort (card views only) and
    /// the hidden-apps toggle beside them; Update all, refresh and the view square on the right.
    pub(crate) fn toolbar(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.horizontal(|ui| {
            let wide = ui.available_width() >= 680.0;
            let options = [
                (Origin::All, widgets::Cell { label: "All apps", tip: "", count: None }),
                (Origin::Team, widgets::Cell { label: "BlindCraft", tip: "The BlindCraft Team's apps", count: None }),
                (Origin::Community, widgets::Cell { label: "Community", tip: "Other projects the team lists", count: None }),
            ];
            let _ = wide;
            ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::TabList).accessibility_label("Show"), |ui| {
                if widgets::cells(ui, &mut self.origin, &options, widgets::toolbar_h(ui)) {
                    let label = match self.origin {
                        Origin::All => "All apps",
                        Origin::Team => "BlindCraft Team apps",
                        Origin::Community => "Community apps",
                    };
                    let count = self.visible_ids().len();
                    self.set_status(format!("{label}: {count}."));
                }
            });
            if self.settings.view != View::Table {
                ui.add_space(12.0);
                self.sort_picker(ui);
            }
            if !self.settings.hidden.is_empty() {
                ui.add_space(12.0);
                let showing = self.settings.showing_hidden;
                let label = format!("Hidden Apps {}", self.settings.hidden.len());
                let r = widgets::button(ui, &label, if showing { Kind::Primary } else { Kind::Secondary }, 0.0).on_hover_text("Apps you hid");
                ui.ctx().accesskit_node_builder(r.id, |node| {
                    node.set_toggled(if showing { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
                });
                if r.clicked() {
                    self.settings.showing_hidden = !showing;
                    self.save_settings();
                    self.set_status(if self.settings.showing_hidden { "Showing hidden apps." } else { "Showing all apps." });
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.view_square(ui);
                ui.add_space((12.0 - ui.spacing().item_spacing.x).max(0.0));
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let r = widgets::refresh_button(ui, if self.checking { "Checking for updates" } else { "Check for updates" }, self.checking);
                    self.take_focus(&FocusTarget::Named("Check for updates".into()), &r);
                    if r.clicked() {
                        let ctx = ui.ctx().clone();
                        self.check_now(&ctx);
                    }
                    let updates = self.updates().len();
                    if updates > 0 {
                        ui.add_space(-1.0);
                        let name = format!("Update all ({updates})");
                        let size = vec2(104.0_f32.max(widgets::button_width(ui, "Update all", 0.0)), widgets::toolbar_h(ui));
                        if widgets::sized_button(ui, "Update all", &name, Kind::Toolbar, size)
                            .on_hover_text(if updates == 1 { "Update 1 app".to_string() } else { name.clone() })
                            .clicked()
                        {
                            let ctx = ui.ctx().clone();
                            self.update_all(&ctx);
                        }
                    }
                });
            });
        });
        if let Some(err) = self.catalog.list_error.clone() {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("The live list of apps could not be read, so the built-in list is shown. {err}")).color(t.bad));
        }
    }

    /// The View square: one click moves Table → Small → Medium → Large → Table; a right click
    /// lists every view.
    fn view_square(&mut self, ui: &mut Ui) {
        let view = self.settings.view;
        let glyph = match view {
            View::Table => "list",
            View::Small => "grid-3x3",
            View::Medium => "layout-grid",
            View::Large => "square",
        };
        let short = |v: View| match v {
            View::Table => "Table",
            View::Small => "Small",
            View::Medium => "Medium",
            View::Large => "Large",
        };
        let next = match view {
            View::Table => View::Small,
            View::Small => View::Medium,
            View::Medium => View::Large,
            View::Large => View::Table,
        };
        let response = widgets::view_button(ui, glyph, short(view), short(next));
        if response.clicked() {
            self.settings.view = next;
            if next != View::Table {
                self.settings.card_size = next;
            }
            self.save_settings();
            self.set_status(format!("View: {}.", next.label().to_lowercase()));
        }
        let open = if response.secondary_clicked() { Some(egui::SetOpenCommand::Bool(true)) } else { None };
        egui::Popup::menu(&response).open_memory(open).align(egui::RectAlign::BOTTOM_END).width(200.0).show(|ui| {
            ui.set_min_width(ui.available_width());
            for choice in [View::Small, View::Medium, View::Large, View::Table] {
                if ui.selectable_label(self.settings.view == choice, short(choice)).clicked() {
                    self.settings.view = choice;
                    if choice != View::Table {
                        self.settings.card_size = choice;
                    }
                    self.save_settings();
                    self.set_status(format!("View: {}.", choice.label().to_lowercase()));
                    ui.close();
                }
            }
        });
    }

    /// The sort box for card views (the table sorts by its column headings). It shows the order in
    /// force, which is also its accessible value.
    fn sort_picker(&mut self, ui: &mut Ui) {
        let sort = self.settings.sort;
        ui.scope(|ui| {
            widgets::dropdown_style(ui);
            let response = egui::ComboBox::from_id_salt("sort")
                .selected_text(RichText::new(sort.label()).size(13.0))
                .width(170.0)
                .show_ui(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for choice in Sort::ALL {
                        let r = ui.selectable_value(&mut self.settings.sort, choice, choice.label());
                        crate::a11y::focus_ring(ui, &r);
                    }
                })
                .response;
            let name = format!("{}, Sort", sort.label());
            response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &name);
                info.current_text_value = Some(sort.label().to_owned());
                info
            });
            widgets::paint_focus(ui, &response, &Tokens::get(ui.ctx()));
        });
        if self.settings.sort != sort {
            self.save_settings();
            self.set_status(format!("Sorted by {}.", self.settings.sort.label().to_lowercase()));
        }
    }

    /// The footer: when the list was last checked and the latest result on the left, in small
    /// capitals; the team's GitHub link on the right. The result is a live region (4.1.3).
    pub(crate) fn footer(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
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
        let links = [widgets::IconLink { name: "GitHub", label: "BlindCraft Team on GitHub", url: catalog::ORG_URL }];
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(url) = widgets::icon_links(ui, 13.0, &links) {
                self.open_target(&url);
            }
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let avail = ui.available_width();
                let mut job = egui::text::LayoutJob::default();
                let format = |color| egui::TextFormat {
                    font_id: egui::FontId::new(theme::HUD_SIZE, theme::semibold()),
                    color,
                    extra_letter_spacing: theme::HUD_SPACING,
                    ..Default::default()
                };
                job.append(&checked.to_uppercase(), 0.0, format(t.faint));
                let status = self.status.clone();
                if !status.is_empty() {
                    job.append(&format!("  ·  {}", status.to_uppercase()), 0.0, format(t.muted));
                }
                // Wrapped, never cut off: the footer grows to the lines the text needs (1.4.4,
                // 1.4.10), and is its usual one line whenever the text fits.
                job.wrap = egui::text::TextWrapping { max_width: avail.max(1.0), ..Default::default() };
                let galley = ui.painter().layout_job(job);
                let needed = galley.size().y;
                let key = egui::Id::unique("footer-text-height");
                if ui.ctx().data(|d| d.get_temp::<f32>(key)).is_none_or(|h| (h - needed).abs() > 0.5) {
                    ui.ctx().data_mut(|d| d.insert_temp(key, needed));
                    ui.ctx().request_repaint();
                }
                let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
                ui.painter().galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, t.faint);
                // The check line, then the latest result as a live region, read as written.
                let label = checked.clone();
                ui.ctx().accesskit_node_builder(resp.id, |node| {
                    node.set_role(egui::accesskit::Role::Label);
                    node.set_label(label);
                });
                let live = ui.interact(rect, egui::Id::unique("footer-status"), Sense::hover());
                ui.ctx().accesskit_node_builder(live.id, |node| {
                    node.set_role(egui::accesskit::Role::Status);
                    node.set_live(egui::accesskit::Live::Polite);
                    node.set_label(status.clone());
                });
            });
        });
    }

    /// The Apps page: the search (when the header has no room for it), the update banner and the
    /// toolbar scroll away with the cards or table, in one scroll area as wide as the window, its
    /// content kept to the centred column. Once the toolbar is out of sight a Back to top square
    /// appears at the bottom right.
    pub(crate) fn apps_page(&mut self, ui: &mut Ui, room: egui::Rect, rail: egui::Rect, header_has_search: bool) {
        let key = egui::Id::unique("back-to-top");
        let mut scroll = egui::ScrollArea::vertical().id_salt("apps-page").auto_shrink([false, false]);
        if ui.ctx().data_mut(|d| d.remove_temp::<bool>(key)).is_some() {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let toolbar_gone = ui
            .scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                scroll
                    .show(ui, |ui| {
                        let view_top = ui.clip_rect().top();
                        let left = ui.max_rect().left() + rail.left() - room.left();
                        let column = egui::Rect::from_min_size(egui::pos2(left, ui.cursor().top()), egui::vec2(rail.width(), f32::INFINITY));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                            if !header_has_search {
                                ui.add_space(16.0);
                                self.search_field(ui, ui.available_width());
                            }
                            ui.add_space(if header_has_search { 24.0 } else { 12.0 });
                            self.launcher_banner(ui);
                            self.toolbar(ui);
                            let bottom = ui.cursor().top();
                            ui.add_space(18.0);
                            self.catalog_view(ui);
                            ui.add_space(24.0);
                            bottom <= view_top
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if toolbar_gone && matches!(self.screen, Screen::Catalog) {
            let size = 36.0;
            let slot = egui::Rect::from_min_size(egui::pos2(rail.right() - size, room.bottom() - size - 16.0), egui::vec2(size, size));
            let pressed = ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| crate::widgets::icon_button(ui, "arrow-up", "Back to top")).inner;
            if pressed.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(key, true));
                ui.ctx().request_repaint();
            }
        }
    }
}
