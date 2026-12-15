//! Just enough Markdown for READMEs and release notes: headings, paragraphs, lists, pictures
//! (with their alt text) and links, drawn as real headings and wrapped text.

use egui::Ui;

use crate::a11y;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    Heading(usize, String),
    Paragraph(String),
    Item(String),
    Code(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picture {
    pub alt: String,
    pub url: String,
}

/// Blocks and pictures of a Markdown text. Relative picture addresses are resolved against
/// `base` (`https://raw.githubusercontent.com/<repo>/HEAD/`).
pub(crate) fn parse(text: &str, base: &str) -> (Vec<Block>, Vec<Picture>) {
    let mut blocks = Vec::new();
    let mut pictures = Vec::new();
    let mut paragraph = String::new();
    let mut code: Option<String> = None;
    // A paragraph is kept as written until it ends, so a picture whose description runs over
    // several lines is still found whole, and left out of the text.
    let flush = |paragraph: &mut String, blocks: &mut Vec<Block>, pictures: &mut Vec<Picture>| {
        collect_pictures(paragraph, base, pictures);
        let p = clean_inline(paragraph).split_whitespace().collect::<Vec<_>>().join(" ");
        if !p.is_empty() {
            blocks.push(Block::Paragraph(p));
        }
        paragraph.clear();
    };
    for raw in text.lines() {
        if raw.trim_start().starts_with("```") {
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
        let line = clean_inline(raw);
        let trimmed = line.trim();
        if raw.trim().is_empty() {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            continue;
        }
        if trimmed.starts_with('#') {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            collect_pictures(raw, base, &mut pictures);
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            let title = trimmed[level..].trim().to_string();
            if !title.is_empty() {
                blocks.push(Block::Heading(level.min(6), title));
            }
            continue;
        }
        let item = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
            .map(str::to_string)
            .or_else(|| {
                let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
                (digits > 0 && trimmed[digits..].starts_with(". ")).then(|| trimmed[digits + 2..].to_string())
            });
        if let Some(item) = item {
            flush(&mut paragraph, &mut blocks, &mut pictures);
            collect_pictures(raw, base, &mut pictures);
            blocks.push(Block::Item(item));
            continue;
        }
        if trimmed.starts_with('|') || trimmed.chars().all(|c| matches!(c, '-' | '|' | ':' | ' ')) {
            // Tables and rules: kept as plain lines.
            flush(&mut paragraph, &mut blocks, &mut pictures);
            collect_pictures(raw, base, &mut pictures);
            let cells: Vec<&str> = trimmed.split('|').map(str::trim).filter(|c| !c.is_empty() && !c.chars().all(|ch| ch == '-' || ch == ':')).collect();
            if !cells.is_empty() {
                blocks.push(Block::Paragraph(cells.join(" · ")));
            }
            continue;
        }
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(raw.trim());
    }
    flush(&mut paragraph, &mut blocks, &mut pictures);
    (blocks, pictures)
}

/// Removes HTML tags, picture syntax, link syntax, emphasis and badges from one line.
fn clean_inline(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find(['<', '!', '[', '*', '`']) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        if tail.starts_with('<') {
            match tail.find('>').filter(|end| is_html_tag(&tail[1..*end])) {
                Some(end) => rest = &tail[end + 1..],
                None => {
                    out.push('<');
                    rest = &tail[1..];
                }
            }
        } else if tail.starts_with("![") {
            // A picture: dropped from the text (it's in the gallery with its description).
            match link_end(&tail[1..]) {
                Some(end) => rest = &tail[1 + end..],
                None => {
                    out.push('!');
                    rest = &tail[1..];
                }
            }
        } else if tail.starts_with('[') {
            match (tail.find("]("), link_end(tail)) {
                (Some(close), Some(end)) => {
                    out.push_str(&clean_inline(&tail[1..close]));
                    rest = &tail[end..];
                }
                _ => {
                    out.push('[');
                    rest = &tail[1..];
                }
            }
        } else if tail.starts_with('*') || tail.starts_with('`') {
            rest = &tail[1..];
        } else {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&middot;", "·")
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

fn collect_pictures(line: &str, base: &str, out: &mut Vec<Picture>) {
    let resolve = |url: &str| {
        let url = url.trim().trim_matches('"');
        if url.starts_with("http://") || url.starts_with("https://") { url.to_string() } else { format!("{base}{}", url.trim_start_matches("./")) }
    };
    // Markdown pictures.
    let mut rest = line;
    while let Some(start) = rest.find("![") {
        let tail = &rest[start + 2..];
        let (Some(close), Some(end)) = (tail.find("]("), tail.find(')')) else { break };
        if end > close {
            let alt = tail[..close].trim().to_string();
            let url = tail[close + 2..end].split_whitespace().next().unwrap_or("");
            push_picture(out, alt, resolve(url));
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
            push_picture(out, attr("alt").unwrap_or_default(), resolve(&src));
        }
        rest = &tail[end.min(tail.len())..];
        if rest.len() == tail.len() {
            break;
        }
    }
}

/// Keeps screenshots; leaves out badges, logos and icons (shields.io and tiny brand images).
fn push_picture(out: &mut Vec<Picture>, alt: String, url: String) {
    let lower = url.to_lowercase();
    let badge = lower.contains("shields.io") || lower.contains("badge") || lower.ends_with(".svg") || lower.contains("logo") || lower.contains("icon");
    if !badge && !out.iter().any(|p| p.url == url) {
        out.push(Picture { alt, url });
    }
}

/// Draws blocks, with headings shifted so the text's top level sits at `top_level`.
pub(crate) fn show(ui: &mut Ui, blocks: &[Block], top_level: usize) {
    let min = blocks.iter().filter_map(|b| if let Block::Heading(l, _) = b { Some(*l) } else { None }).min().unwrap_or(1);
    for block in blocks {
        match block {
            Block::Heading(level, text) => {
                ui.add_space(4.0);
                a11y::heading(ui, text, (top_level + level - min).min(6));
            }
            Block::Paragraph(text) => {
                a11y::text(ui, text);
            }
            Block::Item(text) => {
                a11y::text(ui, format!("• {text}"));
            }
            Block::Code(text) => {
                a11y::text(ui, egui::RichText::new(text).monospace());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_readme() {
        assert_eq!(clean_inline("TagCraft-<ver>.flatpak and <b>bold</b>"), "TagCraft-<ver>.flatpak and bold");
        let text = "# ScanCraft\n\n<p align=\"center\"><img src=\"docs/shot.png\" alt=\"The main window\"></p>\n\nScanCraft scans **printed** pages.\nIt reads them [aloud](https://x).\n\n## What it does\n\n- Scan one page\n- Read aloud\n1. First\n\n```sh\ncargo build\n```\n![Badge](https://img.shields.io/x.svg)\n";
        let (blocks, pictures) = parse(text, "https://raw.githubusercontent.com/o/r/HEAD/");
        assert_eq!(blocks[0], Block::Heading(1, "ScanCraft".into()));
        assert_eq!(blocks[1], Block::Paragraph("ScanCraft scans printed pages. It reads them aloud.".into()));
        assert_eq!(blocks[2], Block::Heading(2, "What it does".into()));
        assert_eq!(blocks[3], Block::Item("Scan one page".into()));
        assert_eq!(blocks[5], Block::Item("First".into()));
        assert_eq!(blocks[6], Block::Code("cargo build".into()));
        assert_eq!(pictures, vec![Picture { alt: "The main window".into(), url: "https://raw.githubusercontent.com/o/r/HEAD/docs/shot.png".into() }]);
    }

    #[test]
    fn a_picture_described_over_several_lines_is_left_out_of_the_text() {
        let text = "Intro.\n\n![The window: a tab,\nthe text \"Hello.\" and a status line\nreading Page 1.](docs/a.png)\n\nA print document.\n";
        let (blocks, pictures) = parse(text, "https://raw.githubusercontent.com/o/r/HEAD/");
        assert_eq!(blocks, vec![Block::Paragraph("Intro.".into()), Block::Paragraph("A print document.".into())]);
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].url, "https://raw.githubusercontent.com/o/r/HEAD/docs/a.png");
        assert!(pictures[0].alt.starts_with("The window: a tab, the text"), "{:?}", pictures[0].alt);
    }
}
