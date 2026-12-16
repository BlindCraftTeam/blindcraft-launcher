//! What the person has set in their system for how things look, so the launcher can follow it
//! (Section 508 503.2: colour, contrast, font type, font size and focus cursor; WCAG 1.4.3,
//! 1.4.4, 1.4.11):
//!
//! - Windows: contrast themes (High Contrast) with their colours, "Make text bigger" and the text
//!   cursor's thickness, read straight from the registry (no helper program, so no console
//!   window flashes up), and the system's interface font (Segoe UI).
//! - Linux: the desktop's high contrast (the desktop portal's `contrast`, which GNOME and KDE
//!   both set, then GNOME's own setting), GNOME's text scaling or KDE's font size, and the
//!   desktop's interface font through fontconfig.
//!
//! Reading takes a few milliseconds and is done on a thread every few seconds, so a change in
//! the system's settings shows without restarting.

use std::path::PathBuf;

/// The system's appearance settings that the launcher follows.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemLook {
    /// High contrast is on, with the system's own colours when it gives them (Windows).
    pub high_contrast: Option<Option<SystemColors>>,
    /// The system's text size against its normal size (1.0 is normal, 2.25 is Windows' largest).
    pub text_scale: f32,
    /// The text cursor's width in pixels, when the system sets one wider than 1.
    pub caret_width: Option<f32>,
    /// The system's interface font file, when it can be found.
    pub font: Option<PathBuf>,
}

impl Default for SystemLook {
    fn default() -> Self {
        Self { high_contrast: None, text_scale: 1.0, caret_width: None, font: None }
    }
}

/// A Windows contrast theme's colours, as (red, green, blue).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemColors {
    /// Window background.
    pub window: [u8; 3],
    /// Text on the window background.
    pub window_text: [u8; 3],
    /// Selected and focused items' background.
    pub highlight: [u8; 3],
    /// Text on `highlight`.
    pub highlight_text: [u8; 3],
    /// Links.
    pub hot_track: [u8; 3],
    /// Disabled text.
    pub gray_text: [u8; 3],
    /// Button background.
    pub button_face: [u8; 3],
    /// Button text.
    pub button_text: [u8; 3],
}

/// Reads the system's appearance settings now.
pub fn read() -> SystemLook {
    #[cfg(windows)]
    {
        windows::read()
    }
    #[cfg(target_os = "linux")]
    {
        linux::read()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        SystemLook::default()
    }
}

/// "r g b" as the Windows registry keeps colours.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_rgb(text: &str) -> Option<[u8; 3]> {
    let mut parts = text.split_whitespace().map(|p| p.parse::<u8>().ok());
    let rgb = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(rgb)
}

/// A text size factor kept to what makes sense (Windows allows 100 to 225 percent).
fn sane_scale(scale: f32) -> f32 {
    if scale.is_finite() { scale.clamp(1.0, 3.0) } else { 1.0 }
}

#[cfg(windows)]
mod windows {
    use super::{parse_rgb, sane_scale, SystemColors, SystemLook};
    use winsafe::{co, RegistryValue, HKEY};

    fn value(key: &str, name: &str) -> Option<RegistryValue> {
        HKEY::CURRENT_USER.RegGetValue(Some(key), Some(name), co::RRF::RT_ANY).ok()
    }

    fn dword(key: &str, name: &str) -> Option<u32> {
        match value(key, name)? {
            RegistryValue::Dword(n) => Some(n),
            RegistryValue::Sz(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    fn text(key: &str, name: &str) -> Option<String> {
        match value(key, name)? {
            RegistryValue::Sz(s) | RegistryValue::ExpandSz(s) => Some(s),
            _ => None,
        }
    }

    pub(super) fn read() -> SystemLook {
        // HCF_HIGHCONTRASTON is bit 1 of the Flags value (a string holding a number).
        let on = text(r"Control Panel\Accessibility\HighContrast", "Flags").and_then(|f| f.trim().parse::<u32>().ok()).is_some_and(|f| f & 1 == 1);
        let high_contrast = on.then(|| {
            let colour = |name: &str| text(r"Control Panel\Colors", name).and_then(|t| parse_rgb(&t));
            Some(SystemColors {
                window: colour("Window")?,
                window_text: colour("WindowText")?,
                highlight: colour("Hilight")?,
                highlight_text: colour("HilightText")?,
                hot_track: colour("HotTrackingColor").or_else(|| colour("Hilight"))?,
                gray_text: colour("GrayText")?,
                button_face: colour("ButtonFace")?,
                button_text: colour("ButtonText")?,
            })
        });
        let text_scale = dword(r"Software\Microsoft\Accessibility", "TextScaleFactor").map_or(1.0, |p| sane_scale(p as f32 / 100.0));
        let caret_width = dword(r"Control Panel\Desktop", "CaretWidth").filter(|w| *w > 1 && *w <= 20).map(|w| w as f32);
        let windir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
        let font = Some(windir.join("Fonts").join("segoeui.ttf")).filter(|p| p.is_file());
        SystemLook { high_contrast, text_scale, caret_width, font }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{sane_scale, SystemLook};

    /// A program's output, quietly (this runs every few seconds; nothing is logged).
    fn output(program: &str, args: &[&str]) -> Option<String> {
        let out = crate::util::command(program).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// The desktop portal's high contrast (1 is on), which GNOME and KDE both set.
    fn portal_contrast() -> Option<bool> {
        let out = output(
            "gdbus",
            &[
                "call",
                "--session",
                "--dest",
                "org.freedesktop.portal.Desktop",
                "--object-path",
                "/org/freedesktop/portal/desktop",
                "--method",
                "org.freedesktop.portal.Settings.ReadOne",
                "org.freedesktop.appearance",
                "contrast",
            ],
        )?;
        // "(<uint32 1>,)"
        let n = out.rsplit("uint32").next()?.trim().trim_end_matches([')', ',', '>']).trim().parse::<u32>().ok()?;
        Some(n == 1)
    }

    fn desktop_is(name: &str) -> bool {
        std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case(name)))
    }

    /// KDE's interface font from kdeglobals: (family, size in points).
    fn kde_font() -> Option<(String, f32)> {
        let path = dirs::config_dir()?.join("kdeglobals");
        let text = std::fs::read_to_string(path).ok()?;
        let mut in_general = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_general = line == "[General]";
            } else if in_general && let Some(value) = line.strip_prefix("font=") {
                let mut parts = value.split(',');
                let family = parts.next()?.trim().to_string();
                let size = parts.next()?.trim().parse::<f32>().ok()?;
                return Some((family, size));
            }
        }
        None
    }

    pub(super) fn read() -> SystemLook {
        let gnome = desktop_is("GNOME") || desktop_is("Unity") || desktop_is("Cinnamon") || desktop_is("MATE");
        let high = portal_contrast()
            .or_else(|| gnome.then(|| output("gsettings", &["get", "org.gnome.desktop.a11y.interface", "high-contrast"])).flatten().map(|v| v == "true"))
            .unwrap_or(false);
        let kde = if desktop_is("KDE") { kde_font() } else { None };
        let text_scale = if let Some((_, size)) = &kde {
            // KDE's normal interface font is 10 points.
            sane_scale(size / 10.0)
        } else if gnome {
            output("gsettings", &["get", "org.gnome.desktop.interface", "text-scaling-factor"]).and_then(|v| v.parse::<f32>().ok()).map_or(1.0, sane_scale)
        } else {
            1.0
        };
        let pattern = kde.as_ref().map_or_else(|| "sans-serif".to_string(), |(family, _)| family.clone());
        let font = output("fc-match", &[&pattern, "--format=%{file}"]).map(std::path::PathBuf::from).filter(|p| p.is_file());
        SystemLook { high_contrast: high.then_some(None), text_scale, caret_width: None, font }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_colours_and_scales() {
        assert_eq!(parse_rgb("255 255 0"), Some([255, 255, 0]));
        assert_eq!(parse_rgb(" 0 0 0 "), Some([0, 0, 0]));
        assert_eq!(parse_rgb("256 0 0"), None);
        assert_eq!(parse_rgb("1 2"), None);
        assert_eq!(parse_rgb("1 2 3 4"), None);
        assert_eq!(sane_scale(2.25), 2.25);
        assert_eq!(sane_scale(0.5), 1.0);
        assert_eq!(sane_scale(f32::NAN), 1.0);
    }

    #[test]
    fn reads_this_system_without_failing() {
        let look = read();
        assert!(look.text_scale >= 1.0);
    }
}
