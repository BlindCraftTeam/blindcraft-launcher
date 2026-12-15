//! What is installed: the launcher's own record (`installed.json`) and the same shape for apps
//! found on the computer that were installed some other way.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How an app is installed, and what's needed to open, update or remove it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum How {
    /// A Flatpak. `user` is false for a system-wide install.
    Flatpak { app_id: String, user: bool },
    /// An AppImage file.
    AppImage { file: PathBuf },
    /// A tar.gz or zip unpacked into its own folder, run from `executable`.
    Unpacked { folder: PathBuf, executable: PathBuf },
    /// Installed by a Windows installer program or MSI; removed with `uninstall` (the registry's
    /// UninstallString) when there is one.
    WindowsInstaller { executable: Option<PathBuf>, uninstall: Option<String>, location: Option<PathBuf> },
    /// A macOS `.app` bundle.
    MacApp { bundle: PathBuf },
    /// A Linux system package (`.deb`, `.rpm` or Arch package), installed for everyone with the
    /// system's package tool (`manager`: apt, dnf, zypper, rpm or pacman); `executable` is the
    /// program it starts with, when the launcher could tell.
    SystemPackage { manager: String, package: String, executable: Option<PathBuf> },
}

impl How {
    /// Words for the screen: "Flatpak", "AppImage in /home/…/Applications".
    pub fn describe(&self) -> String {
        match self {
            Self::Flatpak { app_id, user: true } => format!("Flatpak {app_id}, for this user"),
            Self::Flatpak { app_id, user: false } => format!("Flatpak {app_id}, for everyone on this computer"),
            Self::AppImage { file } => format!("AppImage at {}", file.display()),
            Self::Unpacked { folder, .. } => format!("folder {}", folder.display()),
            Self::WindowsInstaller { location: Some(l), .. } => format!("installed in {}", l.display()),
            Self::WindowsInstaller { .. } => "installed with its Windows installer".to_string(),
            Self::MacApp { bundle } => format!("{}", bundle.display()),
            Self::SystemPackage { manager, package, .. } => format!("system package {package} ({manager}), for everyone on this computer"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// The app's id (`tagcraft`).
    pub id: String,
    /// The version installed, when known.
    pub version: Option<String>,
    pub how: How,
    /// The menu entry or Start menu shortcut the launcher made, if any.
    #[serde(default)]
    pub shortcut: Option<PathBuf>,
    /// True when the launcher installed it; false when it was found on the computer.
    #[serde(default)]
    pub by_launcher: bool,
    /// When it was installed (`2026-12-13 11:47`), for the launcher's own installs.
    #[serde(default)]
    pub installed_at: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    apps: BTreeMap<String, Record>,
}

/// The launcher's record of what it installed, by app id.
pub fn load() -> BTreeMap<String, Record> {
    fs::read_to_string(crate::paths::records_file())
        .ok()
        .and_then(|t| serde_json::from_str::<File>(&t).ok())
        .map(|f| f.apps)
        .unwrap_or_default()
}

pub fn save(apps: &BTreeMap<String, Record>) -> std::io::Result<()> {
    let text = serde_json::to_vec_pretty(&File { apps: apps.clone() }).map_err(std::io::Error::other)?;
    crate::util::write_atomic(&crate::paths::records_file(), &text)
}

/// Adds or replaces one app's record.
pub fn put(record: Record) -> std::io::Result<()> {
    let mut all = load();
    all.insert(record.id.clone(), record);
    save(&all)
}

/// Removes one app's record.
pub fn remove(id: &str) -> std::io::Result<()> {
    let mut all = load();
    if all.remove(id).is_some() {
        save(&all)?;
    }
    Ok(())
}
