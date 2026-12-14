//! Colours and sizes, chosen to meet WCAG 2.2 AA in both themes: text 4.5:1 against every surface
//! it sits on (1.4.3), control borders, the focus ring and the progress fill 3:1 against the
//! background (1.4.11), and click targets at least 24×24 px (2.5.8). The tests check the ratios.

use egui::{Color32, CornerRadius, Stroke, Style, Theme, Visuals};

/// One theme's colours.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub background: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub button_border: Color32,
    pub focus: Color32,
    pub link: Color32,
    pub error: Color32,
    pub progress: Color32,
    pub progress_track: Color32,
    /// The main action's fill, and the text on it.
    pub primary: Color32,
    pub on_primary: Color32,
}

pub const DARK: Palette = Palette {
    background: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    panel: Color32::from_rgb(0x22, 0x22, 0x22),
    card: Color32::from_rgb(0x2a, 0x2a, 0x2a),
    text: Color32::from_rgb(0xf2, 0xf2, 0xf2),
    text_secondary: Color32::from_rgb(0xcc, 0xcc, 0xcc),
    button: Color32::from_rgb(0x3a, 0x3a, 0x3a),
    button_hover: Color32::from_rgb(0x4a, 0x4a, 0x4a),
    button_border: Color32::from_rgb(0xb8, 0xb8, 0xb8),
    focus: Color32::from_rgb(0xff, 0xd5, 0x4a),
    link: Color32::from_rgb(0x9c, 0xc3, 0xff),
    error: Color32::from_rgb(0xff, 0x9e, 0x96),
    progress: Color32::from_rgb(0x7f, 0xb6, 0xff),
    progress_track: Color32::from_rgb(0x3a, 0x3a, 0x3a),
    primary: Color32::from_rgb(0x9c, 0xc3, 0xff),
    on_primary: Color32::from_rgb(0x10, 0x10, 0x10),
};

pub const LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xff, 0xff, 0xff),
    panel: Color32::from_rgb(0xf5, 0xf5, 0xf5),
    card: Color32::from_rgb(0xfa, 0xfa, 0xfa),
    text: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    text_secondary: Color32::from_rgb(0x44, 0x44, 0x44),
    button: Color32::from_rgb(0xe9, 0xe9, 0xe9),
    button_hover: Color32::from_rgb(0xdc, 0xdc, 0xdc),
    button_border: Color32::from_rgb(0x59, 0x59, 0x59),
    focus: Color32::from_rgb(0x0b, 0x4f, 0xc0),
    link: Color32::from_rgb(0x0b, 0x4f, 0xc0),
    error: Color32::from_rgb(0xa8, 0x1e, 0x16),
    progress: Color32::from_rgb(0x0b, 0x4f, 0xc0),
    progress_track: Color32::from_rgb(0xdc, 0xdc, 0xdc),
    primary: Color32::from_rgb(0x0b, 0x4f, 0xc0),
    on_primary: Color32::from_rgb(0xff, 0xff, 0xff),
};

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
    }
}

/// Smallest click target edge, in points (2.5.8 asks for 24).
pub const TARGET: f32 = 32.0;
/// Width of the focus ring.
pub const FOCUS_WIDTH: f32 = 3.0;

fn visuals(theme: Theme) -> Visuals {
    let p = palette(theme);
    let mut v = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    v.override_text_color = Some(p.text);
    v.panel_fill = p.panel;
    v.window_fill = p.background;
    v.extreme_bg_color = p.background;
    v.faint_bg_color = p.card;
    v.hyperlink_color = p.link;
    v.error_fg_color = p.error;
    v.warn_fg_color = p.error;
    v.selection.bg_fill = p.progress;
    v.selection.stroke = Stroke::new(FOCUS_WIDTH, p.focus);
    let border = Stroke::new(1.5, p.button_border);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_stroke = border;
        w.fg_stroke = Stroke::new(1.5, p.text);
        w.corner_radius = CornerRadius::same(4);
    }
    v.widgets.inactive.bg_fill = p.button;
    v.widgets.inactive.weak_bg_fill = p.button;
    v.widgets.hovered.bg_fill = p.button_hover;
    v.widgets.hovered.weak_bg_fill = p.button_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(2.0, p.button_border);
    v.widgets.active.bg_fill = p.button_hover;
    v.widgets.active.weak_bg_fill = p.button_hover;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.button_border);
    v
}

fn style(theme: Theme, density: crate::settings::Density) -> Style {
    let mut s = Style { visuals: visuals(theme), ..Style::default() };
    let comfortable = density == crate::settings::Density::Comfortable;
    s.spacing.interact_size = egui::vec2(TARGET, if comfortable { TARGET } else { 26.0 });
    s.spacing.button_padding = if comfortable { egui::vec2(12.0, 6.0) } else { egui::vec2(8.0, 3.0) };
    s.spacing.item_spacing = if comfortable { egui::vec2(10.0, 8.0) } else { egui::vec2(8.0, 5.0) };
    // Tooltips stay put and are dismissed with Esc or by moving away (1.4.13).
    s.interaction.tooltip_delay = 0.4;
    s.interaction.show_tooltips_only_when_still = false;
    for (text_style, font) in s.text_styles.iter_mut() {
        font.size = match text_style {
            egui::TextStyle::Heading => 22.0,
            egui::TextStyle::Small => 13.0,
            _ => 16.0,
        };
    }
    s
}

/// Puts both themes in place, with the Mode and Density settings.
pub fn install(ctx: &egui::Context, settings: &crate::settings::Settings) {
    ctx.set_style_of(Theme::Dark, style(Theme::Dark, settings.density));
    ctx.set_style_of(Theme::Light, style(Theme::Light, settings.density));
    let preference = match settings.mode {
        crate::settings::Mode::System => egui::ThemePreference::System,
        crate::settings::Mode::Light => egui::ThemePreference::Light,
        crate::settings::Mode::Dark => egui::ThemePreference::Dark,
    };
    ctx.options_mut(|o| o.theme_preference = preference);
}

/// WCAG relative luminance.
pub fn luminance(c: Color32) -> f64 {
    let channel = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG contrast ratio between two colours (1 to 21).
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, p: Palette) {
        let surfaces = [("background", p.background), ("panel", p.panel), ("card", p.card)];
        for (s_name, s) in surfaces {
            for (t_name, t, min) in [
                ("text", p.text, 4.5),
                ("secondary text", p.text_secondary, 4.5),
                ("link", p.link, 4.5),
                ("error", p.error, 4.5),
                ("focus ring", p.focus, 3.0),
                ("button border", p.button_border, 3.0),
                ("progress", p.progress, 3.0),
            ] {
                let ratio = contrast(t, s);
                assert!(ratio >= min, "{name}: {t_name} on {s_name} is {ratio:.2}:1, needs {min}:1");
            }
        }
        for (b_name, b) in [("button", p.button), ("button hover", p.button_hover)] {
            let ratio = contrast(p.text, b);
            assert!(ratio >= 4.5, "{name}: text on {b_name} is {ratio:.2}:1");
            let ratio = contrast(p.focus, b);
            assert!(ratio >= 3.0, "{name}: focus ring on {b_name} is {ratio:.2}:1");
        }
        let ratio = contrast(p.progress, p.progress_track);
        assert!(ratio >= 3.0, "{name}: progress fill on its track is {ratio:.2}:1");
        let ratio = contrast(p.on_primary, p.primary);
        assert!(ratio >= 4.5, "{name}: text on the main button is {ratio:.2}:1");
        for (s_name, s) in [("background", p.background), ("card", p.card)] {
            let ratio = contrast(p.primary, s);
            assert!(ratio >= 3.0, "{name}: main button on {s_name} is {ratio:.2}:1");
        }
    }

    #[test]
    fn dark_theme_meets_aa() {
        check("dark", DARK);
    }

    #[test]
    fn light_theme_meets_aa() {
        check("light", LIGHT);
    }

    #[test]
    fn contrast_math() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.01);
    }
}
