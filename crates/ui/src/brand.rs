//! The header's BLINDCRAFT logo, in the style chosen in Settings › Appearance (ArtCraft
//! Launcher's six logo styles, MIT OR Apache-2.0, see ATTRIBUTION.md). ArtCraft's logo is its
//! trademark, so ours is set in Figtree: bold capitals, the "B" standing for ArtCraft's "A".
//!
//! Colours are theme tokens only, so light and dark both recolour every style. The logo is a
//! logotype, so WCAG 1.4.3 does not set its contrast; the accent ink is used anyway, so the "B"
//! keeps 4.5:1 on the header.

use egui::{CornerRadius, Rect, Ui, Vec2, vec2};

use crate::settings::LogoStyle;
use crate::theme::{self, Tokens};

/// The wordmark's text size in the header.
const WORDMARK_SIZE: f32 = 20.0;
/// The side of the square the "B" alone is drawn in.
pub const MARK: f32 = 28.0;

fn letter_format(size: f32, color: egui::Color32, spacing: f32) -> egui::TextFormat {
    egui::TextFormat { font_id: egui::FontId::new(size, theme::bold()), color, extra_letter_spacing: spacing, ..Default::default() }
}

/// (colour of the "B", colour of the other letters) for `style`.
fn inks(style: LogoStyle, t: &Tokens) -> (egui::Color32, egui::Color32) {
    match style {
        LogoStyle::AccentB => (t.accent_ink, t.ink_strong),
        LogoStyle::Wordmark | LogoStyle::Mark => (t.ink_strong, t.ink_strong),
        LogoStyle::AccentWordmark | LogoStyle::AccentMark => (t.accent_ink, t.accent_ink),
        LogoStyle::Tile => (t.top_bar, t.top_bar),
    }
}

fn wordmark_galley(ui: &Ui, style: LogoStyle, t: &Tokens) -> std::sync::Arc<egui::Galley> {
    let (b, rest) = inks(style, t);
    let mut job = egui::text::LayoutJob::default();
    job.append("B", 0.0, letter_format(WORDMARK_SIZE, b, 1.2));
    job.append("LINDCRAFT", 0.0, letter_format(WORDMARK_SIZE, rest, 1.2));
    ui.painter().layout_job(job)
}

/// The room `style` takes.
pub fn size(ui: &Ui, style: LogoStyle) -> Vec2 {
    if style.has_letters() { wordmark_galley(ui, style, &Tokens::get(ui.ctx())).size() } else { Vec2::splat(MARK) }
}

/// Paints `style` into `rect`, which is [`size`] for the same style (or smaller: a wordmark
/// that doesn't fit is scaled down).
pub fn paint(ui: &Ui, style: LogoStyle, rect: Rect, t: &Tokens) {
    if style.has_letters() {
        let natural = wordmark_galley(ui, style, t);
        let scale = (rect.width() / natural.size().x).min(rect.height() / natural.size().y).min(1.0);
        let galley = if scale < 0.999 {
            let (b, rest) = inks(style, t);
            let mut job = egui::text::LayoutJob::default();
            job.append("B", 0.0, letter_format(WORDMARK_SIZE * scale, b, 1.2 * scale));
            job.append("LINDCRAFT", 0.0, letter_format(WORDMARK_SIZE * scale, rest, 1.2 * scale));
            ui.painter().layout_job(job)
        } else {
            natural
        };
        let at = rect.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, t.ink_strong);
        return;
    }
    let (b, _) = inks(style, t);
    let side = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let text_size = if style == LogoStyle::Tile {
        ui.painter().rect_filled(square, CornerRadius::same((side * 0.21).round() as u8), t.accent);
        side * 0.62
    } else {
        side * 0.8
    };
    let galley = ui.painter().layout_no_wrap("B".to_owned(), egui::FontId::new(text_size, theme::bold()), b);
    let at = square.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, b);
}

/// A logo tile's size for Settings: room for the wordmark with some air round it.
pub fn tile_stage(ui: &Ui) -> Vec2 {
    let word = size(ui, LogoStyle::AccentB);
    vec2(word.x + 24.0, MARK + 28.0)
}
