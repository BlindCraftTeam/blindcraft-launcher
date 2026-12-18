//! Colours, type and sizes, following ArtCraft Launcher's design (its `theme.rs` and `density.rs`,
//! MIT OR Apache-2.0, see ATTRIBUTION.md): the launcher palette in light and dark, Figtree, square
//! controls and two densities.
//!
//! Accessibility changes from ArtCraft's values, each checked by the tests below:
//! - `faint` is a little darker in light and lighter in dark, so faint text reads at 4.5:1 (1.4.3).
//! - Every text colour reads at 4.5:1 and the focus ring at 3:1 on every surface it sits on
//!   (1.4.3, 1.4.11). Click targets stay at least 24 × 24 (2.5.8).

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Stroke, TextStyle, Theme, Visuals};

/// The colour tokens of one appearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    /// Window canvas.
    pub bg: Color32,
    /// Wells, unselected tabs and row hovers.
    pub sunken: Color32,
    /// Body text.
    pub ink: Color32,
    /// Headings.
    pub ink_strong: Color32,
    /// Secondary text.
    pub muted: Color32,
    /// Labels and tertiary text.
    pub faint: Color32,
    /// Hairlines.
    pub line: Color32,
    /// Outlined buttons and stronger rules.
    pub line_strong: Color32,
    pub table_divider: Color32,
    pub table_header: Color32,
    pub table_action: Color32,
    pub table_action_border: Color32,
    pub table_update: Color32,
    pub table_update_border: Color32,
    pub table_outline: Color32,
    pub context_surface: Color32,
    pub consent_action: Color32,
    /// The brand blue, for surfaces.
    pub accent: Color32,
    /// The brand blue, for text and icons.
    pub accent_ink: Color32,
    pub invert_bg: Color32,
    pub invert_fg: Color32,
    /// Panels, cards and the table.
    pub surface: Color32,
    pub top_bar: Color32,
    pub control: Color32,
    pub popover: Color32,
    pub hover: Color32,
    pub hover_border: Color32,
    pub pressed: Color32,
    pub focus: Color32,
    pub segment_selected: Color32,
    pub border_top_bar_edge: Color32,
    pub table_row_hover: Color32,
    pub menu_item_hover: Color32,
    pub toggle_track_on: Color32,
    pub toggle_track_off: Color32,
    pub toggle_knob: Color32,
    pub card_hover_border: Color32,
    pub danger_hover: Color32,
    pub danger_border: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    /// Text on `accent` and `consent_action` fills.
    pub on_accent: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const fn pick(dark: bool, dark_rgb: u32, light_rgb: u32) -> Color32 {
    hex(if dark { dark_rgb } else { light_rgb })
}

impl Tokens {
    pub const DARK: Self = Self::for_appearance(true);
    pub const LIGHT: Self = Self::for_appearance(false);

    const fn for_appearance(dark: bool) -> Self {
        Self {
            dark,
            bg: pick(dark, 0x0d0e11, 0xf5f6f8),
            sunken: pick(dark, 0x161920, 0xf7f8fa),
            ink: pick(dark, 0xf2f3f5, 0x1a1d24),
            ink_strong: pick(dark, 0xf2f3f5, 0x1a1d24),
            muted: pick(dark, 0xa0a3ac, 0x5b5f69),
            // ArtCraft: 0x6e7380 dark, 0x7b818e light. Changed for 4.5:1 text contrast (1.4.3).
            faint: pick(dark, 0x8a909c, 0x676c78),
            line: pick(dark, 0x2b3039, 0xd3d8e2),
            // Control edges (fields, buttons): at least 3:1 on every surface (1.4.11).
            line_strong: pick(dark, 0x657082, 0x7f8899),
            table_divider: pick(dark, 0x222630, 0xe7ebf1),
            table_header: pick(dark, 0x181b22, 0xf7f8fa),
            table_action: pick(dark, 0x181b22, 0xffffff),
            table_action_border: pick(dark, 0x333947, 0xcfd5e0),
            table_update: pick(dark, 0x1c2130, 0xf2f5fc),
            table_update_border: pick(dark, 0x3f4c6e, 0xb8c6e8),
            table_outline: pick(dark, 0x2b3039, 0xd6dbe4),
            context_surface: pick(dark, 0x111318, 0xfafbfc),
            consent_action: pick(dark, 0x4f5eff, 0x3b55e6),
            accent: pick(dark, 0x5468ff, 0x3b55e6),
            accent_ink: pick(dark, 0x8ea2ff, 0x2a44b8),
            invert_bg: pick(dark, 0xffffff, 0x101014),
            invert_fg: pick(dark, 0x0b0b0c, 0xf2f1ee),
            surface: pick(dark, 0x14161b, 0xffffff),
            top_bar: pick(dark, 0x111216, 0xffffff),
            control: pick(dark, 0x1b1f27, 0xf7f8fa),
            popover: pick(dark, 0x151820, 0xffffff),
            hover: pick(dark, 0x222733, 0xeef1f6),
            hover_border: pick(dark, 0x525d70, 0xaeb7c8),
            pressed: pick(dark, 0x161922, 0xe4e8f0),
            focus: pick(dark, 0x8ea2ff, 0x3b55e6),
            segment_selected: pick(dark, 0x1e222d, 0xffffff),
            border_top_bar_edge: pick(dark, 0x292e37, 0xe1e5ec),
            table_row_hover: pick(dark, 0x181b22, 0xf8f9fb),
            menu_item_hover: pick(dark, 0x1f2430, 0xf0f3f8),
            toggle_track_on: pick(dark, 0x5468ff, 0x3b55e6),
            // The off switch's track: at least 3:1 on the surfaces it sits on (1.4.11).
            toggle_track_off: pick(dark, 0x657082, 0x858e9e),
            toggle_knob: pick(dark, 0xf2f3f5, 0xffffff),
            card_hover_border: pick(dark, 0x3a4252, 0xb8c1d1),
            danger_hover: pick(dark, 0x2a181c, 0xfdf2f3),
            danger_border: pick(dark, 0x6b2e37, 0xe5b4bc),
            good: pick(dark, 0x3fd6b8, 0x0a7563),
            warn: pick(dark, 0xffbe4f, 0x9a6100),
            bad: pick(dark, 0xf58f99, 0xb42335),
            on_accent: hex(0xffffff),
        }
    }

    /// High contrast: the system's contrast theme colours when it gives them (Windows), or
    /// Windows' own High Contrast Black or White. Every text, edge and the focus ring is the
    /// theme's text or highlight colour on its window colour; nothing is shaded or faint
    /// (Section 508 503.2; WCAG 1.4.3, 1.4.11).
    pub fn high_contrast(dark: bool, system: Option<blindcraft_native::appearance::SystemColors>) -> Self {
        let c = |rgb: [u8; 3]| Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let (window, text, highlight, highlight_text, link, button_face) = match system {
            Some(s) => (c(s.window), c(s.window_text), c(s.highlight), c(s.highlight_text), c(s.hot_track), c(s.button_face)),
            // High Contrast Black.
            None if dark => (hex(0x000000), hex(0xffffff), hex(0x1aebff), hex(0x000000), hex(0xffff00), hex(0x000000)),
            // High Contrast White.
            None => (hex(0xffffff), hex(0x000000), hex(0x37006e), hex(0xffffff), hex(0x00009f), hex(0xffffff)),
        };
        Self {
            dark: luminance(window) < 0.5,
            bg: window,
            sunken: window,
            ink: text,
            ink_strong: text,
            muted: text,
            faint: text,
            line: text,
            line_strong: text,
            table_divider: text,
            table_header: window,
            table_action: button_face,
            table_action_border: text,
            table_update: window,
            table_update_border: highlight,
            table_outline: text,
            context_surface: window,
            consent_action: highlight,
            accent: highlight,
            accent_ink: link,
            invert_bg: text,
            invert_fg: window,
            surface: window,
            top_bar: window,
            control: button_face,
            popover: window,
            hover: window,
            hover_border: highlight,
            pressed: window,
            focus: highlight,
            segment_selected: window,
            border_top_bar_edge: text,
            table_row_hover: window,
            menu_item_hover: window,
            toggle_track_on: highlight,
            toggle_track_off: text,
            toggle_knob: window,
            card_hover_border: highlight,
            danger_hover: window,
            danger_border: text,
            good: text,
            warn: text,
            bad: text,
            on_accent: highlight_text,
        }
    }

    /// The colours in use: high contrast when the system has it on, else the mode's.
    pub fn get(ctx: &egui::Context) -> Self {
        let theme = ctx.theme();
        ctx.data(|d| d.get_temp::<Self>(high_contrast_id(theme))).unwrap_or_else(|| Self::of(theme))
    }

    pub fn of(theme: Theme) -> Self {
        if theme == Theme::Dark { Self::DARK } else { Self::LIGHT }
    }

    pub fn hairline(&self) -> Stroke {
        Stroke::new(1.0, self.line)
    }

    /// Every surface text is drawn on.
    pub fn text_surfaces(&self) -> [(&'static str, Color32); 8] {
        [
            ("bg", self.bg),
            ("sunken", self.sunken),
            ("surface", self.surface),
            ("top bar", self.top_bar),
            ("control", self.control),
            ("table header", self.table_header),
            ("context surface", self.context_surface),
            ("popover", self.popover),
        ]
    }
}

/// `c` at `alpha` (0–1), for tinted washes.
pub fn tint(c: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// The shadow under menus and dialogs.
pub fn shadow(t: &Tokens) -> egui::epaint::Shadow {
    egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if t.dark { 140 } else { 36 }) }
}

/// The dim over the page behind a modal panel.
pub fn scrim(t: &Tokens) -> Color32 {
    if t.dark { tint(Color32::from_rgb(7, 8, 11), 0.72) } else { tint(Color32::from_rgb(18, 22, 31), 0.42) }
}

// ---- sizes ---------------------------------------------------------------------------------------

/// Uppercase table and metadata labels.
pub const HUD_SIZE: f32 = 11.0;
pub const HUD_SPACING: f32 = 0.6;
pub const BUTTON_SIZE: f32 = 13.0;
pub const BODY_SIZE: f32 = 13.0;
/// Padding inside the page and the details panel.
pub const PAD: f32 = 24.0;
pub const COLUMN_GAP: f32 = 32.0;
/// From this width the details panel reads in two columns.
pub const PAGE_COLUMNS_FROM: f32 = 900.0;
/// An app page's name.
pub const PAGE_TITLE: f32 = 32.0;
pub const DIALOG_TITLE: f32 = 22.0;
/// Room round each footer logo and the gap between their targets.
pub const ICON_LINK_PAD: f32 = 6.0;
pub const ICON_LINK_GAP: f32 = 2.0;
/// Smallest click target edge in the old layout, kept for screens not yet restyled.
pub const TARGET: f32 = 32.0;
/// Width of the focus ring.
pub const FOCUS_WIDTH: f32 = 2.0;

/// How much room controls, rows and boxes get (Settings > Appearance: Comfortable or Compact).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Density {
    pub compact: bool,
    /// Buttons, inputs and tab cells.
    pub control_h: f32,
    /// Buttons in a table row.
    pub table_control_h: f32,
    /// What a control with a height of its own is shorter by.
    pub control_trim: f32,
    /// What a fixed row is shorter by.
    pub row_trim: f32,
    pub item_spacing: egui::Vec2,
    pub button_padding: egui::Vec2,
    pub box_margin: egui::Margin,
}

impl Density {
    pub const COMFORTABLE: Self = Self {
        compact: false,
        control_h: 34.0,
        table_control_h: 30.0,
        control_trim: 0.0,
        row_trim: 0.0,
        item_spacing: egui::vec2(8.0, 6.0),
        button_padding: egui::vec2(12.0, 6.0),
        box_margin: egui::Margin::symmetric(14, 12),
    };
    pub const COMPACT: Self = Self {
        compact: true,
        control_h: 28.0,
        table_control_h: 26.0,
        control_trim: 6.0,
        row_trim: 10.0,
        item_spacing: egui::vec2(6.0, 4.0),
        button_padding: egui::vec2(10.0, 4.0),
        box_margin: egui::Margin::symmetric(12, 8),
    };

    pub fn of(compact: bool) -> Self {
        if compact { Self::COMPACT } else { Self::COMFORTABLE }
    }

    pub fn get(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(density_id())).unwrap_or(Self::COMFORTABLE)
    }
}

fn density_id() -> egui::Id {
    egui::Id::unique("launcher-density")
}

/// Height of buttons, inputs and tab cells.
pub fn control_h(ui: &egui::Ui) -> f32 {
    Density::get(ui.ctx()).control_h
}

/// Height of the buttons in a table row.
pub fn table_control_h(ui: &egui::Ui) -> f32 {
    Density::get(ui.ctx()).table_control_h
}

/// A control with a height of its own (`comfortable` is its Comfortable height).
pub fn sized(ui: &egui::Ui, comfortable: f32) -> f32 {
    comfortable - Density::get(ui.ctx()).control_trim
}

/// A fixed row (`comfortable` is its Comfortable height).
pub fn row_h(ui: &egui::Ui, comfortable: f32) -> f32 {
    comfortable - Density::get(ui.ctx()).row_trim
}

fn visuals(t: &Tokens) -> Visuals {
    let mut v = if t.dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = t.bg;
    v.disabled_alpha = 0.45;
    v.window_fill = t.popover;
    v.extreme_bg_color = t.sunken;
    v.text_edit_bg_color = Some(t.sunken);
    v.faint_bg_color = t.sunken;
    v.code_bg_color = t.sunken;
    v.window_stroke = Stroke::new(1.0, t.line_strong);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_shadow = shadow(t);
    v.popup_shadow = shadow(t);
    v.override_text_color = Some(t.ink);
    v.hyperlink_color = t.accent_ink;
    v.selection.bg_fill = t.accent;
    v.selection.stroke = Stroke::new(1.0, t.on_accent);
    v.warn_fg_color = t.warn;
    v.error_fg_color = t.bad;
    for (w, fill, stroke, fg) in [
        (&mut v.widgets.noninteractive, t.bg, t.line, t.muted),
        (&mut v.widgets.inactive, t.control, t.line_strong, t.ink),
        (&mut v.widgets.hovered, t.hover, t.hover_border, t.ink_strong),
        (&mut v.widgets.active, t.pressed, t.accent, t.ink_strong),
        (&mut v.widgets.open, t.segment_selected, t.line_strong, t.ink_strong),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.corner_radius = CornerRadius::ZERO;
        w.fg_stroke = Stroke::new(1.0, fg);
        w.expansion = 0.0;
    }
    v
}

fn high_contrast_id(theme: Theme) -> egui::Id {
    egui::Id::unique(("launcher-high-contrast", theme == Theme::Dark))
}

fn look_id() -> egui::Id {
    egui::Id::unique("launcher-system-look")
}

/// The system's appearance settings, as last read.
pub fn system_look(ctx: &egui::Context) -> blindcraft_native::appearance::SystemLook {
    ctx.data(|d| d.get_temp(look_id())).unwrap_or_default()
}

fn style(theme: Theme, density: &Density, tokens: &Tokens, caret: Option<f32>) -> egui::Style {
    let mut s = egui::Style { visuals: visuals(tokens), ..egui::Style::default() };
    // The text cursor as thick as the system sets it (Section 508 503.2, focus cursor).
    if let Some(width) = caret {
        s.visuals.text_cursor.stroke.width = width;
    }
    let _ = theme;
    s.spacing.item_spacing = density.item_spacing;
    s.spacing.button_padding = density.button_padding;
    s.spacing.interact_size.y = density.control_h;
    s.spacing.icon_spacing = 10.0;
    s.spacing.menu_margin = egui::Margin::same(4);
    s.spacing.window_margin = egui::Margin::same(4);
    // Tooltips stay put and are dismissed with Esc or by moving away (1.4.13).
    s.interaction.tooltip_delay = 0.5;
    s.interaction.show_tooltips_only_when_still = false;
    s.text_styles = [
        (TextStyle::Heading, FontId::new(24.0, bold())),
        (TextStyle::Body, FontId::new(BODY_SIZE, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(BUTTON_SIZE, semibold())),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    s
}

/// Puts both appearances and the density in place, with the Mode and Density settings and the
/// system's high contrast and text cursor (`look`, also kept for [`system_look`]).
pub fn install(ctx: &egui::Context, settings: &crate::settings::Settings, look: &blindcraft_native::appearance::SystemLook) {
    let density = Density::of(settings.density == crate::settings::Density::Compact);
    ctx.data_mut(|d| {
        d.insert_temp(density_id(), density);
        d.insert_temp(look_id(), look.clone());
    });
    for theme in [Theme::Dark, Theme::Light] {
        let tokens = match &look.high_contrast {
            Some(colours) => {
                let hc = Tokens::high_contrast(theme == Theme::Dark, *colours);
                ctx.data_mut(|d| d.insert_temp(high_contrast_id(theme), hc));
                hc
            }
            None => {
                ctx.data_mut(|d| d.remove::<Tokens>(high_contrast_id(theme)));
                Tokens::of(theme)
            }
        };
        ctx.set_style_of(theme, style(theme, &density, &tokens, look.caret_width));
    }
    let preference = match settings.mode {
        crate::settings::Mode::System => egui::ThemePreference::System,
        crate::settings::Mode::Light => egui::ThemePreference::Light,
        crate::settings::Mode::Dark => egui::ThemePreference::Dark,
    };
    ctx.options_mut(|o| o.theme_preference = preference);
}

/// Installs Figtree (four weights) ahead of egui's own fonts, and the SVG and image loaders.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions(None));
    egui_extras::install_image_loaders(ctx);
}

/// Uses the system's interface font (`Some`) or Figtree (`None`) for all text (Section 508
/// 503.2, font type). Figtree stays behind it for any character the system font lacks.
pub fn use_font(ctx: &egui::Context, system: Option<&std::path::Path>) {
    let bytes = system.and_then(|p| match std::fs::read(p) {
        Ok(b) => Some(b),
        Err(e) => {
            blindcraft_native::log::line(format!("font: {} not read: {e}", p.display()));
            None
        }
    });
    ctx.set_fonts(font_definitions(bytes));
}

const FIGTREE: &[u8] = include_bytes!("../../../assets/fonts/Figtree-Variable.ttf");

/// Figtree 500.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

/// Figtree 600.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Figtree 700.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn font_definitions(system: Option<Vec<u8>>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(bytes) = system {
        fonts.font_data.insert("System".to_owned(), Arc::new(FontData::from_owned(bytes)));
    }
    for (name, weight, family) in [
        ("Figtree", 400.0, FontFamily::Proportional),
        ("Figtree-Medium", 500.0, medium()),
        ("Figtree-SemiBold", 600.0, semibold()),
        ("Figtree-Bold", 700.0, bold()),
    ] {
        let coords = VariationCoords::new([(*b"wght", weight)]);
        let face = FontData::from_static(FIGTREE).tweak(FontTweak { coords, ..Default::default() });
        fonts.font_data.insert(name.to_owned(), Arc::new(face));
        let mut stack = vec![name.to_owned()];
        stack.extend(fallback.iter().cloned());
        if fonts.font_data.contains_key("System") {
            stack.insert(0, "System".to_owned());
        }
        fonts.families.insert(family, stack);
    }
    // The system's fonts for Chinese, Arabic, Thai and other scripts, last, for the characters
    // none of the fonts above has.
    for font in crate::script_fonts::fonts() {
        fonts.font_data.insert(font.name.clone(), font.data.clone());
        for stack in fonts.families.values_mut() {
            stack.push(font.name.clone());
        }
    }
    fonts
}

// ---- the old palette, for screens not yet restyled ---------------------------------------------

/// One theme's colours, in the names the older screens use. Built from [`Tokens`].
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
    pub primary: Color32,
    pub on_primary: Color32,
}

pub fn palette(theme: Theme) -> Palette {
    let t = Tokens::of(theme);
    Palette {
        background: t.surface,
        panel: t.bg,
        card: t.surface,
        text: t.ink,
        text_secondary: t.muted,
        button: t.control,
        button_hover: t.hover,
        button_border: t.line_strong,
        focus: t.focus,
        link: t.accent_ink,
        error: t.bad,
        progress: t.accent,
        progress_track: t.line,
        primary: t.consent_action,
        on_primary: t.on_accent,
    }
}

// ---- contrast ------------------------------------------------------------------------------------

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

/// `color` made darker (on a light page) or lighter (on a dark one), in small steps, until it reads
/// at `ratio` on every one of `surfaces`. An app's own colour keeps its hue this way (1.4.3).
pub fn readable(color: Color32, surfaces: &[Color32], ratio: f64, dark: bool) -> Color32 {
    let mut c = color;
    for _ in 0..64 {
        if surfaces.iter().all(|s| contrast(c, *s) >= ratio) {
            return c;
        }
        let step = |v: u8| if dark { v.saturating_add(((255 - u16::from(v)) / 10 + 1) as u8) } else { v.saturating_sub(v / 10 + 1) };
        c = Color32::from_rgb(step(c.r()), step(c.g()), step(c.b()));
    }
    c
}

/// The main colour of an app icon: the average of its clearly coloured, opaque pixels, weighted by
/// how colourful each is. `None` for a grey or empty picture.
pub fn icon_colour(image: &egui::ColorImage) -> Option<Color32> {
    let (mut r, mut g, mut b, mut weight) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for p in &image.pixels {
        let [pr, pg, pb, pa] = p.to_srgba_unmultiplied();
        if pa < 200 {
            continue;
        }
        let max = f64::from(pr.max(pg).max(pb));
        let min = f64::from(pr.min(pg).min(pb));
        if max < 40.0 || max > 250.0 && min > 230.0 {
            continue;
        }
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        if saturation < 0.3 {
            continue;
        }
        r += f64::from(pr) * saturation;
        g += f64::from(pg) * saturation;
        b += f64::from(pb) * saturation;
        weight += saturation;
    }
    (weight > 0.0).then(|| Color32::from_rgb((r / weight) as u8, (g / weight) as u8, (b / weight) as u8))
}

/// The colour an app's name and version take: its icon's colour, darkened or lightened until it
/// reads at 4.5:1 on the cards, the table and its hovered row (1.4.3); the brand blue when the
/// icon gives none.
pub fn app_ink(t: &Tokens, icon: Option<Color32>) -> Color32 {
    icon.map_or(t.accent_ink, |c| readable(c, &[t.surface, t.bg, t.table_row_hover, t.hover], 4.5, t.dark))
}

#[cfg(test)]
mod tests {

    /// Release notes with emoji (ONLYOFFICE's "What's new in version 10.0 🚀", "Features you'll
    /// love ✨") draw them, in every face the launcher uses, instead of a box.
    #[test]
    fn release_note_emoji_have_glyphs() {
        let ctx = egui::Context::default();
        ctx.set_fonts(font_definitions(None));
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        for family in [FontFamily::Proportional, medium(), semibold(), bold()] {
            let has = ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::new(16.0, family.clone()), "🚀✨"));
            assert!(has, "{family:?} has no rocket or sparkles");
        }
    }

    use super::*;

    fn check(t: Tokens) {
        let name = if t.dark { "dark" } else { "light" };
        for (s_name, s) in t.text_surfaces() {
            for (c_name, c, min) in [
                ("ink", t.ink, 4.5),
                ("muted", t.muted, 4.5),
                ("faint", t.faint, 4.5),
                ("accent ink", t.accent_ink, 4.5),
                ("bad", t.bad, 4.5),
                ("good", t.good, 4.5),
                ("warn", t.warn, 4.5),
                ("focus ring", t.focus, 3.0),
            ] {
                let ratio = contrast(c, s);
                assert!(ratio >= min, "{name}: {c_name} on {s_name} is {ratio:.2}:1, needs {min}:1");
            }
        }
        for (s_name, s) in [("hover", t.hover), ("pressed", t.pressed), ("menu hover", t.menu_item_hover), ("row hover", t.table_row_hover)] {
            let ratio = contrast(t.ink, s);
            assert!(ratio >= 4.5, "{name}: ink on {s_name} is {ratio:.2}:1");
        }
        assert!(contrast(Color32::WHITE, t.consent_action) >= 4.5, "{name}: white on the blue button");
        assert!(contrast(t.invert_fg, t.invert_bg) >= 4.5, "{name}: inverted hover");
        assert!(contrast(t.toggle_knob, t.toggle_track_on) >= 3.0, "{name}: switch knob");
    }

    #[test]
    fn dark_tokens_meet_aa() {
        check(Tokens::DARK);
    }

    #[test]
    fn light_tokens_meet_aa() {
        check(Tokens::LIGHT);
    }

    #[test]
    fn control_edges_and_the_off_switch_reach_3_to_1() {
        for t in [Tokens::LIGHT, Tokens::DARK] {
            for surface in [t.bg, t.surface, t.sunken] {
                assert!(contrast(t.line_strong, surface) >= 3.0, "edge {:.2}:1 on {surface:?}", contrast(t.line_strong, surface));
            }
            for surface in [t.bg, t.surface] {
                assert!(contrast(t.toggle_track_off, surface) >= 3.0, "track {:.2}:1 on {surface:?}", contrast(t.toggle_track_off, surface));
            }
        }
    }

    #[test]
    fn readable_keeps_hue_and_reaches_the_ratio() {
        for t in [Tokens::LIGHT, Tokens::DARK] {
            let surfaces = [t.bg, t.surface, t.table_row_hover];
            for c in [Color32::from_rgb(0xd4, 0xc4, 0x00), Color32::from_rgb(0x10, 0x20, 0x90), Color32::from_rgb(0xff, 0x80, 0x00)] {
                let r = readable(c, &surfaces, 4.5, t.dark);
                for s in surfaces {
                    assert!(contrast(r, s) >= 4.5, "{c:?} became {r:?}, {:.2}:1", contrast(r, s));
                }
            }
        }
    }

    #[test]
    fn high_contrast_meets_aaa_and_the_focus_ring_3_to_1() {
        let yellow_on_black = blindcraft_native::appearance::SystemColors {
            window: [0, 0, 0],
            window_text: [255, 255, 255],
            highlight: [26, 235, 255],
            highlight_text: [0, 0, 0],
            hot_track: [255, 255, 0],
            gray_text: [63, 242, 63],
            button_face: [0, 0, 0],
            button_text: [255, 255, 255],
        };
        for t in [Tokens::high_contrast(true, None), Tokens::high_contrast(false, None), Tokens::high_contrast(false, Some(yellow_on_black))] {
            for surface in t.text_surfaces().map(|(_, c)| c) {
                for ink in [t.ink, t.muted, t.faint, t.accent_ink, t.bad] {
                    assert!(contrast(ink, surface) >= 7.0, "text {ink:?} on {surface:?}");
                }
                for edge in [t.line, t.line_strong, t.focus, t.toggle_track_off] {
                    assert!(contrast(edge, surface) >= 3.0, "edge {edge:?} on {surface:?}");
                }
            }
            assert!(contrast(t.on_accent, t.consent_action) >= 7.0);
        }
        assert!(Tokens::high_contrast(false, Some(yellow_on_black)).dark, "dark follows the system's window colour");
    }

    #[test]
    fn contrast_math() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.01);
    }

    /// Add-on names in Chinese, Arabic, Thai and so on draw their letters, not boxes, when the
    /// computer has fonts for them (Windows and macOS always do).
    #[test]
    fn other_scripts_draw_with_the_systems_fonts() {
        let ctx = egui::Context::default();
        ctx.set_fonts(font_definitions(None));
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        let fonts = crate::script_fonts::fonts();
        for (script, sample) in [("Chinese", "简体中文"), ("Korean", "한국어"), ("Japanese", "ひらがな"), ("Thai", "ภาษาไทย"), ("Arabic", "العربية")] {
            let has = ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::new(16.0, FontFamily::Proportional), sample));
            println!("{script}: {has}");
            if cfg!(windows) || cfg!(target_os = "macos") {
                assert!(has, "{script} has no font: {:?}", fonts.iter().map(|f| &f.name).collect::<Vec<_>>());
            }
        }
        for family in [FontFamily::Proportional, FontFamily::Monospace, medium(), semibold(), bold()] {
            let stack = &font_definitions(None).families[&family];
            let first = stack.iter().position(|n| n.starts_with("script/")).unwrap_or(stack.len());
            assert!(stack[first..].iter().all(|n| n.starts_with("script/")), "{family:?}: script fonts go last: {stack:?}");
        }
    }

    #[test]
    fn figtree_comes_first() {
        let fonts = font_definitions(None);
        for family in [FontFamily::Proportional, medium(), semibold(), bold()] {
            let stack = &fonts.families[&family];
            assert!(stack[0].starts_with("Figtree"), "{family:?}: {stack:?}");
        }
    }
}
