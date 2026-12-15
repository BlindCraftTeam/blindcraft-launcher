//! An app's custom icon on the shortcut the launcher made for it: the menu entry on Linux
//! (`blindcraft-<app>.desktop`), the Start menu shortcut on Windows. Only shortcuts the launcher
//! wrote are changed, and only their icon. On Linux the icon that was there is kept in the entry
//! itself (`X-BlindCraft-Launcher-Default-Icon=`), so it can be put back.

use std::path::Path;

use crate::{log, util};

/// The key that keeps a menu entry's own icon while it shows a custom one.
const DEFAULT_KEY: &str = "X-BlindCraft-Launcher-Default-Icon=";

/// Whether this system has launcher-made shortcuts whose icon can change.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "linux"));

/// `text` (a menu entry) showing `icon`, or with its own icon back for `None`. Other lines and
/// groups are kept as they are.
pub fn desktop_with_icon(text: &str, icon: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    // The [Desktop Entry] group's lines.
    let start = lines.iter().position(|l| l.trim() == "[Desktop Entry]").map_or(0, |i| i + 1);
    let end = lines.iter().skip(start).position(|l| l.starts_with('[')).map_or(lines.len(), |i| start + i);
    let find = |lines: &[String], prefix: &str| lines[start..end].iter().position(|l| l.starts_with(prefix)).map(|i| start + i);
    let icon_at = find(&lines, "Icon=");
    let default_at = find(&lines, DEFAULT_KEY);
    match icon {
        Some(icon) => {
            let icon = icon.replace(['\n', '\r'], " ");
            if default_at.is_none() {
                let own = icon_at.map(|i| lines[i]["Icon=".len()..].to_string()).unwrap_or_default();
                lines.insert(end, format!("{DEFAULT_KEY}{own}"));
            }
            match icon_at {
                Some(i) => lines[i] = format!("Icon={icon}"),
                None => lines.insert(end, format!("Icon={icon}")),
            }
        }
        None => {
            let Some(d) = default_at else { return text.to_string() };
            let own = lines[d][DEFAULT_KEY.len()..].to_string();
            match icon_at {
                Some(i) if own.is_empty() => {
                    lines.remove(d.max(i));
                    lines.remove(d.min(i));
                    return finish(lines, text);
                }
                Some(i) => lines[i] = format!("Icon={own}"),
                None if !own.is_empty() => lines.insert(d, format!("Icon={own}")),
                None => {}
            }
            let d = lines.iter().position(|l| l.starts_with(DEFAULT_KEY)).unwrap_or(d);
            lines.remove(d);
        }
    }
    finish(lines, text)
}

fn finish(lines: Vec<String>, original: &str) -> String {
    let mut out = lines.join("\n");
    if original.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Shows `icon` on `shortcut`, or puts its own icon back (`None`). `executable` is the program
/// the shortcut opens, whose icon a Windows shortcut goes back to. Whether anything changed.
pub fn apply(shortcut: &Path, icon: Option<&Path>, executable: Option<&Path>) -> Result<bool, String> {
    match shortcut.extension().and_then(|e| e.to_str()) {
        Some("desktop") => {
            let text = std::fs::read_to_string(shortcut).map_err(|e| e.to_string())?;
            let changed = desktop_with_icon(&text, icon.map(|p| p.to_string_lossy()).as_deref());
            if changed == text {
                return Ok(false);
            }
            util::write_atomic(shortcut, changed.as_bytes()).map_err(|e| e.to_string())?;
            log::line(format!("shortcut icon: {} now shows {}", shortcut.display(), icon.map_or_else(|| "its own icon".into(), |p| p.display().to_string())));
            Ok(true)
        }
        Some("lnk") => {
            let location = match (icon, executable) {
                (Some(icon), _) => format!("{},0", icon.display()),
                (None, Some(exe)) => format!("{},0", exe.display()),
                (None, None) => String::new(),
            };
            let script = format!(
                "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.IconLocation={};$s.Save()",
                util::powershell_quote(&shortcut.to_string_lossy()),
                util::powershell_quote(&location),
            );
            let ran = util::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).map_err(|e| e.to_string())?;
            if !ran.success {
                return Err(format!("The shortcut {} could not be changed: {}", shortcut.display(), ran.stderr.trim()));
            }
            log::line(format!("shortcut icon: {} now shows {}", shortcut.display(), if location.is_empty() { "its own icon" } else { &location }));
            Ok(true)
        }
        _ => Err(format!("{} is not a shortcut whose icon the launcher can change", shortcut.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "[Desktop Entry]\nType=Application\nName=ScanCraft\nIcon=/apps/scancraft/icon.png\nTerminal=false\n\n[Desktop Action new]\nName=New\nIcon=other\n";

    #[test]
    fn a_custom_icon_keeps_the_entry_own_icon_and_goes_back() {
        let custom = desktop_with_icon(ENTRY, Some("/data/app-icon-overrides/scancraft--1.png"));
        assert!(custom.contains("Icon=/data/app-icon-overrides/scancraft--1.png\n"));
        assert!(custom.contains("X-BlindCraft-Launcher-Default-Icon=/apps/scancraft/icon.png\n"));
        assert!(custom.contains("[Desktop Action new]\nName=New\nIcon=other\n"), "other groups stay: {custom}");
        // A second custom icon keeps the first one's record of the entry's own icon.
        let again = desktop_with_icon(&custom, Some("/x--2.png"));
        assert!(again.contains("Icon=/x--2.png\n") && again.contains("X-BlindCraft-Launcher-Default-Icon=/apps/scancraft/icon.png\n"));
        assert_eq!(desktop_with_icon(&again, None), ENTRY);
    }

    #[test]
    fn an_entry_without_an_icon_goes_back_to_none() {
        let plain = "[Desktop Entry]\nName=A\n";
        let custom = desktop_with_icon(plain, Some("/a.png"));
        assert!(custom.contains("Icon=/a.png"));
        assert_eq!(desktop_with_icon(&custom, None), plain);
    }

    #[test]
    fn going_back_without_a_record_changes_nothing() {
        assert_eq!(desktop_with_icon(ENTRY, None), ENTRY);
    }
}
