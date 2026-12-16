//! Which BlindCraft apps are installed: the launcher's own record, checked against the disk, and
//! apps installed some other way (Flatpak, AppImages in `~/Applications`, Windows' list of
//! installed programs, `.app` bundles in the Applications folders).

use std::collections::BTreeMap;
use std::path::PathBuf;

use blindcraft_core::{App, Os, Version};

use crate::records::{self, How, Record};
use crate::{log, paths, util};

/// Everything found, by app id.
pub fn scan(apps: &[App]) -> BTreeMap<String, Record> {
    let os = Os::current();
    let flatpaks = if os == Some(Os::Linux) { install_flatpak_list() } else { Vec::new() };
    let mut out = BTreeMap::new();

    for (id, record) in records::load() {
        if still_there(&record, &flatpaks) {
            out.insert(id, record);
        } else {
            log::line(format!("detect: {id} is no longer where the launcher put it; forgetting it"));
            let _ = records::remove(&id);
        }
    }

    for app in apps {
        if out.contains_key(&app.id) {
            continue;
        }
        let found = match os {
            Some(Os::Linux) => find_linux(app, &flatpaks),
            Some(Os::Windows) => windows_registry_entries(app).into_iter().next().map(|e| Record {
                id: app.id.clone(),
                version: e.version,
                how: How::WindowsInstaller { executable: e.executable, uninstall: e.uninstall, location: e.location },
                shortcut: None,
                by_launcher: false,
                installed_at: None,
            }),
            Some(Os::MacOs) => find_mac(app),
            None => None,
        };
        if let Some(record) = found {
            log::line(format!("detect: found {} {} ({})", app.name, record.version.as_deref().unwrap_or("?"), record.how.describe()));
            out.insert(app.id.clone(), record);
        }
    }
    out
}

fn install_flatpak_list() -> Vec<(String, String, bool)> {
    if util::run("flatpak", &["--version"]).is_ok_and(|r| r.success) {
        crate::install::flatpak_list()
    } else {
        Vec::new()
    }
}

fn still_there(record: &Record, flatpaks: &[(String, String, bool)]) -> bool {
    match &record.how {
        How::Flatpak { app_id, .. } => flatpaks.iter().any(|(id, _, _)| id == app_id),
        How::AppImage { file } => file.is_file(),
        How::Unpacked { executable, .. } => executable.is_file(),
        How::WindowsInstaller { executable, .. } => executable.as_ref().is_none_or(|e| e.is_file()),
        How::MacApp { bundle } => bundle.is_dir(),
        How::SystemPackage { manager, package, .. } => crate::install::system::is_installed(manager, package),
    }
}

/// A version written in a file name (`TagCraft-0.2.0-x86_64.AppImage` → `0.2.0`).
pub fn version_in_name(name: &str) -> Option<String> {
    name.split(['-', '_', ' '])
        .filter(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit() || c == 'v'))
        .map(|part| part.trim_end_matches(".AppImage").trim_end_matches(".appimage"))
        .find_map(|part| Version::parse(part).filter(|_| part.contains('.')))
        .map(|v| v.to_string())
}

fn find_linux(app: &App, flatpaks: &[(String, String, bool)]) -> Option<Record> {
    if let Some((app_id, version, user)) = flatpaks.iter().find(|(id, _, _)| app.owns_flatpak_id(id)) {
        return Some(Record {
            id: app.id.clone(),
            version: (!version.is_empty()).then(|| version.clone()),
            how: How::Flatpak { app_id: app_id.clone(), user: *user },
            shortcut: None,
            by_launcher: false,
            installed_at: None,
        });
    }
    let entries = std::fs::read_dir(paths::user_applications_dir()).ok()?;
    let file = entries.flatten().map(|e| e.path()).find(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        name.ends_with(".appimage") && name.starts_with(&app.id)
    })?;
    let version = file.file_name().and_then(|n| version_in_name(&n.to_string_lossy()));
    Some(Record { id: app.id.clone(), version, how: How::AppImage { file }, shortcut: None, by_launcher: false, installed_at: None })
}

fn find_mac(app: &App) -> Option<Record> {
    let name = format!("{}.app", app.name);
    let candidates = [PathBuf::from("/Applications").join(&name), paths::user_applications_dir().join(&name)];
    let bundle = candidates.into_iter().find(|p| p.is_dir())?;
    let version = crate::install::bundle_version(&bundle);
    Some(Record { id: app.id.clone(), version, how: How::MacApp { bundle }, shortcut: None, by_launcher: false, installed_at: None })
}

/// One program in Windows' list of installed programs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistryEntry {
    pub name: String,
    pub version: Option<String>,
    pub location: Option<PathBuf>,
    pub executable: Option<PathBuf>,
    pub uninstall: Option<String>,
}

const UNINSTALL_KEYS: [&str; 3] = [
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
];

/// Windows: the installed-programs entries for this app (`reg query`, current user first).
pub fn windows_registry_entries(app: &App) -> Vec<RegistryEntry> {
    windows_programs_named(&app.name)
}

/// Windows: the installed-programs entries named `name`, or starting with `name` and a space
/// (`NVDA`, `NVDA 2026.3.3`), current user first.
pub fn windows_programs_named(name: &str) -> Vec<RegistryEntry> {
    if Os::current() != Some(Os::Windows) {
        return Vec::new();
    }
    let wanted = name.to_lowercase();
    UNINSTALL_KEYS
        .iter()
        .filter_map(|key| util::run("reg", &["query", key, "/s"]).ok())
        .flat_map(|ran| parse_reg_query(&ran.stdout))
        .filter(|e| {
            let name = e.name.to_lowercase();
            name == wanted || name.starts_with(&format!("{wanted} "))
        })
        .collect()
}

/// Reads `reg query <key> /s` output into entries.
pub fn parse_reg_query(text: &str) -> Vec<RegistryEntry> {
    let mut out = Vec::new();
    let mut current: Option<RegistryEntry> = None;
    let mut icon: Option<String> = None;
    let finish = |entry: Option<RegistryEntry>, icon: Option<String>, out: &mut Vec<RegistryEntry>| {
        if let Some(mut e) = entry.filter(|e| !e.name.is_empty()) {
            e.executable = icon
                .map(|i| i.split(',').next().unwrap_or("").trim().trim_matches('"').to_string())
                .filter(|i| i.to_lowercase().ends_with(".exe"))
                .map(PathBuf::from)
                .or_else(|| e.location.as_ref().map(|l| l.join(format!("{}.exe", e.name))));
            out.push(e);
        }
    };
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            finish(current.take(), icon.take(), &mut out);
            current = Some(RegistryEntry::default());
            continue;
        }
        let Some(entry) = current.as_mut() else { continue };
        let trimmed = line.trim();
        let mut parts = trimmed.splitn(3, "    ");
        let (Some(name), Some(_kind), Some(value)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let value = value.trim().to_string();
        match name.trim() {
            "DisplayName" => entry.name = value,
            "DisplayVersion" => entry.version = Some(value),
            "InstallLocation" if !value.is_empty() => entry.location = Some(PathBuf::from(value.trim_matches('"'))),
            "UninstallString" => entry.uninstall = Some(value),
            "DisplayIcon" => icon = Some(value),
            _ => {}
        }
    }
    finish(current.take(), icon.take(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reg_query() {
        let text = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TagCraft\r\n    DisplayName    REG_SZ    TagCraft\r\n    DisplayVersion    REG_SZ    0.1.0\r\n    InstallLocation    REG_SZ    C:\\Users\\a\\AppData\\Local\\Programs\\TagCraft\r\n    UninstallString    REG_SZ    \"C:\\Users\\a\\AppData\\Local\\Programs\\TagCraft\\uninstall.exe\"\r\n    DisplayIcon    REG_SZ    C:\\Users\\a\\AppData\\Local\\Programs\\TagCraft\\tagcraft.exe,0\r\n\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Other\r\n    DisplayName    REG_SZ    Other App\r\n";
        let entries = parse_reg_query(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "TagCraft");
        assert_eq!(entries[0].version.as_deref(), Some("0.1.0"));
        assert_eq!(entries[0].executable, Some(PathBuf::from(r"C:\Users\a\AppData\Local\Programs\TagCraft\tagcraft.exe")));
        assert!(entries[0].uninstall.as_deref().unwrap().ends_with("uninstall.exe\""));
        assert_eq!(entries[1].name, "Other App");
    }

    #[test]
    fn versions_in_names() {
        assert_eq!(version_in_name("TagCraft-0.2.0-x86_64.AppImage").as_deref(), Some("0.2.0"));
        assert_eq!(version_in_name("scancraft-v1.4.AppImage").as_deref(), Some("1.4"));
        assert_eq!(version_in_name("ScanCraft.AppImage"), None);
    }
}
