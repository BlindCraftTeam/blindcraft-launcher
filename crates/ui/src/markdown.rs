//! Just enough Markdown for READMEs and release notes, shown in a read-only text box ([`Doc`])
//! that Tab reaches and the arrow keys read line by line: headings, lists (numbered ones keep
//! their numbers), code, tables a row to a line, and pictures by their description. The links
//! follow the box, where Tab reaches them and Enter opens them.

use egui::Ui;

pub(crate) use blindcraft_core::markdown::{parse, plain, Block, Inline, Picture};

use crate::a11y;

/// Text for a screen reader in a program, not a web page: a read-only text box that Tab reaches,
/// where the arrow keys read it line by line, as NVDA's own Add-on Store shows an add-on's
/// details (1.3.1, 2.1.1, 4.1.2). It is drawn as styled text: headings larger, code in a fixed
/// font. Its links follow it as real links a keyboard can reach and open.
pub(crate) struct Doc {
    text: String,
    job: egui::text::LayoutJob,
    links: Vec<(String, String)>,
    body: egui::FontId,
    ink: egui::Color32,
    strong: egui::Color32,
    muted: egui::Color32,
    /// Focus goes to the box when it's drawn.
    focus: bool,
}

impl Doc {
    pub(crate) fn new(ui: &Ui) -> Self {
        let t = crate::theme::Tokens::get(ui.ctx());
        Self { text: String::new(), job: egui::text::LayoutJob::default(), links: Vec::new(), body: egui::TextStyle::Body.resolve(ui.style()), ink: t.ink, strong: t.ink_strong, muted: t.muted, focus: false }
    }

    /// Puts focus on the box when it's drawn, when `yes`.
    pub(crate) fn focus(mut self, yes: bool) -> Self {
        self.focus = yes;
        self
    }

    fn push(&mut self, text: &str, font: egui::FontId, color: egui::Color32) {
        self.text.push_str(text);
        self.job.append(text, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
    }

    /// A new line before what comes next; a blank line between blocks.
    fn start(&mut self, blank: bool) {
        if !self.text.is_empty() {
            let (font, ink) = (self.body.clone(), self.ink);
            self.push(if blank { "\n\n" } else { "\n" }, font, ink);
        }
    }

    pub(crate) fn heading(&mut self, text: &str) {
        self.start(true);
        let font = egui::FontId::new(self.body.size * 1.2, crate::theme::semibold());
        let strong = self.strong;
        self.push(text.trim(), font, strong);
    }

    /// A paragraph, its spaces and line breaks evened out.
    pub(crate) fn para(&mut self, text: &str) {
        self.para_in(text, self.ink, self.body.size);
    }

    /// A paragraph in quieter text (a date, a version line).
    pub(crate) fn note(&mut self, text: &str) {
        self.para_in(text, self.muted, self.body.size * 0.9);
    }

    /// A paragraph in a size of its own (an app's description under its name).
    pub(crate) fn para_in(&mut self, text: &str, color: egui::Color32, size: f32) {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() {
            return;
        }
        self.start(true);
        self.push(&words, egui::FontId::new(size, self.body.family.clone()), color);
    }

    /// Lines kept together, one under another (facts such as "Version: 1.2").
    pub(crate) fn lines(&mut self, lines: &[String]) {
        for (n, line) in lines.iter().enumerate() {
            self.start(n == 0);
            let (font, ink) = (self.body.clone(), self.ink);
            self.push(line.trim(), font, ink);
        }
    }

    /// Markdown blocks. Pictures are listed as "Picture:" lines with a link to each when `images`.
    pub(crate) fn blocks(&mut self, blocks: &[Block], images: bool) {
        let mut in_list = false;
        for block in blocks {
            let item = matches!(block, Block::Item { .. });
            match block {
                Block::Heading(_, text) => self.heading(text),
                Block::Paragraph(inlines) => {
                    self.take_links(inlines);
                    self.para(&plain(inlines));
                }
                Block::Item { number, text } => {
                    self.take_links(text);
                    self.start(!in_list);
                    let mark = number.map_or_else(|| "•".to_string(), |k| format!("{k}."));
                    let (font, ink) = (self.body.clone(), self.ink);
                    self.push(&format!("{mark} {}", plain(text)), font, ink);
                }
                Block::Code(code) => {
                    self.start(true);
                    let (font, ink) = (egui::FontId::monospace(self.body.size * 0.95), self.ink);
                    self.push(code.trim_end(), font, ink);
                }
                Block::Table { header, rows } => {
                    // Each row on a line of its own, each cell with its column's name.
                    let lines: Vec<String> = rows
                        .iter()
                        .map(|cells| {
                            cells
                                .iter()
                                .enumerate()
                                .map(|(c, cell)| match header.get(c).filter(|h| !h.trim().is_empty()) {
                                    Some(h) => format!("{h}: {cell}"),
                                    None => cell.clone(),
                                })
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .collect();
                    self.lines(&lines);
                }
                Block::Image { alt, url } => {
                    if images {
                        let words = if alt.trim().is_empty() { "Picture".to_string() } else { format!("Picture: {}", alt.trim()) };
                        self.para(&words);
                        self.links.push((words, url.clone()));
                    }
                }
            }
            in_list = item;
        }
    }

    fn take_links(&mut self, inlines: &[Inline]) {
        for i in inlines {
            if let Inline::Link { text, url } = i
                && !self.links.iter().any(|(_, u)| u == url)
            {
                self.links.push((text.split_whitespace().collect::<Vec<_>>().join(" "), url.clone()));
            }
        }
    }

    /// Draws the text box, named `name`, then its links. Returns the address of a link that was
    /// activated.
    pub(crate) fn show(self, ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, name: &str) -> Option<String> {
        let t = crate::theme::Tokens::get(ui.ctx());
        let Doc { text, job, links, focus, .. } = self;
        let mut shown: &str = &text;
        let mut layouter = |ui: &Ui, _: &dyn egui::TextBuffer, wrap: f32| {
            let mut job = job.clone();
            job.wrap.max_width = wrap;
            ui.ctx().fonts_mut(|f| f.layout_job(job))
        };
        let salt = ui.scope_id().with(("doc", salt));
        let out = egui::TextEdit::multiline(&mut shown)
            .id(salt)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .layouter(&mut layouter)
            .show(ui);
        let resp = out.response;
        // Reached with Tab (or opened with focus in it), the caret starts at the top, so Down
        // arrow reads from the first line, as NVDA's Add-on Store details do. egui leaves it at
        // the end.
        if resp.gained_focus() || focus {
            let mut state = out.state;
            state.cursor.set_char_range(Some(egui::text_selection::CCursorRange::one(egui::text::CCursor::new(0))));
            state.store(ui.ctx(), resp.id);
        }
        let name = name.to_string();
        ui.ctx().accesskit_node_builder(resp.id, |node| node.set_label(name));
        if focus {
            resp.request_focus();
        }
        if resp.gained_focus() {
            resp.scroll_to_me(None);
        }
        if resp.has_focus() {
            crate::widgets::paint_focus_ring(ui, resp.rect.expand(4.0), &t);
        }
        let mut opened = None;
        if !links.is_empty() {
            ui.add_space(6.0);
            // One link to a line: a link split over two lines would be two Tab stops.
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (n, (words, url)) in links.iter().enumerate() {
                    ui.push_id((salt, n), |ui| {
                        let r = a11y::link(ui, words);
                        a11y::describe(ui, &r, url);
                        if r.on_hover_text(url.as_str()).clicked() {
                            opened = Some(url.clone());
                        }
                    });
                }
            });
        }
        opened
    }
}


#[cfg(test)]
mod doc_tests {
    use super::*;

    /// Tab from a button into a long text box: the caret is at the very start.
    #[test]
    fn the_caret_starts_at_the_top_when_tab_reaches_the_box() {
        let ctx = egui::Context::default();
        let long: String = (1..=40).map(|n| format!("Line {n} of the details.\n")).collect();
        // One frame; returns the button's and the text box's ids.
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
            let mut ids = (egui::Id::NULL, egui::Id::NULL);
            ctx.run_ui(input, |ui| {
                ids.0 = ui.button("Before").id;
                ids.1 = ui.scope_id().with(("doc", "test"));
                let mut doc = Doc::new(ui);
                doc.para(&long);
                let _ = doc.show(ui, "test", "Details");
            })
            .drop_without_applying_deltas();
            ids
        };
        let (button_id, _) = frame(vec![]);
        ctx.memory_mut(|m| m.request_focus(button_id));
        frame(vec![]);
        let tab = egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(vec![tab]);
        frame(vec![]);
        let (_, doc_id) = frame(vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(doc_id), "Tab reaches the text box");
        let state = egui::text_edit::TextEditState::load(&ctx, doc_id).expect("the box has a state");
        let range = state.cursor.char_range().expect("the box has a caret");
        let start = egui::text::CCursor::new(0).index;
        assert_eq!((range.primary.index, range.secondary.index), (start, start), "the caret is at the start");
    }
}
