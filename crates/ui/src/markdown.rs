//! Just enough Markdown for READMEs and release notes, shown in a read-only text box ([`Doc`])
//! that Tab reaches and the arrow keys read line by line: headings, lists (numbered ones keep
//! their numbers), code, tables a row to a line, and pictures by their description. The links
//! follow the box, where Tab reaches them and Enter opens them.

use egui::Ui;

use crate::a11y;

/// A run of text inside a paragraph, list item or table cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Inline {
    Text(String),
    Link { text: String, url: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    Heading(usize, String),
    Paragraph(Vec<Inline>),
    /// A list item; `number` for a numbered list.
    Item { number: Option<u32>, text: Vec<Inline> },
    Code(String),
    /// A table: the header cells, then each row's cells.
    Table { header: Vec<String>, rows: Vec<Vec<String>> },
    /// A picture in the text, by its description.
    Image { alt: String, url: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picture {
    pub alt: String,
    pub url: String,
}

/// Blocks and pictures of a Markdown text. Relative addresses are resolved against `base`
/// (`https://raw.githubusercontent.com/<repo>/HEAD/`).
pub(crate) fn parse(text: &str, base: &str) -> (Vec<Block>, Vec<Picture>) {
    let mut blocks = Vec::new();
    let mut pictures = Vec::new();
    let mut paragraph = String::new();
    let mut code: Option<String> = None;
    let mut table: Vec<Vec<String>> = Vec::new();
    // A paragraph is kept as written until it ends, so a picture whose description runs over
    // several lines is still found whole.
    let flush = |paragraph: &mut String, blocks: &mut Vec<Block>, pictures: &mut Vec<Picture>| {
        let found = collect_pictures(paragraph, base, pictures);
        let inlines = inline(paragraph, base);
        if inlines.iter().any(|i| !matches!(i, Inline::Text(t) if t.trim().is_empty())) {
            blocks.push(Block::Paragraph(inlines));
        }
        for p in found {
            blocks.push(Block::Image { alt: p.alt, url: p.url });
        }
        paragraph.clear();
    };
    let end_table = |table: &mut Vec<Vec<String>>, blocks: &mut Vec<Block>| {
        if table.is_empty() {
            return;
        }
        let mut rows = std::mem::take(table);
        let header = rows.remove(0);
        blocks.push(Block::Table { header, rows });
    };
    for raw in text.lines() {
        if raw.trim_start().starts_with("```") {
            end_table(&mut table, &mut blocks);
            match code.take() {
                Some(c) => blocks.push(Block::Code(c.trim_end().to_string())),
                None => {
                    flush(&mut paragraph, &mut blocks, &mut pictures);
                    code = Some(String::new());
                }
            }
            continue;
        }
        if let Some(c) = code.as_mut() {
            c.push_str(raw);
            c.push('\n');
            continue;
        }
        let trimmed = raw.trim();
        if trimmed.starts_with('|') {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            // The delimiter row (`|---|:--|`) only marks the header.
            if trimmed.chars().all(|c| matches!(c, '-' | '|' | ':' | ' ')) {
                continue;
            }
            let cells: Vec<String> = trimmed.trim_matches('|').split('|').map(|c| plain(&inline(c.trim(), base))).collect();
            table.push(cells);
            continue;
        }
        end_table(&mut table, &mut blocks);
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            continue;
        }
        // A heading needs a space after its #s ("#123 fixed" is text, not a heading).
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            collect_pictures(raw, base, &mut pictures);
            let title = plain(&inline(trimmed[hashes..].trim().trim_end_matches('#').trim(), base));
            if !title.is_empty() {
                blocks.push(Block::Heading(hashes, title));
            }
            continue;
        }
        if trimmed.chars().all(|c| matches!(c, '-' | '*' | '_' | ' ')) && trimmed.chars().filter(|c| !c.is_whitespace()).count() >= 3 {
            // A rule: nothing to read.
            flush(&mut paragraph, &mut blocks, &mut pictures);
            continue;
        }
        let bullet = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).or_else(|| trimmed.strip_prefix("+ "));
        let numbered = {
            let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
            (digits > 0 && (trimmed[digits..].starts_with(". ") || trimmed[digits..].starts_with(") ")))
                .then(|| (trimmed[..digits].parse::<u32>().ok(), &trimmed[digits + 2..]))
        };
        let item = match (bullet, numbered) {
            (Some(text), _) => Some((None, text)),
            (None, Some((number, text))) => Some((number, text)),
            _ => None,
        };
        if let Some((number, text)) = item {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            let found = collect_pictures(text, base, &mut pictures);
            blocks.push(Block::Item { number, text: inline(text, base) });
            for p in found {
                blocks.push(Block::Image { alt: p.alt, url: p.url });
            }
            continue;
        }
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(trimmed);
    }
    end_table(&mut table, &mut blocks);
    if let Some(c) = code.take() {
        blocks.push(Block::Code(c.trim_end().to_string()));
    }
    flush(&mut paragraph, &mut blocks, &mut pictures);
    (blocks, pictures)
}

/// The text of a run of inlines, links by their words.
pub(crate) fn plain(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|i| match i {
            Inline::Text(t) => t.as_str(),
            Inline::Link { text, .. } => text.as_str(),
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// One line or paragraph as text and links. HTML tags, pictures and badges are left out
/// (pictures are listed apart, by their description); emphasis marks are taken off; text in
/// backticks is kept exactly as written.
fn inline(line: &str, base: &str) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut text = String::new();
    let push_text = |out: &mut Vec<Inline>, text: &mut String| {
        if !text.is_empty() {
            out.push(Inline::Text(std::mem::take(text)));
        }
    };
    let mut rest = line;
    while let Some(start) = rest.find(['<', '!', '[', '*', '_', '`']) {
        text.push_str(&rest[..start]);
        let tail = &rest[start..];
        if let Some(code) = tail.strip_prefix('`') {
            // Code in a line: kept exactly, `*.flatpak` included.
            match code.find('`') {
                Some(end) => {
                    text.push_str(&code[..end]);
                    rest = &code[end + 1..];
                }
                None => {
                    text.push('`');
                    rest = code;
                }
            }
        } else if tail.starts_with('<') {
            let end = tail.find('>');
            let inner = end.map(|e| &tail[1..e]);
            match (end, inner) {
                (Some(e), Some(url)) if url.starts_with("http://") || url.starts_with("https://") => {
                    push_text(&mut out, &mut text);
                    out.push(Inline::Link { text: url.to_string(), url: url.to_string() });
                    rest = &tail[e + 1..];
                }
                (Some(e), Some(tag)) if is_html_tag(tag) => rest = &tail[e + 1..],
                _ => {
                    text.push('<');
                    rest = &tail[1..];
                }
            }
        } else if tail.starts_with("![") {
            // A picture: listed apart, by its description.
            match link_end(&tail[1..]) {
                Some(end) => rest = &tail[1 + end..],
                None => {
                    text.push('!');
                    rest = &tail[1..];
                }
            }
        } else if tail.starts_with('[') {
            match (tail.find("]("), link_end(tail)) {
                (Some(close), Some(end)) => {
                    let words = plain(&inline(&tail[1..close], base));
                    let url = tail[close + 2..end - 1].split_whitespace().next().unwrap_or("").to_string();
                    let url = if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") || url.is_empty() || url.starts_with('#') {
                        url
                    } else {
                        format!("{}{}", base.replace("raw.githubusercontent.com", "github.com").replacen("/HEAD/", "/blob/HEAD/", 1), url.trim_start_matches("./"))
                    };
                    push_text(&mut out, &mut text);
                    if url.is_empty() || url.starts_with('#') {
                        text.push_str(&words);
                    } else {
                        out.push(Inline::Link { text: if words.is_empty() { url.clone() } else { words }, url });
                    }
                    rest = &tail[end..];
                }
                _ => {
                    text.push('[');
                    rest = &tail[1..];
                }
            }
        } else if tail.starts_with('!') {
            text.push('!');
            rest = &tail[1..];
        } else {
            // `*` or `_`: emphasis only when it hugs a word on one side and the run is closed
            // later; a lone `*` ("2 * 3") or `_` inside a word ("snake_case") stays.
            let mark = &tail[..1];
            let run = tail.chars().take_while(|c| c.to_string() == mark).count();
            let after = &tail[run..];
            let before_word = text.chars().last().is_some_and(char::is_alphanumeric);
            let opens = after.chars().next().is_some_and(|c| !c.is_whitespace()) && !before_word;
            let closes = text.chars().last().is_some_and(|c| !c.is_whitespace()) && !after.chars().next().is_some_and(char::is_alphanumeric);
            let closed_later = opens && after.contains(&mark.repeat(run));
            if closed_later || (closes && !opens) && run <= 3 && line.matches(&mark.repeat(run)).count() >= 2 {
                rest = after;
            } else {
                text.push_str(&tail[..run]);
                rest = after;
            }
        }
    }
    text.push_str(rest);
    push_text(&mut out, &mut text);
    for i in &mut out {
        if let Inline::Text(t) = i {
            *t = t.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&middot;", "·");
        }
    }
    out
}

/// Is `inner` (what's between `<` and `>`) an HTML tag, not a placeholder like `<ver>`?
fn is_html_tag(inner: &str) -> bool {
    const TAGS: [&str; 33] = [
        "a", "p", "img", "br", "div", "span", "picture", "source", "sub", "sup", "b", "i", "em", "strong", "h1", "h2", "h3", "h4", "h5", "h6",
        "details", "summary", "table", "tr", "td", "th", "ul", "ol", "li", "code", "pre", "kbd", "hr",
    ];
    if inner.starts_with("!--") {
        return true;
    }
    let name: String = inner.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    TAGS.contains(&name.as_str()) || name == "center" || name == "video" || name == "svg"
}

/// For `[text](url)` at the start of `s`, the index just past the `)`.
fn link_end(s: &str) -> Option<usize> {
    let close = s.find("](")?;
    let rest = &s[close + 2..];
    let end = rest.find(')')?;
    Some(close + 2 + end + 1)
}

/// Adds the pictures in `line` to `out` and returns the ones found here that aren't badges.
fn collect_pictures(line: &str, base: &str, out: &mut Vec<Picture>) -> Vec<Picture> {
    let resolve = |url: &str| {
        let url = url.trim().trim_matches('"');
        if url.starts_with("http://") || url.starts_with("https://") { url.to_string() } else { format!("{base}{}", url.trim_start_matches("./")) }
    };
    let mut found = Vec::new();
    // Markdown pictures.
    let mut rest = line;
    while let Some(start) = rest.find("![") {
        let tail = &rest[start + 2..];
        let (Some(close), Some(end)) = (tail.find("]("), tail.find(')')) else { break };
        if end > close {
            let alt = tail[..close].split_whitespace().collect::<Vec<_>>().join(" ");
            let url = tail[close + 2..end].split_whitespace().next().unwrap_or("");
            push_picture(out, &mut found, alt, resolve(url));
        }
        rest = &tail[end.max(close) + 1..];
    }
    // HTML <img src="…" alt="…">.
    let mut rest = line;
    while let Some(start) = rest.find("<img") {
        let tail = &rest[start..];
        let end = tail.find('>').unwrap_or(tail.len());
        let tag = &tail[..end];
        let attr = |name: &str| {
            let key = format!("{name}=\"");
            tag.find(&key).and_then(|i| tag[i + key.len()..].split('"').next()).map(str::to_string)
        };
        if let Some(src) = attr("src") {
            push_picture(out, &mut found, attr("alt").unwrap_or_default(), resolve(&src));
        }
        rest = &tail[end.min(tail.len())..];
        if rest.len() == tail.len() {
            break;
        }
    }
    found
}

/// Keeps screenshots; leaves out badges, logos and icons (shields.io and tiny brand images).
fn push_picture(out: &mut Vec<Picture>, found: &mut Vec<Picture>, alt: String, url: String) {
    let lower = url.to_lowercase();
    let badge = lower.contains("shields.io") || lower.contains("badge") || lower.ends_with(".svg") || lower.contains("logo") || lower.contains("icon");
    if !badge && !out.iter().any(|p| p.url == url) {
        out.push(Picture { alt: alt.clone(), url: url.clone() });
        found.push(Picture { alt, url });
    }
}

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
}

impl Doc {
    pub(crate) fn new(ui: &Ui) -> Self {
        let t = crate::theme::Tokens::get(ui.ctx());
        Self { text: String::new(), job: egui::text::LayoutJob::default(), links: Vec::new(), body: egui::TextStyle::Body.resolve(ui.style()), ink: t.ink, strong: t.ink_strong, muted: t.muted }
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
        let Doc { text, job, links, .. } = self;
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
        let name = name.to_string();
        ui.ctx().accesskit_node_builder(resp.id, |node| node.set_label(name));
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
mod tests {
    use super::*;

    const BASE: &str = "https://raw.githubusercontent.com/o/r/HEAD/";

    fn text(s: &str) -> Inline {
        Inline::Text(s.into())
    }

    #[test]
    fn reads_a_readme() {
        assert_eq!(plain(&inline("TagCraft-<ver>.flatpak and <b>bold</b>", BASE)), "TagCraft-<ver>.flatpak and bold");
        let md = "# ScanCraft\n\n<p align=\"center\"><img src=\"docs/shot.png\" alt=\"The main window\"></p>\n\nScanCraft scans **printed** pages.\nIt reads them [aloud](https://x).\n\n## What it does\n\n- Scan one page\n- Read aloud\n1. First\n\n```sh\ncargo build\n```\n![Badge](https://img.shields.io/x.svg)\n";
        let (blocks, pictures) = parse(md, BASE);
        assert_eq!(blocks[0], Block::Heading(1, "ScanCraft".into()));
        assert_eq!(blocks[1], Block::Image { alt: "The main window".into(), url: format!("{BASE}docs/shot.png") });
        assert_eq!(
            blocks[2],
            Block::Paragraph(vec![text("ScanCraft scans printed pages. It reads them "), Inline::Link { text: "aloud".into(), url: "https://x".into() }, text(".")])
        );
        assert_eq!(blocks[3], Block::Heading(2, "What it does".into()));
        assert_eq!(blocks[4], Block::Item { number: None, text: vec![text("Scan one page")] });
        assert_eq!(blocks[6], Block::Item { number: Some(1), text: vec![text("First")] });
        assert_eq!(blocks[7], Block::Code("cargo build".into()));
        assert_eq!(pictures, vec![Picture { alt: "The main window".into(), url: format!("{BASE}docs/shot.png") }]);
    }

    #[test]
    fn a_picture_described_over_several_lines_is_found_whole() {
        let md = "Intro.\n\n![The window: a tab,\nthe text \"Hello.\" and a status line\nreading Page 1.](docs/a.png)\n\nA print document.\n";
        let (blocks, pictures) = parse(md, BASE);
        assert_eq!(blocks[0], Block::Paragraph(vec![text("Intro.")]));
        assert!(matches!(&blocks[1], Block::Image { alt, .. } if alt.starts_with("The window: a tab, the text")));
        assert_eq!(blocks[2], Block::Paragraph(vec![text("A print document.")]));
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].url, format!("{BASE}docs/a.png"));
    }

    #[test]
    fn marks_and_hashes_that_are_text_stay() {
        assert_eq!(plain(&inline("Install `*.flatpak` files; 2 * 3 is 6; snake_case; *really* __bold__", BASE)), "Install *.flatpak files; 2 * 3 is 6; snake_case; really bold");
        let (blocks, _) = parse("#123 fixed\n\n#Title\n", BASE);
        assert_eq!(blocks, vec![Block::Paragraph(vec![text("#123 fixed")]), Block::Paragraph(vec![text("#Title")])]);
    }

    #[test]
    fn tables_and_relative_links() {
        let md = "| File | For |\n|---|:--|\n| a.flatpak | Linux |\n| b.exe | Windows |\n\nSee [the manual](docs/MANUAL.md).\n";
        let (blocks, _) = parse(md, BASE);
        assert_eq!(
            blocks[0],
            Block::Table { header: vec!["File".into(), "For".into()], rows: vec![vec!["a.flatpak".into(), "Linux".into()], vec!["b.exe".into(), "Windows".into()]] }
        );
        assert_eq!(
            blocks[1],
            Block::Paragraph(vec![text("See "), Inline::Link { text: "the manual".into(), url: "https://github.com/o/r/blob/HEAD/docs/MANUAL.md".into() }, text(".")])
        );
    }
}
