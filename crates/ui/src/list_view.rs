//! The list view, as NVDA's Elements List: one list of items ("DecTalk, installed, update
//! available"), one Tab stop. The pages put buttons with Alt shortcuts under it, acting on the
//! selected item.
//!
//! For a keyboard and a screen reader:
//! - Up and Down arrow move one item, Page Up and Page Down a page, Home and End to the first and
//!   last. Typing letters jumps to the next item that starts with them; typing the same letter
//!   again goes on to the next item with that letter.
//! - The screen reader reads the item's name and its place: "DecTalk, installed, 3 of 240".
//! - Enter asks for the item's details ([`ListAction::Activate`]); the Applications key or
//!   Shift+F10 asks for its menu ([`ListAction::Menu`]). A click selects; a double click is Enter.
//!
//! Only the items in view and the selected one are built (each item is an object a screen reader
//! asks about), so a list of thousands of fonts stays quick.

use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Key, Modifiers, Rect, Sense, Ui, UiBuilder, vec2};

use crate::theme::{self, Tokens};

/// An item: `key` names it for the page, `name` is what it's called, `state` where it stands
/// ("installed, update available"), read after the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListItem {
    pub key: String,
    pub name: String,
    pub state: String,
}

impl ListItem {
    pub(crate) fn new(key: impl Into<String>, name: impl Into<String>, state: impl Into<String>) -> Self {
        Self { key: key.into(), name: name.into(), state: state.into() }
    }

    /// What a screen reader reads: "DecTalk, installed, update available".
    pub(crate) fn words(&self) -> String {
        if self.state.is_empty() { self.name.clone() } else { format!("{}, {}", self.name, self.state) }
    }
}

/// What the list asks the page to do with an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ListAction {
    /// Enter or a double click: show the item's details.
    Activate(String),
    /// The Applications key, Shift+F10 or a right click: the item's menu.
    Menu(String),
}

/// Letters typed within this time make one search ("ro" finds Roboto).
const TYPE_AHEAD: Duration = Duration::from_millis(1000);

/// What the list remembers between frames.
#[derive(Clone, Default)]
struct Memory {
    /// The letters typed so far, and when the last came.
    typed: String,
    typed_at: Option<Instant>,
    /// The item to take focus once it's built (moved to with a key).
    pending_focus: Option<String>,
    /// The scroll position to use next frame (to bring the selected item into view).
    scroll_to: Option<f32>,
    /// Whether one of the list's items had focus last frame.
    focused: bool,
}

/// Where `typed` goes from item `from`: the next item after it whose name starts with the
/// letters (the item itself counts when more than one letter is typed), wrapping round; for one
/// letter typed again ("rr"), the next item with that letter.
fn type_ahead(items: &[ListItem], from: usize, typed: &str) -> Option<usize> {
    if items.is_empty() || typed.is_empty() {
        return None;
    }
    let typed = typed.to_lowercase();
    let mut letters = typed.chars();
    let first = letters.next()?;
    let same_letter = letters.all(|c| c == first);
    let (needle, start) = if same_letter { (first.to_string(), from + 1) } else { (typed.clone(), from) };
    let n = items.len();
    (0..n).map(|i| (start + i) % n).find(|&i| items[i].name.to_lowercase().starts_with(&needle))
}

/// Shows the list, `height` tall, named `label` ("Apps"). `selected` is the selected item's
/// key, kept by the page; it becomes the first item when it's not in the list. With
/// `take_focus`, the selected item takes focus. Returns what the user asked for, and whether the
/// list has focus (the pages send focus back to it after a shortcut pressed there).
pub(crate) fn list_view(ui: &mut Ui, salt: &str, label: &str, items: &[ListItem], selected: &mut Option<String>, height: f32, take_focus: bool) -> (Option<ListAction>, bool) {
    let id = ui.make_persistent_id(("list-view", salt));
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    let mut mem: Memory = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let n = items.len();
    let mut index = selected.as_ref().and_then(|k| items.iter().position(|i| &i.key == k)).unwrap_or(0);
    if n > 0 && selected.as_deref() != Some(items[index].key.as_str()) {
        // A selected item that left the list (a search, a filter) hands on to the first. If the
        // list had focus, the new item keeps it.
        if mem.focused {
            mem.pending_focus = Some(items[index].key.clone());
        }
        *selected = Some(items[index].key.clone());
    }
    if take_focus && n > 0 {
        mem.pending_focus = Some(items[index].key.clone());
    }
    let row_h = (ui.text_style_height(&egui::TextStyle::Body) + 14.0).max(theme::row_h(ui, 34.0));
    let width = ui.available_width();
    let mut action = None;
    let mut focused_now = false;

    let frame = egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.table_outline)).inner_margin(1.0);
    let group = frame.show(ui, |ui| {
        ui.set_width(width - 2.0);
        let list = ui.scope_builder(UiBuilder::new().accessibility_role(Role::ListBox).accessibility_label(label.to_string()), |ui| {
            if n == 0 {
                let r = ui.label(egui::RichText::new("Nothing to show").color(t.muted));
                crate::a11y::reachable(ui, &r, "Nothing to show");
                return;
            }
            let mut area = egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(height).min_scrolled_height(height).auto_shrink([false, false]);
            if let Some(y) = mem.scroll_to.take() {
                area = area.vertical_scroll_offset(y);
            }
            let out = area.show_viewport(ui, |ui, viewport| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.set_height(row_h * n as f32);
                let top = ui.max_rect().top();
                let left = ui.max_rect().left();
                let row_w = ui.max_rect().width();
                let first = (viewport.min.y / row_h).floor().max(0.0) as usize;
                let last = ((viewport.max.y / row_h).ceil() as usize + 1).min(n);
                let mut build: Vec<usize> = (first..last).collect();
                if !build.contains(&index) {
                    build.push(index);
                }
                let mut moved_to: Option<usize> = None;
                for i in build {
                    let item = &items[i];
                    let rect = Rect::from_min_size(egui::pos2(left, top + i as f32 * row_h), vec2(row_w, row_h));
                    let row_id = id.with(("item", &item.key));
                    let is_selected = i == index;
                    let wants_focus = mem.pending_focus.as_deref() == Some(item.key.as_str());
                    // One Tab stop: only the selected item (or the one a key just moved to) takes focus.
                    let sense = if is_selected || wants_focus { Sense::click() } else { Sense::CLICK };
                    let resp = ui.interact(rect, row_id, sense);
                    let words = item.words();
                    // AccessKit counts from 0 (screen readers say "1 of 240" for 0); the size is
                    // also set on the list, where AT-SPI reads it.
                    let (pos, size) = (i, n);
                    ctx.accesskit_node_builder(row_id, |node| {
                        node.set_role(Role::ListBoxOption);
                        node.set_label(words.clone());
                        node.set_selected(is_selected);
                        node.set_position_in_set(pos);
                        node.set_size_of_set(size);
                    });
                    if wants_focus {
                        resp.request_focus();
                        // Into view in the list and on the page around it: an item below the
                        // window's edge isn't one a screen reader can be on.
                        resp.scroll_to_me(None);
                        mem.pending_focus = None;
                    }
                    // Paint: the selected item filled, the focused one ringed.
                    if ui.is_rect_visible(rect) {
                        let p = ui.painter();
                        if is_selected {
                            p.rect_filled(rect, 0.0, t.segment_selected);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 0.0, t.table_row_hover);
                        }
                        let font = egui::FontId::proportional(theme::BODY_SIZE + 1.0);
                        let name = ui.painter().layout_no_wrap(item.name.clone(), font.clone(), t.ink_strong);
                        let name_w = name.size().x;
                        let y = rect.center().y - name.size().y / 2.0;
                        p.galley(egui::pos2(rect.left() + 14.0, y), name, t.ink_strong);
                        if !item.state.is_empty() {
                            let state = ui.painter().layout_no_wrap(item.state.clone(), egui::FontId::proportional(theme::BODY_SIZE), t.muted);
                            let x = (rect.left() + 14.0 + name_w + 24.0).max(rect.left() + rect.width() * 0.45);
                            let sy = rect.center().y - state.size().y / 2.0;
                            p.galley(egui::pos2(x, sy), state, t.muted);
                        }
                        if resp.has_focus() {
                            crate::widgets::paint_focus_ring(ui, rect.shrink(2.0), &t);
                        }
                    }
                    if resp.clicked_by(egui::PointerButton::Primary) || resp.secondary_clicked() {
                        moved_to = Some(i);
                        mem.pending_focus = Some(item.key.clone());
                    }
                    if resp.double_clicked() {
                        action = Some(ListAction::Activate(item.key.clone()));
                    } else if resp.secondary_clicked() {
                        action = Some(ListAction::Menu(item.key.clone()));
                    }
                    if !resp.has_focus() {
                        continue;
                    }
                    focused_now = true;
                    crate::keys::claim_arrows(ui, row_id);
                    // The arrows are the list's. egui moves focus with them to the nearest control
                    // (the buttons under the list) unless the item had focus last frame too, which
                    // an item just moved to hasn't: that move is cancelled here.
                    let arrow = ui.input(|inp| {
                        inp.events.iter().any(|e| {
                            matches!(e, egui::Event::Key { key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight, pressed: true, modifiers, .. } if modifiers.is_none())
                        })
                    });
                    if arrow {
                        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                    }
                    let page = ((viewport.height() / row_h).floor() as usize).max(1);
                    let (key_move, enter, menu) = ui.input_mut(|inp| {
                        let to = if inp.consume_key(Modifiers::NONE, Key::ArrowUp) {
                            Some(i.saturating_sub(1))
                        } else if inp.consume_key(Modifiers::NONE, Key::ArrowDown) {
                            Some((i + 1).min(n - 1))
                        } else if inp.consume_key(Modifiers::NONE, Key::PageUp) {
                            Some(i.saturating_sub(page))
                        } else if inp.consume_key(Modifiers::NONE, Key::PageDown) {
                            Some((i + page).min(n - 1))
                        } else if inp.consume_key(Modifiers::NONE, Key::Home) {
                            Some(0)
                        } else if inp.consume_key(Modifiers::NONE, Key::End) {
                            Some(n - 1)
                        } else {
                            None
                        };
                        let enter = inp.consume_key(Modifiers::NONE, Key::Enter);
                        let menu = inp.consume_key(Modifiers::NONE, Key::Menu) || inp.consume_key(Modifiers::SHIFT, Key::F10);
                        (to, enter, menu)
                    });
                    if enter {
                        action = Some(ListAction::Activate(item.key.clone()));
                    }
                    if menu {
                        action = Some(ListAction::Menu(item.key.clone()));
                    }
                    let mut to = key_move;
                    // Letters typed jump by name.
                    let typed: String = ui.input(|inp| {
                        inp.events
                            .iter()
                            .filter_map(|e| match e {
                                egui::Event::Text(s) => Some(s.as_str()),
                                _ => None,
                            })
                            .collect()
                    });
                    // Not the letter of a shortcut (Alt+I, Ctrl+F).
                    let shortcut = ui.input(|inp| inp.modifiers.alt || inp.modifiers.ctrl || inp.modifiers.command);
                    let typed: String = if shortcut { String::new() } else { typed.chars().filter(|c| !c.is_control()).collect() };
                    if !typed.is_empty() && !(typed.trim().is_empty() && mem.typed.is_empty()) {
                        let now = Instant::now();
                        if mem.typed_at.is_none_or(|at| now.duration_since(at) > TYPE_AHEAD) {
                            mem.typed.clear();
                        }
                        mem.typed.push_str(&typed);
                        mem.typed_at = Some(now);
                        to = type_ahead(items, i, &mem.typed).or(to);
                    }
                    if let Some(to) = to.filter(|&to| to != i) {
                        moved_to = Some(to);
                        mem.pending_focus = Some(items[to].key.clone());
                    }
                }
                if let Some(to) = moved_to {
                    // Bring the new item into view.
                    let (row_top, row_bottom) = (to as f32 * row_h, (to + 1) as f32 * row_h);
                    if row_top < viewport.min.y {
                        mem.scroll_to = Some(row_top);
                    } else if row_bottom > viewport.max.y {
                        mem.scroll_to = Some(row_bottom - viewport.height());
                    }
                    ctx.request_repaint();
                }
                moved_to
            });
            if let Some(to) = out.inner {
                index = to;
                *selected = Some(items[to].key.clone());
            }
        });
        ctx.accesskit_node_builder(list.response.id, |node| node.set_size_of_set(n));
    });
    let _ = group;
    mem.focused = focused_now || mem.pending_focus.is_some();
    let focused = mem.focused;
    ctx.data_mut(|d| d.insert_temp(id, mem));
    (action, focused)
}

/// A button under a list with an Alt shortcut, shown on it ("Install (Alt+I)") and read as its
/// description ("Install ScanCraft, button, Alt+I"). True when it's clicked or its shortcut is
/// pressed anywhere on the page.
pub(crate) fn shortcut_button(ui: &mut Ui, text: &str, name: &str, key: Key, kind: crate::widgets::Kind) -> (egui::Response, bool) {
    let shortcut = format!("Alt+{}", key.name());
    let r = crate::widgets::labelled_button(ui, &format!("{text} ({shortcut})"), name, kind, 0.0);
    crate::a11y::describe(ui, &r, &shortcut);
    ui.ctx().accesskit_node_builder(r.id, |node| node.set_keyboard_shortcut(shortcut.clone()));
    let pressed = ui.is_enabled() && ui.input_mut(|i| i.consume_key(Modifiers::ALT, key));
    let clicked = r.clicked() || pressed;
    (r, clicked)
}

/// The list's height: most of the room in view, so the buttons under it show too.
pub(crate) fn list_height(ui: &Ui) -> f32 {
    (ui.clip_rect().height() * 0.6).clamp(200.0, 720.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(names: &[&str]) -> Vec<ListItem> {
        names.iter().map(|n| ListItem::new(*n, *n, "")).collect()
    }

    #[test]
    fn words_put_the_name_first() {
        assert_eq!(ListItem::new("d", "DecTalk", "installed, update available").words(), "DecTalk, installed, update available");
        assert_eq!(ListItem::new("d", "DecTalk", "").words(), "DecTalk");
    }

    #[test]
    fn type_ahead_finds_by_first_letters() {
        let list = items(&["Arial", "Roboto", "Roboto Mono", "Rubik", "Zilla"]);
        assert_eq!(type_ahead(&list, 0, "r"), Some(1), "first R after Arial");
        assert_eq!(type_ahead(&list, 1, "r"), Some(2), "the same letter again goes on");
        assert_eq!(type_ahead(&list, 3, "r"), Some(1), "and wraps round");
        assert_eq!(type_ahead(&list, 1, "ru"), Some(3), "more letters narrow it");
        assert_eq!(type_ahead(&list, 1, "rob"), Some(1), "the item itself counts for a longer search");
        assert_eq!(type_ahead(&list, 0, "x"), None);
        assert_eq!(type_ahead(&list, 0, "Z"), Some(4), "any case");
    }

    /// A list of fonts, run frame by frame with key presses.
    struct Harness {
        ctx: egui::Context,
        items: Vec<ListItem>,
        selected: Option<String>,
        action: Option<ListAction>,
        list_id: egui::Id,
        /// Room above the list inside a scrolling page, as the Fonts page has (its toolbar and
        /// preview bar), so the list runs past the bottom of the window.
        above: f32,
    }

    fn key(k: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    impl Harness {
        fn new(count: usize) -> Self {
            let items = (0..count).map(|i| ListItem::new(format!("k{i}"), format!("Font {i:03}"), "not installed")).collect();
            let mut h = Self { ctx: egui::Context::default(), items, selected: None, action: None, list_id: egui::Id::NULL, above: 0.0 };
            h.frame(vec![], true);
            h.frame(vec![], false);
            h
        }

        fn frame(&mut self, events: Vec<egui::Event>, take_focus: bool) {
            let mut input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            // As the app does before every frame.
            crate::keys::filter_input(&self.ctx, &mut input);
            let mut selected = self.selected.clone();
            let mut action = None;
            let mut list_id = egui::Id::NULL;
            let items = self.items.clone();
            let above = self.above;
            self.ctx
                .run_ui(input, |ui| {
                    egui::ScrollArea::vertical().id_salt("page").show(ui, |ui| {
                        ui.add_space(above);
                        list_id = ui.make_persistent_id(("list-view", "test"));
                        action = list_view(ui, "test", "Fonts", &items, &mut selected, 300.0, take_focus).0;
                        // A button under the list, as the pages have: arrows must never reach it.
                        let _ = ui.button("Details");
                        ui.add_space(400.0);
                    });
                })
                .drop_without_applying_deltas();
            self.selected = selected;
            self.list_id = list_id;
            if action.is_some() {
                self.action = action;
            }
        }

        fn press(&mut self, k: Key, modifiers: Modifiers) {
            self.frame(vec![key(k, modifiers)], false);
            self.frame(vec![], false);
        }

        fn typed(&mut self, text: &str) {
            self.frame(vec![egui::Event::Text(text.to_string())], false);
            self.frame(vec![], false);
        }

        /// The key of the item that has focus.
        fn focused(&self) -> Option<String> {
            let f = self.ctx.memory(|m| m.focused())?;
            self.items.iter().find(|i| self.list_id.with(("item", &i.key)) == f).map(|i| i.key.clone())
        }
    }

    #[test]
    fn arrows_move_the_selection_and_focus_with_it() {
        let mut h = Harness::new(500);
        assert_eq!(h.selected.as_deref(), Some("k0"), "the first item is selected");
        assert_eq!(h.focused().as_deref(), Some("k0"), "and has focus");
        h.press(Key::ArrowDown, Modifiers::NONE);
        assert_eq!((h.selected.as_deref(), h.focused().as_deref()), (Some("k1"), Some("k1")));
        h.press(Key::ArrowUp, Modifiers::NONE);
        assert_eq!((h.selected.as_deref(), h.focused().as_deref()), (Some("k0"), Some("k0")));
        h.press(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(h.selected.as_deref(), Some("k0"), "Up at the top stays there");
        h.press(Key::End, Modifiers::NONE);
        assert_eq!((h.selected.as_deref(), h.focused().as_deref()), (Some("k499"), Some("k499")), "End reaches the last, far out of view");
        h.press(Key::Home, Modifiers::NONE);
        assert_eq!((h.selected.as_deref(), h.focused().as_deref()), (Some("k0"), Some("k0")));
        h.press(Key::PageDown, Modifiers::NONE);
        let after_page: usize = h.selected.as_deref().unwrap()[1..].parse().unwrap();
        assert!(after_page > 3, "Page Down moves a page, got {after_page}");
        assert_eq!(h.focused(), h.selected);
    }

    #[test]
    fn down_arrow_stays_in_the_list_past_what_is_in_view() {
        let mut h = Harness::new(200);
        for step in 1..=60 {
            h.press(Key::ArrowDown, Modifiers::NONE);
            let want = format!("k{step}");
            assert_eq!(h.focused().as_deref(), Some(want.as_str()), "after {step} presses");
        }
        // Held down: a press every frame, with no quiet frame between. Focus never leaves the
        // list for the button under it.
        for frame in 0..80 {
            h.frame(vec![key(Key::ArrowDown, Modifiers::NONE)], false);
            assert!(h.focused().is_some(), "focus left the list on held frame {frame}");
        }
        h.frame(vec![], false);
        assert_eq!(h.focused(), h.selected);
        // Quick presses, each a frame apart.
        for frame in 0..40 {
            h.frame(vec![key(Key::ArrowUp, Modifiers::NONE)], false);
            h.frame(vec![], false);
            assert!(h.focused().is_some(), "focus left the list on quick press {frame}");
        }
    }

    #[test]
    fn down_arrow_stays_in_a_list_that_runs_past_the_window() {
        let mut h = Harness::new(300);
        h.above = 450.0;
        h.frame(vec![], true);
        h.frame(vec![], false);
        for step in 1..=40 {
            h.frame(vec![key(Key::ArrowDown, Modifiers::NONE)], false);
            h.frame(vec![], false);
            assert!(h.focused().is_some(), "focus left the list after {step} presses");
        }
        for frame in 0..60 {
            h.frame(vec![key(Key::ArrowDown, Modifiers::NONE)], false);
            assert!(h.focused().is_some(), "focus left the list on held frame {frame}");
        }
    }

    #[test]
    fn letters_jump_and_enter_and_menu_key_ask_the_page() {
        let mut h = Harness::new(300);
        h.items[150].name = "Roboto".into();
        h.items[200].name = "Rubik".into();
        h.frame(vec![], false);
        h.typed("r");
        assert_eq!((h.selected.as_deref(), h.focused().as_deref()), (Some("k150"), Some("k150")), "R jumps to Roboto");
        h.typed("r");
        assert_eq!(h.selected.as_deref(), Some("k200"), "R again goes on to Rubik");
        h.press(Key::Enter, Modifiers::NONE);
        assert_eq!(h.action, Some(ListAction::Activate("k200".into())));
        h.press(Key::F10, Modifiers::SHIFT);
        assert_eq!(h.action, Some(ListAction::Menu("k200".into())));
    }

    #[test]
    fn only_the_selected_item_is_a_tab_stop() {
        let h = Harness::new(20);
        let focusable = h.items.iter().filter(|i| {
            let id = h.list_id.with(("item", &i.key));
            h.ctx.read_response(id).is_some_and(|r| r.sense.is_focusable())
        });
        assert_eq!(focusable.count(), 1);
    }
}
