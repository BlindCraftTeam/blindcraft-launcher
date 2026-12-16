//! Settings › Appearance, laid out as ArtCraft Launcher's (MIT OR Apache-2.0, see ATTRIBUTION.md):
//! a card of rows (Mode, Theme, Logo, Density, Text size, Icon size), Custom app icons under it,
//! and a Live preview card beside them (under them in a narrow window).
//!
//! Accessibility changes from ArtCraft's page:
//! - Text size scales text, controls and icons together and goes up to 300%, where ArtCraft's
//!   scales text only, up to 125%. Text at 200% then never runs out of its control (WCAG 1.4.4).
//! - The sample buttons in the preview say in their names that they are samples and what they do.

use egui::{Rect, Sense, Ui, vec2};

use blindcraft_native::records::{How, Record};
use blindcraft_native::shortcut_icon;

use crate::a11y;
use crate::app::LauncherApp;
use crate::settings::{Density, FontChoice, LogoStyle, Mode, View};
use crate::theme::{self, Tokens};
use crate::settings_parts::{divider, note, rows_card, setting_row, stacked_row};
use crate::widgets::{self, Cell, Kind};

/// The text sizes offered, in percent.
const TEXT_SIZES: [u32; 10] = [75, 90, 100, 110, 125, 150, 175, 200, 250, 300];

/// What happened to the shortcut of an app with a custom icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutIcon {
    Updated,
    /// The launcher made no shortcut for this app (a Flatpak, a system package, an installer).
    NoShortcut,
    Failed(String),
}

impl ShortcutIcon {
    fn words(&self) -> String {
        match self {
            Self::Updated => "shortcut updated".into(),
            Self::NoShortcut => "no launcher shortcut to update".into(),
            Self::Failed(e) => format!("shortcut not updated: {e}"),
        }
    }
}

fn cell(label: &str) -> Cell<'_> {
    Cell { label, tip: "", count: None }
}

/// The logo styles as tiles, three to a row (two where narrow), each showing its logo on the
/// header's background with its name under it. A radio group: each tile is a radio button.
fn logo_grid(ui: &mut Ui, value: &mut LogoStyle) -> bool {
    let t = Tokens::get(ui.ctx());
    let before = *value;
    let width = ui.available_width();
    let columns = if width < 420.0 { 2.0 } else { 3.0 };
    let gap = 8.0;
    let stage = crate::brand::tile_stage(ui);
    let size = vec2(((width - gap * (columns - 1.0)) / columns).floor(), stage.y + 24.0);
    ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::RadioGroup).accessibility_label("Logo"), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            // One Tab stop, on the chosen logo; the arrow keys, Home and End choose another.
            let current = LogoStyle::ALL.iter().position(|s| s == value).unwrap_or(0);
            let group = crate::keys::Roving::new(ui.scope_id().with("logo-styles"), LogoStyle::ALL.len(), current);
            for (index, style) in LogoStyle::ALL.into_iter().enumerate() {
                logo_tile(ui, value, style, size, &t, &group, index);
            }
        });
    });
    *value != before
}

fn logo_tile(ui: &mut Ui, value: &mut LogoStyle, style: LogoStyle, size: egui::Vec2, t: &Tokens, group: &crate::keys::Roving, index: usize) {
    let on = *value == style;
    let (rect, resp) = ui.allocate_exact_size(size, group.sense(ui, index));
    if let Some(target) = group.item(ui, index, &resp) {
        *value = LogoStyle::ALL[target];
    }
    let stage = rect.with_max_y(rect.bottom() - 24.0);
    let (fill, ink) = match (on, resp.hovered()) {
        (true, _) => (t.segment_selected, t.ink_strong),
        (false, true) => (t.hover, t.ink_strong),
        (false, false) => (t.sunken, t.muted),
    };
    let p = ui.painter();
    p.rect_filled(rect, 0.0, fill);
    p.rect_filled(stage, 0.0, t.top_bar);
    let natural = crate::brand::size(ui, style);
    let logo = natural * ((stage.width() - 24.0) / natural.x).min(1.0);
    crate::brand::paint(ui, style, Rect::from_center_size(stage.center(), logo), t);
    p.text(rect.with_min_y(stage.bottom()).center(), egui::Align2::CENTER_CENTER, style.label(), egui::FontId::new(12.0, theme::medium()), ink);
    let outline = if on { egui::Stroke::new(2.0, t.accent) } else { t.hairline() };
    p.rect_stroke(rect, 0.0, outline, egui::StrokeKind::Inside);
    widgets::paint_focus(ui, &resp, t);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, style.label()));
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.clear_selected();
        node.set_toggled(if on { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
    });
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *value = style;
    }
}

fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::System => "Match system",
        Mode::Light => "Light",
        Mode::Dark => "Dark",
    }
}

fn size_label(size: View) -> &'static str {
    match size {
        View::Small => "Small",
        View::Large => "Large",
        View::Medium | View::Table => "Medium",
    }
}

/// The card icon's side for a card size (ArtCraft's sizes on a wide window).
fn card_icon(size: View) -> f32 {
    match size {
        View::Small => 52.0,
        View::Large => 106.0,
        View::Medium | View::Table => 76.0,
    }
}

/// The program a launcher-made shortcut opens.
fn executable_of(record: &Record) -> Option<std::path::PathBuf> {
    match &record.how {
        How::Unpacked { executable, .. } => Some(executable.clone()),
        How::WindowsInstaller { executable, .. } => executable.clone(),
        _ => None,
    }
}

impl LauncherApp {
    /// The Appearance section: its rows, then Custom app icons.
    pub(crate) fn appearance_body(&mut self, ui: &mut Ui) {
        self.appearance_rows(ui);
        self.custom_icons_section(ui);
    }

    fn appearance_rows(&mut self, ui: &mut Ui) {
        let mut changed_theme = false;
        rows_card(ui, |ui| {
            setting_row(ui, "Mode", "Follow the system or choose a mode.", false, |ui, _| {
                let mut mode = self.settings.mode;
                let options = Mode::ALL.map(|m| (m, cell(mode_label(m))));
                if widgets::choice_cells(ui, "Mode", "Follow the system or choose a mode.", &mut mode, &options) {
                    self.settings.mode = mode;
                    changed_theme = true;
                    self.set_status(format!("Mode: {}.", mode_label(mode)));
                }
            });
            setting_row(ui, "Theme", "Launcher color palette.", false, |ui, _| {
                ui.label("BlindCraft");
            });
            stacked_row(ui, "Logo", "The BlindCraft logo in the header.", false, |ui, _| {
                let mut logo = self.settings.logo;
                if logo_grid(ui, &mut logo) {
                    self.settings.logo = logo;
                    self.save_settings();
                    self.set_status(format!("Logo: {}.", logo.label()));
                }
            });
            setting_row(ui, "Density", "Comfortable gives controls more room.", false, |ui, _| {
                let mut density = self.settings.density;
                let options = [(Density::Compact, cell("Compact")), (Density::Comfortable, cell("Comfortable"))];
                if widgets::choice_cells(ui, "Density", "Comfortable gives controls more room.", &mut density, &options) {
                    self.settings.density = density;
                    changed_theme = true;
                    self.set_status(format!("Density: {}.", density.label()));
                    // What this pass drew has the old density; draw it again in the new one.
                    ui.ctx().request_discard("the density changed");
                }
            });
            let help = "Scales text, controls and icons together. Ctrl and plus or minus do the same.";
            setting_row(ui, "Text size", help, false, |ui, label| {
                let now = (self.settings.zoom * 100.0).round() as u32;
                let mut chosen = now;
                let response = ui
                    .scope(|ui| {
                        widgets::dropdown_style(ui);
                        egui::ComboBox::from_id_salt("appearance-text-size")
                            .selected_text(format!("{now}%"))
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for size in TEXT_SIZES {
                                    crate::widgets::option(ui, &mut chosen, size, format!("{size}%"));
                                }
                            })
                            .response
                    })
                    .inner;
                let _ = response.labelled_by(label);
                if chosen != now {
                    let ctx = ui.ctx().clone();
                    self.set_zoom(&ctx, chosen as f32 / 100.0);
                }
            });
            let system = self.look.text_scale;
            let help = if (system - 1.0).abs() < 0.001 {
                "Your system's text size is normal now. When you make it larger, the launcher's text grows with it.".to_string()
            } else {
                format!("Your system's text size is {:.0} percent. The launcher's text size is on top of it.", system * 100.0)
            };
            let mut follow = self.settings.follow_system_text;
            if crate::settings_parts::switch_row(ui, &mut follow, "Follow the system's text size", &help, false).changed() {
                self.settings.follow_system_text = follow;
                self.save_settings();
                let ctx = ui.ctx().clone();
                ctx.set_zoom_factor(self.settings.zoom * self.text_scale());
                self.set_status(if follow { "Following the system's text size." } else { "Not following the system's text size." });
            }
            let font_help = "The launcher's own font, or the font your system uses for its menus and windows.";
            setting_row(ui, "Font", font_help, false, |ui, _| {
                let mut font = self.settings.font;
                let options = [(FontChoice::Launcher, cell("Launcher font")), (FontChoice::System, cell("System font"))];
                if widgets::choice_cells(ui, "Font", font_help, &mut font, &options) {
                    self.settings.font = font;
                    self.save_settings();
                    let system = (font == FontChoice::System).then(|| self.look.font.clone()).flatten();
                    theme::use_font(ui.ctx(), system.as_deref());
                    self.set_status(match (font, &system) {
                        (FontChoice::System, Some(_)) => "Font: system font.",
                        (FontChoice::System, None) => "The system's font could not be found, so the launcher font is used.",
                        (FontChoice::Launcher, _) => "Font: launcher font.",
                    });
                }
            });
            setting_row(ui, "Icon size", "Sets app icon size on cards in Apps and Nightly.", true, |ui, _| {
                let mut size = self.settings.icon_size();
                let options = [View::Small, View::Medium, View::Large].map(|s| (s, cell(size_label(s))));
                if widgets::choice_cells(ui, "Icon size", "Sets app icon size on cards in Apps and Nightly.", &mut size, &options) {
                    self.settings.set_icon_size(size);
                    self.save_settings();
                    self.set_status(format!("Icon size: {}.", size_label(size)));
                }
            });
        });
        if changed_theme {
            theme::install(ui.ctx(), &self.settings, &self.look);
            self.save_settings();
        }
        ui.add_space(14.0);
    }

    /// A sample app card that follows the choices: the header's logo, then a card with an app's
    /// icon at half the card size, its name, version and description, and two sample buttons.
    pub(crate) fn live_preview(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let sample = self
            .catalog
            .apps
            .iter()
            .find(|e| self.installed.contains_key(&e.app.id) && crate::catalog::is_team_app(&e.app))
            .or_else(|| self.catalog.apps.iter().find(|e| crate::catalog::is_team_app(&e.app)))
            .or_else(|| self.catalog.apps.first())
            .cloned();
        crate::settings_parts::context_card(ui, "Live preview", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(egui::RichText::new("BlindCraft").size(12.0).color(t.accent_ink));
                let rest = format!(
                    " · {} · {}% · {}",
                    self.settings.density.label(),
                    (self.settings.zoom * 100.0).round(),
                    size_label(self.settings.icon_size())
                );
                ui.label(egui::RichText::new(rest).size(12.0).color(t.muted));
            });
            ui.add_space(10.0);
            let mut open = None;
            egui::Frame::new().fill(t.top_bar).stroke(t.hairline()).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let logo = crate::brand::size(ui, self.settings.logo);
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), crate::brand::MARK), Sense::hover());
                let fit = logo * (row.width() / logo.x).min(1.0);
                crate::brand::paint(ui, self.settings.logo, Rect::from_min_size(egui::pos2(row.left(), row.center().y - fit.y / 2.0), fit), &t);
                ui.add_space(10.0);
                let Some(entry) = sample else {
                    note(ui, "The sample card appears once the app list has loaded.");
                    return;
                };
                egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let icon = card_icon(self.settings.icon_size()) / 2.0;
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(icon, icon), Sense::hover());
                        self.paint_icon(ui, &entry, rect);
                        ui.vertical(|ui| {
                            let ink = self.app_ink(ui.ctx(), &entry);
                            widgets::wordmark(ui, &entry.app.name, ink, 16.0);
                            let version = self
                                .installed
                                .get(&entry.app.id)
                                .and_then(|r| r.version.clone())
                                .or_else(|| entry.release.as_ref().map(|r| r.version_text()));
                            if let Some(version) = version {
                                ui.label(egui::RichText::new(version).size(12.0).color(t.muted));
                            }
                        });
                    });
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(entry.app.description.as_str()).truncate());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let w = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor();
                        let name = &entry.app.name;
                        let o = widgets::labelled_button(ui, "Open", &format!("Open, a sample button: shows {name} details"), Kind::Secondary, w);
                        let u = widgets::labelled_button(ui, "Update", &format!("Update, a sample button: shows {name} details"), Kind::TableUpdate, w);
                        if o.on_hover_text("App details").clicked() || u.on_hover_text("App details").clicked() {
                            open = Some(entry.app.id.clone());
                        }
                    });
                });
            });
            if let Some(id) = open {
                self.open_details(&id);
            }
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);
            note(ui, "Mode, Logo, Density, Text size and Icon size change this preview as you choose them.");
        });
    }

    /// Custom app icons: the "Update app shortcuts" switch, then a row per BlindCraft app with
    /// its icon, whether it is the person's own, and Set icon / Change and Reset.
    fn custom_icons_section(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        crate::settings_parts::group_heading(ui, "Custom app icons");
        note(ui, "BlindCraft apps only · Community apps keep their own icons. PNG, ICO, JPEG or BMP, up to 4 MB.");
        ui.add_space(8.0);
        let apps: Vec<_> = self
            .catalog
            .apps
            .iter()
            .filter(|e| crate::catalog::is_team_app(&e.app) && !self.settings.hidden.contains(&e.app.id))
            .cloned()
            .collect();
        let (mut pick, mut reset, mut switched) = (None, None, false);
        rows_card(ui, |ui| {
            if shortcut_icon::SUPPORTED {
                let help = if cfg!(windows) {
                    "Also update the Start menu shortcut icon the launcher made when you set a custom app icon."
                } else {
                    "Also update the app's menu icon the launcher made when you set a custom app icon."
                };
                let mut on = self.settings.update_app_shortcuts;
                switched = widgets::switch_row(ui, &mut on, "Update app shortcuts", help).changed();
                self.settings.update_app_shortcuts = on;
                divider(ui, ui.cursor().top());
            }
            if apps.is_empty() {
                ui.add_space(12.0);
                note(ui, "The apps appear here once the app list has loaded.");
                ui.add_space(12.0);
            }
            for (i, entry) in apps.iter().enumerate() {
                let id = entry.app.id.clone();
                let name = entry.app.name.clone();
                let custom = self.custom_icons.contains_key(&id);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 56.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_height(56.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    self.paint_icon(ui, entry, rect);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // Beside the icon's middle: the row is 56 tall, the two lines about 36.
                        ui.add_space(10.0);
                        ui.strong(&name);
                        let (state, ink) = if custom { ("Custom icon", t.accent_ink) } else { ("Default icon", t.muted) };
                        let shortcut = self.shortcut_icons.get(&id).filter(|_| custom && self.settings.update_app_shortcuts);
                        let state = shortcut.map_or_else(|| state.to_string(), |s| format!("{state} · {}", s.words()));
                        let r = ui.add(egui::Label::new(egui::RichText::new(&state).size(12.0).color(ink)).wrap());
                        a11y::reachable(ui, &r, &format!("{name}: {state}"));
                    });
                    // Change (or Set icon), then Reset: in the order they are seen (2.4.3).
                    widgets::right_aligned(ui, &format!("icon-buttons-{id}"), |ui| {
                        let text = if custom { "Change" } else { "Set icon" };
                        let label = if custom { format!("Change {name}'s icon") } else { format!("Set icon for {name}") };
                        let change = widgets::labelled_button(ui, text, &label, Kind::Secondary, 96.0);
                        self.take_focus(&crate::app::FocusTarget::Named(format!("icon:{id}")), &change);
                        if change.clicked() {
                            pick = Some((id.clone(), name.clone()));
                        }
                        if custom && widgets::labelled_button(ui, "Reset", &format!("Reset {name}'s icon"), Kind::Secondary, 74.0).clicked() {
                            reset = Some(id.clone());
                        }
                    });
                });
                if i + 1 < apps.len() {
                    divider(ui, ui.cursor().top());
                }
            }
        });
        ui.add_space(14.0);
        if switched {
            self.save_settings();
            if self.settings.update_app_shortcuts {
                self.shortcut_icons.clear();
                self.set_status("App shortcuts will show custom icons.");
            } else {
                let ids: Vec<String> = self.shortcut_icons.iter().filter(|(_, s)| **s == ShortcutIcon::Updated).map(|(id, _)| id.clone()).collect();
                let failed: Vec<String> = ids.iter().filter_map(|id| self.restore_shortcut(id).err()).collect();
                self.shortcut_icons.clear();
                self.set_status(if failed.is_empty() { "App shortcuts show their own icons again.".to_string() } else { failed.join(" ") });
            }
        }
        if let Some((id, name)) = pick {
            if let Some(source) = crate::custom_icons::pick(&name) {
                match crate::custom_icons::set(&id, &source) {
                    Ok(image) => {
                        self.set_custom_icon(ui.ctx(), &id, Some(image));
                        self.shortcut_icons.remove(&id);
                        self.set_status(format!("{name} now uses your icon."));
                    }
                    Err(e) => self.set_status(format!("{name}'s icon was not changed: {e}")),
                }
            } else {
                self.set_status(format!("{name}'s icon was not changed."));
            }
        }
        if let Some(id) = reset {
            let name = self.app_name(&id);
            let shortcut = if matches!(self.shortcut_icons.get(&id), Some(ShortcutIcon::Updated)) { self.restore_shortcut(&id) } else { Ok(()) };
            match shortcut.and_then(|()| crate::custom_icons::reset(&id)) {
                Ok(()) => {
                    self.set_custom_icon(ui.ctx(), &id, None);
                    self.shortcut_icons.remove(&id);
                    self.set_status(format!("{name} uses its own icon again."));
                    // The Reset button is gone: focus goes to Set icon in the same row.
                    self.focus = Some(crate::app::FocusTarget::Named(format!("icon:{id}")));
                }
                Err(e) => self.set_status(format!("{name}'s icon was not reset: {e}")),
            }
        }
    }

    /// Keeps the picture, and its main colour for the app's name, or takes them away.
    pub(crate) fn set_custom_icon(&mut self, ctx: &egui::Context, id: &str, image: Option<egui::ColorImage>) {
        let key = format!("custom:{id}");
        match image {
            Some(image) => {
                match theme::icon_colour(&image) {
                    Some(colour) => self.picture_colours.insert(key, colour),
                    None => self.picture_colours.remove(&key),
                };
                let texture = ctx.load_texture(format!("custom-app-icon-{id}"), image, egui::TextureOptions::LINEAR);
                self.custom_icons.insert(id.to_string(), texture);
            }
            None => {
                self.picture_colours.remove(&key);
                self.custom_icons.remove(id);
            }
        }
    }

    /// Puts each custom icon on the shortcut the launcher made for its app, once, while "Update
    /// app shortcuts" is on. An app is done when it is in `shortcut_icons`; an install takes it
    /// out (it writes the shortcut again), so it is done again. Apps not installed wait.
    pub(crate) fn sync_shortcut_icons(&mut self) {
        if !self.settings.update_app_shortcuts || !shortcut_icon::SUPPORTED {
            return;
        }
        let ids: Vec<String> = self.custom_icons.keys().filter(|id| !self.shortcut_icons.contains_key(*id)).cloned().collect();
        for id in ids {
            let Some(record) = self.installed.get(&id) else { continue };
            let state = match record.shortcut.clone().filter(|_| record.by_launcher) {
                None => ShortcutIcon::NoShortcut,
                Some(shortcut) => {
                    let exe = executable_of(record);
                    match crate::custom_icons::shortcut_file(&id).and_then(|file| shortcut_icon::apply(&shortcut, file.as_deref(), exe.as_deref())) {
                        Ok(_) => ShortcutIcon::Updated,
                        Err(e) => ShortcutIcon::Failed(e),
                    }
                }
            };
            self.shortcut_icons.insert(id, state);
        }
    }

    /// Puts the app's shortcut back to its own icon.
    fn restore_shortcut(&mut self, id: &str) -> Result<(), String> {
        let Some(record) = self.installed.get(id) else { return Ok(()) };
        let Some(shortcut) = record.shortcut.clone().filter(|_| record.by_launcher) else { return Ok(()) };
        shortcut_icon::apply(&shortcut, None, executable_of(record).as_deref()).map(|_| ())
    }
}
