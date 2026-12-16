//! The pieces every Settings section is built from, as ArtCraft Launcher's Settings (MIT OR
//! Apache-2.0, see ATTRIBUTION.md): cards of rows, a row with its name and help at the left and
//! its control at the right, group headings, the cards beside the page, and the folder rows of
//! Storage.
//!
//! Accessibility: each control is named after its row's visible name (`labelled_by`, or the
//! name given to a switch or a radio group), and a row's help line is the control's description.

use egui::{RichText, Ui, vec2};

use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind};

/// A line of help under a row's name: small, in the muted ink (4.5:1).
pub(crate) fn note(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    let r = ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.muted)).wrap());
    crate::a11y::reachable(ui, &r, text);
}

/// A heading between two cards ("Release channel", "Storage locations"), read as a heading.
pub(crate) fn group_heading(ui: &mut Ui, text: &str) {
    ui.add_space(24.0);
    crate::a11y::heading(ui, text, 4);
    ui.add_space(10.0);
}

/// A card of setting rows: the card surface inside a hairline, rows divided by the table's rule.
pub(crate) fn rows_card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(egui::Margin::symmetric(19, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        body(ui);
    });
}

/// The rule under a row, across the card.
pub(crate) fn divider(ui: &Ui, y: f32) {
    let t = Tokens::get(ui.ctx());
    ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.table_divider));
}

/// One setting: its name and help at the left, the control at the right, or the control under
/// them where the card is narrow. `last` leaves out the rule under the row. The control gets the
/// id of the row's name, to be named by it.
pub(crate) fn setting_row(ui: &mut Ui, label: &str, help: &str, last: bool, control: impl FnOnce(&mut Ui, egui::Id)) {
    let width = ui.available_width();
    if width < 560.0 {
        stacked_row(ui, label, help, last, control);
        return;
    }
    let text_w = (width * 0.47).floor();
    // The control sits at the right, laid out left to right so its parts read and Tab in order.
    // Its width is known once drawn: kept, and the pass drawn again when it changes.
    let key = ui.scope_id().with(("setting-row-control", label));
    let known: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
    // A control wider than the room beside the text goes under it, as ArtCraft's rows do.
    if known > width - text_w - 8.0 {
        stacked_row(ui, label, help, last, control);
        return;
    }
    // The name and help are measured first, so the row is as tall as they need (62 at least) and
    // both sides are centred in it.
    let t = Tokens::get(ui.ctx());
    let name_h = ui.painter().layout(label.to_owned(), title_font(), t.ink_strong, text_w).size().y;
    let help_h = if help.is_empty() { 0.0 } else { ui.painter().layout(help.to_owned(), egui::FontId::proportional(12.0), t.muted, text_w).size().y + 3.0 };
    let text_h = name_h + help_h;
    let row_h = (text_h + 24.0).max(62.0);
    ui.allocate_ui_with_layout(vec2(width, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_height(row_h);
        ui.spacing_mut().item_spacing.x = 0.0;
        let id = ui
            .allocate_ui_with_layout(vec2(text_w, text_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let id = ui.add(egui::Label::new(RichText::new(label).font(title_font()).color(t.ink_strong)).wrap()).id;
                if !help.is_empty() {
                    note(ui, help);
                }
                id
            })
            .inner;
        ui.add_space((ui.available_width() - known).max(0.0));
        let drawn = ui.allocate_ui_with_layout(vec2(ui.available_width(), row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            control(ui, id);
        });
        let used = drawn.response.rect.width();
        if (used - known).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(key, used));
            ui.ctx().request_discard("a settings control changed width");
            // More than one row can change in a pass, and a pass is redrawn only so often: draw
            // again until every row has its width, so a wrong layout never stays on screen.
            ui.ctx().request_repaint();
        }
    });
    if !last {
        divider(ui, ui.cursor().top());
    }
}

/// A row's name: semibold, as a switch row's title.
fn title_font() -> egui::FontId {
    egui::FontId::new(14.0, theme::semibold())
}

/// A row with its control under its name and help.
pub(crate) fn stacked_row(ui: &mut Ui, label: &str, help: &str, last: bool, control: impl FnOnce(&mut Ui, egui::Id)) {
    ui.add_space(10.0);
    let t = Tokens::get(ui.ctx());
    let id = ui.add(egui::Label::new(RichText::new(label).font(title_font()).color(t.ink_strong)).wrap()).id;
    if !help.is_empty() {
        note(ui, help);
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| control(ui, id));
    ui.add_space(10.0);
    if !last {
        divider(ui, ui.cursor().top());
    }
}

/// A switch row with the rule under it.
pub(crate) fn switch_row(ui: &mut Ui, on: &mut bool, title: &str, help: &str, last: bool) -> egui::Response {
    let response = widgets::switch_row(ui, on, title, help);
    if !last {
        divider(ui, ui.cursor().top());
    }
    response
}

/// A dropdown in a row, drawn as the toolbar's, named by the row's name (`label`).
pub(crate) fn picker(ui: &mut Ui, salt: &str, shown: &str, width: f32, label: egui::Id, help: &str, choices: impl FnOnce(&mut Ui)) -> egui::Response {
    let r = ui
        .scope(|ui| {
            widgets::dropdown_style(ui);
            egui::ComboBox::from_id_salt(salt).selected_text(shown).width(width).show_ui(ui, choices).response.labelled_by(label)
        })
        .inner;
    // The row's help is shown under its name, a Tab stop of its own.
    let _ = help;
    r
}

/// A card beside the page: the context fill inside a hairline, with its title as a heading.
pub(crate) fn context_card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::new().fill(t.context_surface).stroke(t.hairline()).inner_margin(egui::Margin::symmetric(20, 18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        crate::a11y::heading(ui, title, 3);
        ui.add_space(10.0);
        body(ui);
    });
    ui.add_space(20.0);
}

/// One line of a card: what it is at the left, its value at the right.
pub(crate) fn fact(ui: &mut Ui, key: &str, value: &str) {
    let t = Tokens::get(ui.ctx());
    let row = ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(12.0).color(t.muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(value).size(12.0).color(t.ink)).wrap());
        });
    });
    // One Tab stop read as "Key: value" (1.3.1, 2.1.1).
    widgets::readable(ui, row.response.rect, key, &format!("{key}: {value}"));
}

/// A folder in a card: its name, then the path in the monospace face, wrapped.
pub(crate) fn folder(ui: &mut Ui, name: &str, path: &str) {
    let t = Tokens::get(ui.ctx());
    let a = ui.label(RichText::new(name).size(13.0).color(t.ink));
    let b = ui.add(egui::Label::new(RichText::new(path).monospace().size(11.0).color(t.muted)).wrap());
    widgets::readable(ui, a.rect.union(b.rect), name, &format!("{name}: {path}"));
}

/// A row of "Storage locations": its name, its folder on a plate in the monospace face, and its
/// buttons at the right (under it where narrow).
pub(crate) fn location_row(ui: &mut Ui, name: &str, path: &str, last: bool, buttons: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    let plate = egui::Frame::new().fill(t.sunken).stroke(t.hairline()).inner_margin(egui::Margin::symmetric(8, 3));
    let narrow = ui.available_width() < 560.0;
    ui.add_space(8.0);
    let text = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        let a = ui.strong(name);
        let b = plate.show(ui, |ui| ui.add(egui::Label::new(RichText::new(path).monospace().size(12.0).color(t.ink)).wrap())).response;
        widgets::readable(ui, a.rect.union(b.rect), name, &format!("{name}: {path}"));
    };
    if narrow {
        ui.vertical(|ui| text(ui));
        ui.add_space(6.0);
        ui.horizontal_wrapped(buttons);
    } else {
        ui.horizontal(|ui| {
            let room = ui.available_width();
            ui.allocate_ui_with_layout(vec2(room * 0.6, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| text(ui));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Built right to left: the last button is the one at the edge. Laid out in
                // reading order inside, so Tab goes left to right.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), buttons);
            });
        });
    }
    ui.add_space(8.0);
    if !last {
        divider(ui, ui.cursor().top());
    }
}

/// The Open button of a folder row, named for its folder.
pub(crate) fn open_button(ui: &mut Ui, folder_name: &str, enabled: bool) -> bool {
    ui.add_enabled_ui(enabled, |ui| widgets::labelled_button(ui, "Open", &format!("Open {folder_name}"), Kind::Secondary, 76.0)).inner.clicked()
}

/// The used part of a disk as a bar, read as a progress bar named `caption`.
pub(crate) fn disk_bar(ui: &mut Ui, used: f32, caption: &str) {
    let t = Tokens::get(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, t.control);
    // The bar's edge, so its whole length shows against the card (1.4.11).
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, t.muted), egui::StrokeKind::Inside);
    let mut fill = rect;
    fill.set_width(rect.width() * used.clamp(0.0, 1.0));
    ui.painter().rect_filled(fill, 0.0, t.accent);
    let label = caption.to_string();
    let value = f64::from((used.clamp(0.0, 1.0) * 100.0).round());
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::ProgressIndicator);
        node.set_label(label);
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(100.0);
        node.set_numeric_value(value);
    });
}

/// Text in the body size and the strong ink, for a total or a status at the top of a card.
pub(crate) fn strong_line(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    let r = ui.label(RichText::new(text).size(15.0).family(theme::semibold()).color(t.ink_strong));
    crate::a11y::reachable(ui, &r, text);
}
