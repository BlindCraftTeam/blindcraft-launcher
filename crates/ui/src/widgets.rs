//! Building blocks in ArtCraft Launcher's style (its `widgets.rs`, `buttons.rs` and `bar.rs`, MIT
//! OR Apache-2.0, see ATTRIBUTION.md): small upper-case labels, square buttons, joined tab cells,
//! icon squares, the pin, the "…" menu, footer logo links and two-colour app names.
//!
//! Every control gives screen readers its full name, role and state: an icon-only button is named
//! for what it does and which app it is for ("Pin ScanCraft to top"), and a short visible label
//! ("Open") is the start of a longer accessible name ("Open ScanCraft") (2.5.3, 4.1.2). Upper-case
//! text is drawn upper case but read as written. Every control draws the focus ring (2.4.7).

use std::sync::Arc;

use egui::{Color32, CornerRadius, Galley, Rect, Response, Sense, Stroke, Ui, vec2};

use crate::theme::{self, Tokens};

/// `text` laid out upper case in `family`, `spacing` points between letters.
pub fn caps(ui: &Ui, text: &str, size: f32, family: egui::FontFamily, spacing: f32, color: Color32) -> Arc<Galley> {
    let format = egui::TextFormat { font_id: egui::FontId::new(size, family), color, extra_letter_spacing: spacing, ..Default::default() };
    ui.painter().layout_job(egui::text::LayoutJob::single_section(text.to_uppercase(), format))
}

/// A small upper-case, widely spaced label (ArtCraft's `.hud-label`).
pub fn hud_galley(ui: &Ui, text: &str, color: Color32) -> Arc<Galley> {
    caps(ui, text, theme::HUD_SIZE, theme::semibold(), theme::HUD_SPACING, color)
}

fn paint_left(ui: &Ui, rect: Rect, galley: Arc<Galley>, color: Color32) {
    let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley_with_override_text_color(pos, galley, color);
}

fn paint_centred(ui: &Ui, rect: Rect, galley: Arc<Galley>, color: Color32) {
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, color);
}

/// An upper-case label.
pub fn hud(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley = hud_galley(ui, text, color);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
    paint_left(ui, rect, galley, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// "01 / Features": a section eyebrow.
pub fn eyebrow(ui: &mut Ui, index: &str, label: &str) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let r = hud(ui, &format!("{index} / {label}"), t.muted);
        // Read as a heading, so a screen reader can jump between the sections.
        let name = label.to_string();
        ui.ctx().accesskit_node_builder(r.id, |node| {
            node.set_role(egui::accesskit::Role::Heading);
            node.set_level(3);
            node.set_label(name);
        });
    });
}

/// A vertical hairline `height` tall.
pub fn rule(ui: &mut Ui, height: f32) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), t.hairline());
}

/// The house focus ring: 2 px, outside the control, square. Drawn on a sublayer just above the
/// control's, so a neighbour drawn later can't cover it. A control that gains focus scrolls into
/// view, so it is never hidden under the header or the footer (2.4.7, 2.4.11).
pub fn paint_focus(ui: &Ui, resp: &Response, t: &Tokens) {
    if resp.gained_focus() {
        resp.scroll_to_me(None);
    }
    if resp.has_focus() {
        paint_focus_ring(ui, resp.rect, t);
    }
}

/// [`paint_focus`] round `rect`.
/// A short piece of text a keyboard can reach: a Tab stop over `rect`, read as `words` ("Version:
/// 1.2"), for facts shown in boxes or rows. In a program, unlike a web page, a screen reader
/// only reads what gets focus (1.3.1, 2.1.1).
pub fn readable(ui: &Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, words: &str) -> Response {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(rect, ui.scope_id().with(("readable", salt)), Sense::FOCUSABLE);
    let words = words.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &words));
    paint_focus(ui, &resp, &t);
    resp
}

/// Whether a row of a long list at `rect` is built this frame. Every row takes its room, so the
/// list scrolls through all of them, but only rows on screen or near it are built, with the row
/// that has focus and the rows next to it, so Tab moves on through the whole list (the page
/// scrolls with focus). `wanted` builds a row that focus is about to go to. A screen reader's
/// tree stays small, so typing in a search stays quick: on Linux each item is a D-Bus object.
pub fn row_needed(ui: &Ui, rect: Rect, wanted: bool) -> bool {
    if wanted {
        return true;
    }
    let clip = ui.clip_rect();
    let margin = rect.height() * 4.0 + 200.0;
    if rect.max.y >= clip.min.y - margin && rect.min.y <= clip.max.y + margin {
        return true;
    }
    let ctx = ui.ctx();
    let reach = rect.height() * 1.5;
    ctx.memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|r| r.rect.center().y >= rect.min.y - reach && r.rect.center().y <= rect.max.y + reach)
}

/// Whether focus is to go to one of an item's controls (`FocusTarget::Named` "kind:item").
pub fn focus_wanted(focus: Option<&crate::app::FocusTarget>, item: &str) -> bool {
    matches!(focus, Some(crate::app::FocusTarget::Named(n)) if n.split_once(':').is_some_and(|(_, k)| k.eq_ignore_ascii_case(item)))
}

pub fn paint_focus_ring(ui: &Ui, rect: Rect, t: &Tokens) {
    let parent = ui.layer_id();
    let ring = egui::LayerId::new(parent.order, parent.id.with("focus-ring"));
    ui.ctx().set_sublayer(parent, ring);
    ui.painter()
        .clone()
        .with_layer_id(ring)
        .rect_stroke(rect.expand(1.0), CornerRadius::ZERO, Stroke::new(theme::FOCUS_WIDTH, t.focus), egui::StrokeKind::Outside);
}

/// Which button look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A button in a table row: white with a light border.
    TableAction,
    /// An update in a table row: a pale blue fill.
    TableUpdate,
    /// The one blue action of a prompt (Install in the confirm dialog).
    Consent,
    /// The raised control surface.
    Primary,
    /// A toolbar control beside icon squares: the hairline border.
    Toolbar,
    /// The card surface with a neutral border.
    Secondary,
    /// A destructive action in red.
    Danger,
}

/// A button's label, laid out.
pub fn button_label(ui: &Ui, text: &str) -> Arc<Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::new(theme::BUTTON_SIZE, theme::semibold()), Tokens::get(ui.ctx()).ink)
}

/// A button's natural width: 16 px of padding each side, at least `minimum`.
pub fn button_width(ui: &Ui, text: &str, minimum: f32) -> f32 {
    (button_label(ui, text).size().x + 32.0).max(minimum)
}

/// A square button showing `text`, read out as `label`, at least `width` wide.
pub fn labelled_button(ui: &mut Ui, text: &str, label: &str, kind: Kind, width: f32) -> Response {
    let h = theme::control_h(ui).max(ui.spacing().interact_size.y);
    sized_button(ui, text, label, kind, vec2(width, h))
}

/// A square button showing and read out as `text`.
pub fn button(ui: &mut Ui, text: &str, kind: Kind, width: f32) -> Response {
    labelled_button(ui, text, text, kind, width)
}

/// A square button at a fixed size.
pub fn sized_button(ui: &mut Ui, text: &str, label: &str, kind: Kind, minimum: egui::Vec2) -> Response {
    let t = Tokens::get(ui.ctx());
    let galley = button_label(ui, text);
    let size = vec2((galley.size().x + 32.0).max(minimum.x), minimum.y);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let hovered = resp.hovered() && enabled;
    let pressed = enabled && resp.is_pointer_button_down_on();
    let (fill, border, color) = match kind {
        Kind::Danger if hovered || pressed => (t.danger_hover, t.danger_border, t.bad),
        Kind::Danger => (t.surface, t.line_strong, t.bad),
        _ if pressed => (t.pressed, t.accent, t.ink),
        _ if hovered => (t.hover, t.hover_border, t.ink),
        Kind::Consent => (t.consent_action, t.consent_action, t.on_accent),
        Kind::TableAction => (t.table_action, t.table_action_border, t.ink),
        Kind::TableUpdate => (t.table_update, t.table_update_border, t.ink),
        Kind::Primary => (t.control, t.line_strong, t.ink),
        Kind::Toolbar => (t.control, t.line, t.ink),
        Kind::Secondary => (t.surface, t.line_strong, t.ink),
    };
    ui.painter().rect(rect, CornerRadius::ZERO, fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    paint_centred(ui, rect, galley, color);
    paint_focus(ui, &resp, &t);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Lays out `add` left to right against the right edge of the space left in the row. Unlike
/// `Layout::right_to_left`, the controls are created in reading order, so Tab and the screen
/// reader meet them in the order they are seen (2.4.3, 1.3.2). The row's width is measured the
/// frame before, so the first frame may sit one frame to the left.
pub fn right_aligned<R>(ui: &mut Ui, id_salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let key = right_aligned_key(id_salt);
    let width = ui.ctx().data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
    let avail = ui.available_rect_before_wrap();
    let left = (avail.right() - width).max(avail.left());
    let rect = Rect::from_min_max(egui::pos2(left, avail.top()), avail.right_bottom());
    let inner = ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)), add);
    let used = inner.response.rect.width();
    if (used - width).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(key, used));
        ui.ctx().request_repaint();
    }
    inner.inner
}

/// Where [`right_aligned`] keeps a row's width: by its salt alone, so the same row has the same
/// width wherever it is drawn (beside the left-hand controls, or on a row of its own).
fn right_aligned_key(id_salt: &str) -> egui::Id {
    egui::Id::unique(("right-aligned", id_salt))
}

/// Whether the [`right_aligned`] row `id_salt` no longer fits in what's left of this row, so it
/// should go on a row of its own: at large text sizes nothing is pushed off the window (1.4.4).
pub fn right_group_wraps(ui: &Ui, id_salt: &str) -> bool {
    let width = ui.ctx().data(|d| d.get_temp::<f32>(right_aligned_key(id_salt))).unwrap_or(0.0);
    ui.available_width() < width + 12.0
}

/// Shows `add` at least `min_width` wide: when the room is narrower (a narrow window or large
/// text), it scrolls sideways instead of being cut off, as data tables do (1.4.4, 1.4.10). Focus
/// moving to a control scrolls it into view.
pub fn wide<R>(ui: &mut Ui, id_salt: &str, min_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    if ui.available_width() + 0.5 >= min_width {
        return add(ui);
    }
    let out = egui::ScrollArea::horizontal().id_salt(id_salt).auto_shrink([false, true]).show(ui, |ui| {
        ui.set_width(min_width);
        add(ui)
    });
    // The sideways area scrolls a newly focused control into view across, but takes the request,
    // so the page around it would never scroll down to it: ask the page too (2.4.3, 2.4.7).
    let key = egui::Id::unique(("wide-focus", id_salt));
    let focused = ui.memory(|m| m.focused());
    let last = ui.ctx().data(|d| d.get_temp::<Option<egui::Id>>(key)).flatten();
    if focused != last {
        ui.ctx().data_mut(|d| d.insert_temp(key, focused));
        if let Some(id) = focused
            && let Some(r) = ui.ctx().read_response(id)
            // The table spans the page's width, so a control level with it is in it (it may be
            // past either side until the sideways area has scrolled).
            // (The area's own rect has no height here; its content's height is the table's.)
            && (out.inner_rect.top()..=out.inner_rect.top() + out.content_size.y).contains(&r.rect.center().y)
        {
            ui.scroll_to_rect(r.rect, None);
        }
    }
    out.inner
}

/// Shows `area` (a vertical scroll area) and makes it something a keyboard user can scroll
/// (2.1.1): after its contents it is a Tab stop named `label`, and while it has focus the arrow
/// keys scroll a line, Page Up and Page Down a page, and Home and End go to the top and bottom.
pub fn keyboard_scroll<R>(ui: &mut Ui, area: egui::ScrollArea, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let key = ui.make_persistent_id(("keyboard-scroll", label));
    let area = match ui.ctx().data_mut(|d| d.remove_temp::<f32>(key.with("to"))) {
        Some(offset) => area.vertical_scroll_offset(offset),
        None => area,
    };
    let out = area.show(ui, add);
    let viewport = out.inner_rect;
    let max = (out.content_size.y - viewport.height()).max(0.0);
    // Only worth a Tab stop when there is something to scroll.
    if max > 1.0 {
        let resp = ui.interact(viewport, key.with("focus"), Sense::FOCUSABLE);
        let name = format!("{label}, scroll with the arrow keys");
        ui.ctx().accesskit_node_builder(resp.id, |node| {
            node.set_role(egui::accesskit::Role::ScrollView);
            node.set_label(name);
        });
        if resp.has_focus() {
            crate::keys::claim_arrows(ui, resp.id);
            let line = 40.0;
            let page = (viewport.height() * 0.9).max(line);
            let now = out.state.clamped_offset().y;
            let to = ui.input_mut(|i| {
                use egui::{Key, Modifiers};
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    Some(now + line)
                } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    Some(now - line)
                } else if i.consume_key(Modifiers::NONE, Key::PageDown) || i.consume_key(Modifiers::NONE, Key::Space) {
                    Some(now + page)
                } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                    Some(now - page)
                } else if i.consume_key(Modifiers::NONE, Key::Home) {
                    Some(0.0)
                } else if i.consume_key(Modifiers::NONE, Key::End) {
                    Some(max)
                } else {
                    None
                }
            });
            if let Some(to) = to {
                ui.ctx().data_mut(|d| d.insert_temp(key.with("to"), to.clamp(0.0, max)));
                ui.ctx().request_repaint();
            }
            let t = Tokens::get(ui.ctx());
            paint_focus_ring(ui, viewport.shrink(2.0), &t);
        }
    }
    out.inner
}

/// One option in a [`cells`] row.
pub struct Cell<'a> {
    pub label: &'a str,
    pub tip: &'a str,
    /// A count after the label.
    pub count: Option<usize>,
}

/// Mutually exclusive options in a row of joined hairline cells, the chosen one white with a blue
/// rule under it: ArtCraft's page and section tabs. Each is read as a tab, selected or not. The
/// row is one Tab stop, on the chosen tab; the arrow keys, Home and End choose another
/// ([`crate::keys::Roving`]). `height` 0 uses the control height. Returns whether the choice changed.
pub fn cells<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, Cell<'_>)], height: f32) -> bool {
    cells_as(ui, value, options, height, egui::accesskit::Role::Tab)
}

/// [`cells`] as a choice in Settings: a radio group named `label` (with `help` as its
/// description), each cell a radio button, checked or not. Looks the same as ArtCraft's
/// segmented control.
pub fn choice_cells<T: PartialEq + Copy>(ui: &mut Ui, label: &str, help: &str, value: &mut T, options: &[(T, Cell<'_>)]) -> bool {
    let inner = ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::RadioGroup).accessibility_label(label), |ui| {
        ui.horizontal(|ui| cells_as(ui, value, options, 0.0, egui::accesskit::Role::RadioButton)).inner
    });
    // The help is shown under the row's name as its own Tab stop, not read with the choice.
    let _ = help;
    inner.inner
}

fn cells_as<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, Cell<'_>)], height: f32, role: egui::accesskit::Role) -> bool {
    let t = Tokens::get(ui.ctx());
    let height = if height > 0.0 { height } else { theme::control_h(ui) };
    let mut changed = false;
    let mut rects = Vec::with_capacity(options.len());
    let current = options.iter().position(|(opt, _)| *opt == *value).unwrap_or(0);
    let group = crate::keys::Roving::new(ui.scope_id().with("cells-group"), options.len(), current);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (index, (opt, cell)) in options.iter().enumerate() {
            let on = *value == *opt;
            let label = button_label(ui, cell.label);
            let count = cell.count.map(|n| hud_galley(ui, &n.to_string(), t.muted));
            let content = label.size().x + count.as_ref().map_or(0.0, |g| g.size().x + 8.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(content + 24.0, height), group.sense(ui, index));
            if let Some(target) = group.item(ui, index, &resp) {
                *value = options[target].0;
                changed = true;
            }
            let (fill, ink) = match (on, resp.hovered()) {
                (true, _) => (t.segment_selected, t.ink_strong),
                (false, true) => (t.hover, t.ink_strong),
                (false, false) => (t.sunken, t.muted),
            };
            ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
            if on {
                ui.painter().rect_filled(rect.with_min_y(rect.bottom() - 2.0).shrink2(vec2(1.0, 0.0)), CornerRadius::ZERO, t.accent);
            }
            let text_rect = Rect::from_center_size(rect.center(), vec2(content, rect.height()));
            let label_w = label.size().x;
            paint_left(ui, text_rect, label, ink);
            if let Some(g) = count {
                paint_left(ui, text_rect.with_min_x(text_rect.left() + label_w + 8.0), g, t.muted);
            }
            paint_focus(ui, &resp, &t);
            let name = match cell.count {
                Some(n) => format!("{} {n}", cell.label),
                None => cell.label.to_string(),
            };
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &name));
            ui.ctx().accesskit_node_builder(resp.id, |node| {
                node.set_role(role);
                if role == egui::accesskit::Role::RadioButton {
                    node.clear_selected();
                    node.set_toggled(if on { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
                } else {
                    // A tab is selected, not checked (egui's `selected` becomes "toggled").
                    node.clear_toggled();
                    node.set_selected(on);
                }
            });
            let resp = if cell.tip.is_empty() { resp } else { resp.on_hover_text(cell.tip) };
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && *value != *opt {
                *value = *opt;
                changed = true;
            }
            rects.push(rect);
        }
    });
    if let (Some(first), Some(last)) = (rects.first(), rects.last()) {
        let p = ui.painter();
        p.rect_stroke(first.union(*last), CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
        for r in rects.iter().skip(1) {
            p.vline(r.left(), first.top()..=first.bottom(), t.hairline());
        }
    }
    changed
}

/// Symbols drawn with the painter, so no font needs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Pause,
    Play,
    Close,
    Pin,
    PinFilled,
}

/// Paints `glyph` centred in `rect`.
pub fn paint_glyph(p: &egui::Painter, rect: Rect, glyph: Glyph, color: Color32) {
    let m = rect.center();
    match glyph {
        Glyph::Pause => {
            for dx in [-3.0, 3.0] {
                p.rect_filled(Rect::from_center_size(m + vec2(dx, 0.0), vec2(2.5, 10.0)), CornerRadius::ZERO, color);
            }
        }
        Glyph::Play => {
            p.add(egui::Shape::convex_polygon(vec![m + vec2(-3.5, -5.5), m + vec2(5.0, 0.0), m + vec2(-3.5, 5.5)], color, Stroke::NONE));
        }
        Glyph::Close => {
            let s = 4.5;
            p.line_segment([m + vec2(-s, -s), m + vec2(s, s)], Stroke::new(1.5, color));
            p.line_segment([m + vec2(-s, s), m + vec2(s, -s)], Stroke::new(1.5, color));
        }
        Glyph::Pin | Glyph::PinFilled => {
            // Tabler's MIT-licensed pin, at its 24-unit geometry scaled to 16 px.
            let scale = 16.0 / 24.0;
            let point = |x: f32, y: f32| m + vec2(x - 12.0, y - 12.0) * scale;
            let stroke = Stroke::new(2.0 * scale, color);
            let head = vec![
                point(15.0, 4.5),
                point(11.0, 8.5),
                point(7.0, 10.0),
                point(5.5, 11.5),
                point(12.5, 18.5),
                point(14.0, 17.0),
                point(15.5, 13.0),
                point(19.5, 9.0),
            ];
            if glyph == Glyph::PinFilled {
                // Pinned is shown by shape, not only colour: the head is solid.
                p.add(egui::Shape::convex_polygon(vec![head[0], head[1], head[6], head[7]], color, Stroke::NONE));
                p.add(egui::Shape::convex_polygon(head[1..7].to_vec(), color, Stroke::NONE));
            }
            for path in [head, vec![point(9.0, 15.0), point(4.5, 19.5)], vec![point(14.5, 4.0), point(20.0, 9.5)]] {
                for &c in &path {
                    p.circle_filled(c, stroke.width / 2.0, color);
                }
                p.add(egui::Shape::line(path, stroke));
            }
        }
    }
}

/// What an icon square shows.
pub enum Mark<'a> {
    /// An icon from `assets/ui-icons` by name.
    Named(&'a str),
    /// A painter-drawn symbol.
    Drawn(Glyph),
}

/// How an icon square is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The raised control fill.
    Raised,
    /// The open page or panel: white with the blue rule.
    Selected,
}

/// One icon square, `size` on each side, with a 16 px mark. While `busy` it shows a spinner and
/// takes no clicks. The caller names it with [`name_button`].
pub fn square(ui: &mut Ui, mark: Mark<'_>, tone: Tone, busy: bool, size: f32) -> Response {
    let t = Tokens::get(ui.ctx());
    // Still focusable while busy, so focus isn't lost when it starts working (2.4.3); the caller
    // ignores clicks then, and names it unavailable.
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(size), Sense::click());
    let hovered = resp.hovered() && !busy;
    let (fill, ink) = match (tone, hovered) {
        (Tone::Raised, true) => (t.hover, t.ink_strong),
        (Tone::Raised, false) => (t.control, t.muted),
        (Tone::Selected, _) => (t.segment_selected, t.ink_strong),
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, fill);
    p.rect_stroke(rect, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
    if tone == Tone::Selected {
        p.rect_filled(rect.with_min_y(rect.bottom() - 2.0).shrink2(vec2(1.0, 0.0)), CornerRadius::ZERO, t.accent);
    }
    let middle = Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
    if busy {
        egui::Spinner::new().size(16.0).color(t.muted).paint_at(ui, middle);
    } else {
        match mark {
            Mark::Named(name) => {
                if let Some(icon) = crate::icons::glyph(name) {
                    egui::Image::new(icon).tint(ink).paint_at(ui, middle);
                }
            }
            Mark::Drawn(glyph) => paint_glyph(p, rect, glyph, ink),
        }
    }
    paint_focus(ui, &resp, &t);
    if busy { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
}

/// Names an icon-only button for screen readers and gives it the same hover text.
pub fn name_button(ui: &Ui, resp: Response, name: &str) -> Response {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    resp.on_hover_text(name)
}

/// A toolbar icon square, read out as `name`.
pub fn icon_button(ui: &mut Ui, glyph: &str, name: &str) -> Response {
    let size = toolbar_h(ui);
    let resp = square(ui, Mark::Named(glyph), Tone::Raised, false, size);
    name_button(ui, resp, name)
}

/// The height of every toolbar control.
pub fn toolbar_h(ui: &Ui) -> f32 {
    theme::sized(ui, 36.0)
}

/// The refresh square: a spinner while `busy`.
pub fn refresh_button(ui: &mut Ui, name: &str, busy: bool) -> Response {
    let size = toolbar_h(ui);
    let resp = square(ui, Mark::Named("refresh-cw"), Tone::Raised, busy, size);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !busy && ui.is_enabled(), name));
    resp.on_hover_text(name)
}

/// The View menu button: a square with the current view's icon that opens a menu of every view
/// (there are more than two, so a toggle doesn't fit). Read as "View: Medium cards", a button
/// with a menu, expanded or not. Enter or Space opens it with focus on the chosen view; the arrow
/// keys move through the views, each read as a radio item, checked or not; Enter chooses one;
/// Escape closes it. Focus goes back to the button either way. Returns the view chosen.
pub fn view_menu<T: Copy + PartialEq>(ui: &mut Ui, glyph: &str, current: T, choices: &[(T, &str)]) -> Option<T> {
    let t = Tokens::get(ui.ctx());
    let size = toolbar_h(ui);
    let resp = square(ui, Mark::Named(glyph), Tone::Raised, false, size);
    let current_label = choices.iter().find(|(v, _)| *v == current).map_or("", |(_, l)| *l);
    let popup_id = egui::Popup::default_response_id(&resp);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let name = format!("View: {current_label}");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &name));
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(open);
    });
    let resp = resp.on_hover_text(name.as_str());
    let just_opened_key = resp.id.with("view-menu-was-open");
    let was_open = ui.ctx().data(|d| d.get_temp::<bool>(just_opened_key)).unwrap_or(false);
    let mut chosen = None;
    let mut close = false;
    egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_END).width(200.0).show(|ui| {
        ui.set_min_width(ui.available_width());
        crate::a11y::region(ui, egui::accesskit::Role::Menu, "View");
        for (value, label) in choices {
            let on = *value == current;
            let shown = if on { format!("✓  {label}") } else { format!("    {label}") };
            let item = menu_item(ui, &shown, false);
            let label = label.to_string();
            ui.ctx().accesskit_node_builder(item.id, |node| {
                node.set_role(egui::accesskit::Role::MenuItemRadio);
                node.set_label(label);
                node.set_toggled(if on { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
            });
            // Focus starts on the chosen view when the menu opens.
            if on && !was_open {
                item.request_focus();
            }
            if item.clicked() {
                chosen = Some(*value);
                close = true;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
    });
    let open_now = egui::Popup::is_id_open(ui.ctx(), popup_id);
    if close {
        egui::Popup::close_id(ui.ctx(), popup_id);
    }
    if (close || (was_open && !open_now)) && !resp.has_focus() {
        resp.request_focus();
    }
    ui.ctx().data_mut(|d| d.insert_temp(just_opened_key, open_now && !close));
    paint_focus(ui, &resp, &t);
    chosen
}

/// Makes the dropdowns drawn in `ui` toolbar controls: the sunken fill, the hairline and the
/// toolbar height. Call it inside a `ui.scope`.
pub fn dropdown_style(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let h = toolbar_h(ui);
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.weak_bg_fill = t.sunken;
    widgets.inactive.bg_fill = t.sunken;
    (widgets.inactive.bg_stroke, widgets.hovered.bg_stroke, widgets.open.bg_stroke) = (t.hairline(), t.hairline(), t.hairline());
    ui.spacing_mut().interact_size.y = h;
}

/// The key that tells [`option`] the list just opened, so it focuses the chosen item.
fn dropdown_focus_key() -> egui::Id {
    egui::Id::unique("dropdown-focus-chosen")
}

/// A dropdown (egui's `ComboBox`, set up by `combo`) with the keys screen reader users expect:
/// Enter, Space or Alt+Down arrow opens the list on its chosen item; Escape, Alt+Up arrow or
/// choosing an item closes it, and focus goes back to the dropdown, not to the top of the window.
/// Its items are drawn with [`option`].
pub fn dropdown<R>(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    combo: impl FnOnce(egui::ComboBox) -> egui::ComboBox,
    contents: impl FnOnce(&mut Ui) -> R,
) -> Response {
    // The ids egui's ComboBox gives its button and its list.
    let id = ui.make_persistent_id(egui::IdSalt::new(&salt));
    let popup_id = id.with("popup");
    let ctx = ui.ctx().clone();
    let was_open = was_open(&ctx, popup_id);
    if egui::Popup::is_id_open(&ctx, popup_id) {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp)) {
            egui::Popup::close_id(&ctx, popup_id);
        }
    } else if ctx.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)) {
        egui::Popup::open_id(&ctx, popup_id);
    }
    let response = combo(egui::ComboBox::from_id_salt(salt))
        .show_ui(ui, |ui| {
            // The first pass of an open list: its chosen item takes focus.
            ui.ctx().data_mut(|d| d.insert_temp(dropdown_focus_key(), !was_open));
            let r = contents(ui);
            ui.ctx().data_mut(|d| d.remove_temp::<bool>(dropdown_focus_key()));
            r
        })
        .response;
    debug_assert_eq!(response.id, id, "dropdown: egui's ComboBox id changed");
    focus_back_on_close(&ctx, popup_id, was_open, &response);
    response
}

/// An outlined pin square: a solid head and blue outline while pinned (shape, not only colour).
pub fn pin_button(ui: &mut Ui, pinned: bool, name: &str, size: f32) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    if hovered {
        p.rect_filled(rect, CornerRadius::ZERO, t.invert_bg);
    } else {
        p.rect_filled(rect, CornerRadius::ZERO, t.table_action);
        let border = if pinned { Stroke::new(1.0, t.accent) } else { Stroke::new(1.0, t.table_action_border) };
        p.rect_stroke(rect, CornerRadius::ZERO, border, egui::StrokeKind::Inside);
    }
    let c = if hovered {
        t.invert_fg
    } else if pinned {
        t.accent_ink
    } else {
        t.muted
    };
    paint_glyph(p, rect, if pinned { Glyph::PinFilled } else { Glyph::Pin }, c);
    paint_focus(ui, &resp, &t);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, pinned, name));
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_toggled(if pinned { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False });
    });
    resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An app menu's width, row height, text inset and the room above and below its rows.
const MENU_W: f32 = 250.0;
const MENU_ROW_H: f32 = 38.0;
const MENU_TEXT_X: f32 = 20.0;
const MENU_PAD_Y: f32 = 8.0;

/// One choice in a drop-down list: read as a list option, selected when it is the current one,
/// so a screen reader says which choice is in use (4.1.2; Section 508 502.3.1), with the focus
/// ring (2.4.7). Picks `value` when clicked, like `Ui::selectable_value`.
pub fn option<V: PartialEq + Clone>(ui: &mut Ui, current: &mut V, value: V, text: impl Into<egui::WidgetText>) -> Response {
    let selected = *current == value;
    let response = ui.selectable_value(current, value, text);
    // A dropdown's list opens on its chosen item.
    if selected && ui.ctx().data_mut(|d| d.remove_temp::<bool>(dropdown_focus_key())).unwrap_or(false) {
        response.request_focus();
        response.scroll_to_me(None);
    }
    // Choosing closes the list, with Enter or Space as with a click (egui closes it only on a
    // click); [`dropdown`] then puts focus back on the dropdown.
    if response.clicked() {
        ui.close();
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::ListBoxOption);
        node.clear_toggled();
        node.set_selected(selected);
    });
    crate::a11y::focus_ring(ui, &response);
    response
}

/// The rule between groups in an app menu.
pub fn menu_separator(ui: &mut Ui) {
    ui.add(egui::Separator::default().horizontal().spacing(2.0 * MENU_PAD_Y));
}

/// A row in an app menu, read as a menu item; `danger` draws it red.
pub fn menu_item(ui: &mut Ui, label: &str, danger: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let text = egui::RichText::new(label).size(theme::BODY_SIZE).color(if danger { t.bad } else { t.ink });
    let resp = ui.add(egui::Button::new(text).frame_when_inactive(false).min_size(vec2(ui.available_width(), ui.spacing().interact_size.y)));
    ui.ctx().accesskit_node_builder(resp.id, |node| node.set_role(egui::accesskit::Role::MenuItem));
    paint_focus(ui, &resp, &t);
    resp
}

/// A white table-action square with a named icon.
fn square_outline(ui: &mut Ui, glyph: &str, size: f32, t: &Tokens) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let (fill, border, ink) = if resp.hovered() { (t.hover, t.hover_border, t.ink_strong) } else { (t.table_action, t.table_action_border, t.muted) };
    ui.painter().rect(rect, CornerRadius::ZERO, fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    if let Some(icon) = crate::icons::glyph(glyph) {
        egui::Image::new(icon).tint(ink).paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    }
    paint_focus(ui, &resp, t);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The "…" square that opens an app's menu, read out as "More actions for {app}".
pub fn menu_square(ui: &mut Ui, app_name: &str, size: f32) -> Response {
    let t = Tokens::get(ui.ctx());
    let resp = square_outline(ui, "ellipsis", size, &t);
    let name = format!("More actions for {app_name}");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(open);
    });
    resp.on_hover_text(name)
}

/// [`menu_popup`] with its own popup id, so the caller can tell whether it is open.
/// When the menu closes, focus goes back to `button` (not to the top of the window).
pub fn menu_popup_id<R>(button: &Response, id: egui::Id, add_contents: impl FnOnce(&mut Ui) -> R) {
    let was_open = was_open(&button.ctx, id);
    menu_popup_with(egui::Popup::menu(button).id(id), button, add_contents);
    focus_back_on_close(&button.ctx, id, was_open, button);
}

/// Whether popup `id` was open at the end of the last frame (kept by [`focus_back_on_close`]).
fn was_open(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id.with("popup-was-open"))).unwrap_or(false)
}

/// After drawing popup `id` (a menu or a dropdown's list): if it just closed, focus goes back to
/// `button`, the control that opened it, unless a click outside it closed it (the click's target
/// keeps focus) or something else already took focus.
fn focus_back_on_close(ctx: &egui::Context, id: egui::Id, was_open: bool, button: &Response) {
    let open_now = egui::Popup::is_id_open(ctx, id);
    if was_open && !open_now {
        let list = ctx.memory(|m| m.area_rect(id));
        let outside = |p: egui::Pos2| !button.rect.contains(p) && list.is_none_or(|r| !r.contains(p));
        let clicked_outside = ctx.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(outside));
        let focus_elsewhere = ctx.memory(|m| m.focused()).is_some_and(|f| f != button.id && ctx.read_response(f).is_some_and(|r| r.layer_id.id != id));
        if !clicked_outside && !focus_elsewhere && !button.has_focus() {
            button.request_focus();
        }
    }
    ctx.data_mut(|d| d.insert_temp(id.with("popup-was-open"), open_now));
}

fn menu_popup_with<R>(popup: egui::Popup<'_>, button: &Response, add_contents: impl FnOnce(&mut Ui) -> R) {
    let ctx = &button.ctx;
    let t = Tokens::get(ctx);
    let frame = egui::Frame::popup(&ctx.global_style())
        .fill(t.popover)
        .stroke(Stroke::new(1.0, t.line_strong))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(egui::Margin::symmetric(0, MENU_PAD_Y as i8));
    popup.align(egui::RectAlign::BOTTOM_END).gap(4.0).frame(frame).show(|ui| {
        ui.set_min_width(MENU_W.min((ui.ctx().content_rect().width() - 16.0).max(1.0)));
        crate::a11y::region(ui, egui::accesskit::Role::Menu, "Actions");
        let row = theme::row_h(ui, MENU_ROW_H);
        let s = ui.style_mut();
        s.spacing.interact_size.y = row;
        s.spacing.item_spacing.y = 0.0;
        s.spacing.button_padding = vec2(MENU_TEXT_X, 0.0);
        for w in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active] {
            w.corner_radius = CornerRadius::ZERO;
            w.expansion = 0.0;
            w.bg_stroke = Stroke::NONE;
        }
        s.visuals.widgets.hovered.weak_bg_fill = t.menu_item_hover;
        s.visuals.widgets.hovered.bg_fill = t.menu_item_hover;
        add_contents(ui)
    });
}

/// One logo link in the footer.
pub struct IconLink<'a> {
    pub name: &'a str,
    pub label: &'a str,
    pub url: &'a str,
}

/// A row of logo links. Each is read as a link with its label.
pub fn icon_links(ui: &mut Ui, size: f32, links: &[IconLink<'_>]) -> Option<String> {
    let mut opened = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = theme::ICON_LINK_GAP;
        for link in links {
            let Some(icon) = crate::icons::social(link.name) else { continue };
            let t = Tokens::get(ui.ctx());
            let pad = theme::ICON_LINK_PAD;
            let (rect, resp) = ui.allocate_exact_size(vec2(size + 2.0 * pad, size + 2.0 * pad), Sense::click());
            let color = if resp.hovered() { t.ink_strong } else { t.faint };
            egui::Image::new(icon).tint(color).paint_at(ui, rect.shrink(pad));
            paint_focus(ui, &resp, &t);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, link.label));
            ui.ctx().accesskit_node_builder(resp.id, |node| node.set_role(egui::accesskit::Role::Link));
            if resp.on_hover_text(link.label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                opened = Some(link.url.to_string());
            }
        }
    });
    opened
}

/// An app's name with its "Craft" ending in the app's colour ("Scan" in ink, "Craft" in colour).
/// A name without that ending is drawn in ink.
pub fn wordmark_text(ui: &Ui, name: &str, colour: Color32, size: f32) -> egui::text::LayoutJob {
    let t = Tokens::get(ui.ctx());
    let (prefix, craft) = name.strip_suffix("Craft").map_or((name, ""), |p| (p, "Craft"));
    let mut job = egui::text::LayoutJob::default();
    let format = |color| egui::TextFormat {
        font_id: egui::FontId::new(size, if size >= 17.0 { theme::bold() } else { theme::semibold() }),
        color,
        ..Default::default()
    };
    job.append(prefix, 0.0, format(t.ink_strong));
    job.append(craft, 0.0, format(colour));
    job
}

/// [`wordmark_text`] as a label.
pub fn wordmark(ui: &mut Ui, name: &str, colour: Color32, size: f32) -> Response {
    ui.add(egui::Label::new(wordmark_text(ui, name, colour, size)).selectable(false))
}

/// A slim square progress bar with a caption above it, read as a progress bar with its value.
pub fn progress(ui: &mut Ui, fraction: Option<f32>, caption: &str, width: f32) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, theme::control_h(ui)), Sense::hover());
    let p = ui.painter();
    let bar = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 4.0), vec2(width, 4.0));
    p.rect_filled(bar, CornerRadius::ZERO, t.line);
    if let Some(f) = fraction {
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * f.clamp(0.0, 1.0), bar.height())), CornerRadius::ZERO, t.accent);
    }
    p.text(egui::pos2(rect.left(), rect.top() + 9.0), egui::Align2::LEFT_CENTER, caption, egui::FontId::new(12.0, theme::medium()), t.muted);
    let label = caption.to_string();
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_role(egui::accesskit::Role::ProgressIndicator);
        node.set_label(label);
        if let Some(f) = fraction {
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(100.0);
            node.set_numeric_value(f64::from((f * 100.0).round()));
        }
    });
    resp
}

/// The switch track's size: ArtCraft's square 40 × 24 track with a 20 × 20 knob.
pub const SWITCH_TRACK: egui::Vec2 = vec2(40.0, 24.0);

/// A row that is one switch: the title and help at the left, the track at the right. The whole row
/// is one target, read as a switch named after its title, on or off, with the help as its
/// description. The knob's side shows the state as well as the colour (1.4.1).
pub fn switch_row(ui: &mut Ui, on: &mut bool, title: &str, help: &str) -> Response {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width();
    let text_w = (width - SWITCH_TRACK.x - 24.0).max(80.0);
    let title_g = ui.painter().layout(title.to_owned(), egui::FontId::new(14.0, theme::semibold()), t.ink_strong, text_w);
    let help_g = (!help.is_empty()).then(|| ui.painter().layout(help.to_owned(), egui::FontId::new(12.0, theme::medium()), t.muted, text_w));
    let text_h = title_g.size().y + help_g.as_ref().map_or(0.0, |g| 3.0 + g.size().y);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, (text_h + 24.0).max(62.0)), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let state = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), state, title));
    let top = rect.center().y - text_h / 2.0;
    let p = ui.painter().clone();
    let title_h = title_g.size().y;
    p.galley(egui::pos2(rect.left(), top), title_g, t.ink_strong);
    if let Some(g) = help_g {
        // The help is its own Tab stop after the switch, not read with it (1.3.1, 2.1.1).
        let at = egui::pos2(rect.left(), top + title_h + 3.0);
        readable(ui, Rect::from_min_size(at, g.size()), ("switch-help", title), help);
        p.galley(at, g, t.muted);
    }
    let track = Rect::from_min_size(egui::pos2(rect.right() - SWITCH_TRACK.x, rect.center().y - SWITCH_TRACK.y / 2.0), SWITCH_TRACK);
    let travel = ui.ctx().animate_bool_responsive(resp.id, state);
    p.rect_filled(track, CornerRadius::ZERO, if state { t.toggle_track_on } else { t.toggle_track_off });
    if resp.hovered() {
        p.rect_stroke(track, CornerRadius::ZERO, Stroke::new(1.0, t.hover_border), egui::StrokeKind::Inside);
    }
    let knob_side = SWITCH_TRACK.y - 4.0;
    let x = egui::lerp(track.left() + 2.0..=track.right() - 2.0 - knob_side, travel);
    let knob = Rect::from_min_size(egui::pos2(x, track.top() + 2.0), vec2(knob_side, knob_side));
    p.rect_filled(knob, CornerRadius::ZERO, t.toggle_knob);
    if !t.dark && !state {
        p.rect_stroke(knob, CornerRadius::ZERO, Stroke::new(1.0, t.muted), egui::StrokeKind::Inside);
    }
    if resp.gained_focus() {
        resp.scroll_to_me(None);
    }
    if resp.has_focus() {
        paint_focus_ring(ui, track, &t);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod dropdown_tests {
    use super::*;

    const CHOICES: [&str; 3] = ["One", "Two", "Three"];

    /// One dropdown with three choices, run frame by frame with key presses.
    struct Harness {
        ctx: egui::Context,
        value: &'static str,
        button: egui::Id,
        items: Vec<(egui::Id, &'static str)>,
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    impl Harness {
        fn new() -> Self {
            let mut h = Self { ctx: egui::Context::default(), value: "Two", button: egui::Id::NULL, items: Vec::new() };
            h.frame(vec![]);
            h.ctx.memory_mut(|m| m.request_focus(h.button));
            h.frame(vec![]);
            assert_eq!(h.focused(), Some(h.button), "the dropdown starts with focus");
            h
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut value = self.value;
            let mut items = Vec::new();
            let mut button = egui::Id::NULL;
            self.ctx
                .run_ui(input, |ui| {
                    items.clear();
                    let shown = value;
                    let r = dropdown(ui, "test", |c| c.selected_text(shown), |ui| {
                        for c in CHOICES {
                            let r = option(ui, &mut value, c, c);
                            items.push((r.id, c));
                        }
                    });
                    button = r.id;
                })
                .drop_without_applying_deltas();
            self.value = value;
            self.button = button;
            if !items.is_empty() {
                self.items = items;
            }
        }

        /// A key press, then a quiet frame for egui to settle.
        fn press(&mut self, k: egui::Key, modifiers: egui::Modifiers) {
            self.frame(vec![key(k, modifiers)]);
            self.frame(vec![]);
        }

        fn open(&self) -> bool {
            egui::Popup::is_id_open(&self.ctx, self.button.with("popup"))
        }

        fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }

        fn focused_item(&self) -> Option<&'static str> {
            let f = self.focused()?;
            self.items.iter().find(|(id, _)| *id == f).map(|(_, c)| *c)
        }
    }

    #[test]
    fn alt_down_opens_on_the_chosen_item_and_alt_up_closes_back_to_the_box() {
        let mut h = Harness::new();
        h.press(egui::Key::ArrowDown, egui::Modifiers::ALT);
        assert!(h.open(), "Alt+Down opens the list");
        assert_eq!(h.focused_item(), Some("Two"), "focus is on the chosen item");
        h.press(egui::Key::ArrowUp, egui::Modifiers::ALT);
        assert!(!h.open(), "Alt+Up closes the list");
        assert_eq!(h.focused(), Some(h.button), "focus is back on the dropdown");
        assert_eq!(h.value, "Two", "nothing was chosen");
    }

    #[test]
    fn enter_opens_and_escape_closes_back_to_the_box() {
        let mut h = Harness::new();
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(h.open(), "Enter opens the list");
        assert_eq!(h.focused_item(), Some("Two"), "focus is on the chosen item");
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(!h.open(), "Escape closes the list");
        assert_eq!(h.focused(), Some(h.button), "focus is back on the dropdown");
    }

    #[test]
    fn choosing_an_item_closes_back_to_the_box() {
        let mut h = Harness::new();
        h.press(egui::Key::ArrowDown, egui::Modifiers::ALT);
        h.press(egui::Key::ArrowDown, egui::Modifiers::NONE);
        assert_eq!(h.focused_item(), Some("Three"), "Down arrow moves through the list");
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(h.value, "Three", "Enter chooses the item");
        assert!(!h.open(), "choosing closes the list");
        assert_eq!(h.focused(), Some(h.button), "focus is back on the dropdown");
    }

    #[test]
    fn alt_down_does_nothing_when_the_box_has_no_focus() {
        let mut h = Harness::new();
        h.ctx.memory_mut(|m| m.surrender_focus(h.button));
        h.frame(vec![]);
        h.press(egui::Key::ArrowDown, egui::Modifiers::ALT);
        assert!(!h.open(), "only the focused dropdown opens");
    }
}
