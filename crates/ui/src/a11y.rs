//! Screen reader helpers on top of egui's AccessKit support: real headings, a live status
//! message, descriptions, a visible focus ring, and scrolling focused controls into view.

use egui::accesskit::{Live, Role};
use egui::{Response, RichText, Ui};

use crate::theme;

/// A heading the screen reader reports as one (`level` 1 for the window title, 2 for each app).
pub fn heading(ui: &mut Ui, text: &str, level: usize) -> Response {
    let (size, family) = match level {
        0 | 1 => (24.0, theme::bold()),
        2 => (theme::DIALOG_TITLE, theme::bold()),
        3 => (16.0, theme::semibold()),
        _ => (14.0, theme::semibold()),
    };
    let ink = theme::Tokens::get(ui.ctx()).ink_strong;
    let response = ui.add(egui::Label::new(RichText::new(text).size(size).family(family).color(ink)).wrap());
    reachable_heading(ui, &response, text, level);
    response
}

/// Shown text made a Tab stop (see `reachable`) that a screen reader reports as a heading.
pub fn reachable_heading(ui: &Ui, response: &Response, words: &str, level: usize) -> Response {
    let stop = reachable(ui, response, words);
    let words = words.to_string();
    ui.ctx().accesskit_node_builder(stop.id, |node| {
        set_heading(node, level);
        // A heading is named by its label; a label's words are its value.
        node.clear_value();
        node.set_label(words);
    });
    stop
}

/// Makes `node` a heading at `level`, counted from 1 as on a web page (1 for the page's name, 2 for
/// each app). AccessKit counts levels from 0, so level 1 is stored as 0: its Windows adapter adds the
/// 1 back for UI Automation, and our AT-SPI patch does the same for Orca. Passing the page's number
/// straight to `set_level` made NVDA say every heading one level too deep.
pub fn set_heading(node: &mut egui::accesskit::Node, level: usize) {
    node.set_role(Role::Heading);
    node.set_level(level.saturating_sub(1));
}

/// Makes shown text a Tab stop read as `words`. In a program, unlike a web page, a screen reader
/// reads only what has focus, so text that can't get focus can't be read at all (1.3.1, 2.1.1).
/// The label itself is hidden from the screen reader, so the words are read once.
pub fn reachable(ui: &Ui, response: &Response, words: &str) -> Response {
    said_already(ui, response);
    crate::widgets::readable(ui, response.rect, response.id, words)
}

/// A heading only a screen reader meets: a page's name at the top, so heading navigation starts
/// at level 1 (1.3.1, 2.4.6) without changing how the page looks.
pub fn page_heading(ui: &mut Ui, text: &str) {
    let (_, response) = ui.allocate_exact_size(egui::Vec2::ZERO, egui::Sense::hover());
    let label = text.to_string();
    ui.ctx().accesskit_node_builder(response.id, |node| {
        set_heading(node, 1);
        node.set_label(label);
    });
}

/// A paragraph of text that wraps to the window width (1.4.10 Reflow).
pub fn text(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    let text: egui::WidgetText = text.into();
    let words = text.text().to_string();
    let response = ui.add(egui::Label::new(text).wrap());
    reachable(ui, &response, &words);
    response
}

/// Text in the secondary colour.
pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    let colour = theme::palette(ui.ctx().theme()).text_secondary;
    let response = ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
    reachable(ui, &response, text);
    response
}

/// Error text, marked as an alert so it is read out when it appears.
pub fn error(ui: &mut Ui, text: &str) -> Response {
    let colour = theme::palette(ui.ctx().theme()).error;
    let response = ui.add(egui::Label::new(RichText::new(format!("Problem: {text}")).color(colour)).wrap());
    let label = format!("Problem: {text}");
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(Role::Alert);
        node.set_live(Live::Assertive);
        node.clear_value();
        node.set_label(label.clone());
    });
    // The alert is announced when it appears; it can also be reached with Tab afterwards.
    crate::widgets::readable(ui, response.rect, response.id, &label);
    response
}

/// The status line: a live region, so every new message is announced without moving focus
/// (4.1.3). `text` must change for a new announcement; the caller adds a counter when the same
/// message repeats.
pub fn status(ui: &mut Ui, text: &str) -> Response {
    let response = ui.add(egui::Label::new(RichText::new(text)).wrap());
    let label = text.to_string();
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(Role::Status);
        node.set_live(Live::Polite);
        node.clear_value();
        node.set_label(label);
    });
    response
}

/// Adds a description, read after the control's name ("Installed 0.1.0. Up to date.").
pub fn describe(ui: &Ui, response: &Response, description: &str) {
    if description.is_empty() {
        return;
    }
    let description = description.to_string();
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(description));
}

/// Draws a high-contrast ring around a focused control and scrolls it into view so it is never
/// hidden under the header or status bar (2.4.7, 2.4.11).
pub fn focus_ring(ui: &Ui, response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        crate::widgets::paint_focus_ring(ui, response.rect, &theme::Tokens::get(ui.ctx()));
    }
}

/// A square button in the launcher's style, with an optional description.
pub fn button(ui: &mut Ui, text: &str, description: &str) -> Response {
    let response = crate::widgets::button(ui, text, crate::widgets::Kind::Secondary, 0.0);
    describe(ui, &response, description);
    response
}

/// A link to a web page or folder, with a focus ring. Its text says where it goes.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let ink = theme::Tokens::get(ui.ctx()).accent_ink;
    let response = ui.add(egui::Link::new(RichText::new(text).underline().color(ink)));
    focus_ring(ui, &response);
    response
}

/// A progress bar the screen reader reads as "Downloading TagCraft, 45 percent".
pub fn progress(ui: &mut Ui, label: &str, fraction: f32) -> Response {
    let p = theme::palette(ui.ctx().theme());
    let response = ui.add(
        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
            .fill(p.progress)
            .desired_height(14.0)
            .corner_radius(egui::CornerRadius::same(3)),
    );
    let label = label.to_string();
    let percent = f64::from((fraction.clamp(0.0, 1.0) * 100.0).round());
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(label);
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(100.0);
        node.set_numeric_value(percent);
    });
    response
}

/// Names the container a `Ui` belongs to (a panel or dialog), so the screen reader can say which part of
/// the window focus is in.
pub fn name_container(ui: &Ui, name: &str) {
    let panel = ui
        .stack()
        .iter()
        .find(|s| s.is_panel_ui() || s.kind() == Some(egui::UiKind::Modal))
        .map_or_else(|| ui.unique_id(), |s| s.unique_id);
    let name = name.to_string();
    ui.ctx().accesskit_node_builder(panel, |node| node.set_label(name));
}

/// Makes the panel a `Ui` belongs to a landmark (the header is a banner), named `name`.
pub fn landmark(ui: &Ui, role: Role, name: &str) {
    let panel = ui.stack().iter().find(|s| s.is_panel_ui()).map_or_else(|| ui.unique_id(), |s| s.unique_id);
    let name = name.to_string();
    ui.ctx().accesskit_node_builder(panel, |node| {
        node.set_role(role);
        node.set_label(name);
    });
}

/// Hides text from the screen reader when the thing around it already says it (a table cell named
/// by its text), so it isn't read twice.
pub fn said_already(ui: &Ui, response: &Response) {
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_hidden());
}

/// Gives a control its accessible name when the visible text alone doesn't say enough.
pub fn name(ui: &Ui, response: &Response, name: &str) {
    let name = name.to_string();
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
}

/// A tab in a tab list: a button the screen reader reports as a tab, selected or not.
pub fn tab(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let t = theme::Tokens::get(ui.ctx());
    let galley = crate::widgets::button_label(ui, label);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(galley.size().x + 24.0, theme::control_h(ui)), egui::Sense::click());
    let (fill, ink) = match (selected, response.hovered()) {
        (true, _) => (t.segment_selected, t.ink_strong),
        (false, true) => (t.hover, t.ink_strong),
        (false, false) => (t.sunken, t.muted),
    };
    ui.painter().rect(rect, 0.0, fill, t.hairline(), egui::StrokeKind::Inside);
    if selected {
        ui.painter().rect_filled(rect.with_min_y(rect.bottom() - 2.0).shrink2(egui::vec2(1.0, 0.0)), 0.0, t.accent);
    }
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, ink);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let label = label.to_string();
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(Role::Tab);
        node.set_label(label);
        node.set_selected(selected);
    });
    focus_ring(ui, &response);
    response
}

/// A button that stays pressed while `on` (Pin, Hidden apps): reported as a toggle button.
pub fn toggle_button(ui: &mut Ui, label: &str, on: bool, description: &str) -> Response {
    let kind = if on { crate::widgets::Kind::TableUpdate } else { crate::widgets::Kind::Secondary };
    let response = crate::widgets::button(ui, label, kind, 0.0);
    if on {
        ui.painter().rect_stroke(response.rect, 0.0, egui::Stroke::new(1.0, theme::Tokens::get(ui.ctx()).accent), egui::StrokeKind::Inside);
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_toggled(if on { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
    });
    describe(ui, &response, description);
    focus_ring(ui, &response);
    response
}

/// The main action of an app (Install, Update, Open): drawn stronger than the others.
pub fn primary_button(ui: &mut Ui, text: &str, description: &str) -> Response {
    let response = crate::widgets::button(ui, text, crate::widgets::Kind::Consent, 0.0);
    describe(ui, &response, description);
    response
}

/// An item in a menu.
pub fn menu_item(ui: &mut Ui, label: &str) -> Response {
    crate::widgets::menu_item(ui, label, false)
}

/// Gives the container a `Ui` draws into a role and name (a menu, a dialog section).
pub fn region(ui: &Ui, role: Role, name: &str) {
    let name = name.to_string();
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_role(role);
        node.set_label(name);
    });
}

/// Text cut to `lines` lines on screen; the screen reader still gets all of it.
pub fn text_lines(ui: &mut Ui, text: &str, lines: usize) -> Response {
    let mut job = egui::text::LayoutJob::simple(
        text.to_string(),
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
        ui.available_width(),
    );
    job.wrap.max_rows = lines;
    let response = ui.add(egui::Label::new(job));
    reachable(ui, &response, text);
    response
}

/// A labelled choice from a short list (radio buttons in a group), reported as a radio group.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, label: &str, value: &mut T, options: &[(T, &str)]) -> bool {
    let before = *value;
    ui.label(RichText::new(label).strong());
    ui.scope_builder(egui::UiBuilder::new().accessibility_role(Role::RadioGroup).accessibility_label(label), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (option, text) in options {
                let r = ui.radio_value(value, *option, *text);
                focus_ring(ui, &r);
            }
        });
    });
    *value != before
}

/// A checkbox with a line of explanation under it.
pub fn setting_toggle(ui: &mut Ui, label: &str, value: &mut bool, help: &str) -> bool {
    // The help under it is its own Tab stop, not read with the checkbox.
    let r = ui.checkbox(value, label);
    focus_ring(ui, &r);
    if !help.is_empty() {
        secondary(ui, help);
    }
    ui.add_space(4.0);
    r.changed()
}
