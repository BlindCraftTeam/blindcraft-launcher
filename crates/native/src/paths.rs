//! Where the launcher keeps its files, and where it installs apps.
//!
//! `BLINDCRAFT_LAUNCHER_DATA` moves the launcher's own folder (tests use it).

use std::path::PathBuf;
use std::sync::RwLock;

use blindcraft_core::Os;

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// The launcher's own folder: `~/.local/share/blindcraft-launcher`,
/// `%LOCALAPPDATA%\BlindCraft Launcher`, `~/Library/Application Support/BlindCraft Launcher`.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("BLINDCRAFT_LAUNCHER_DATA") {
        return PathBuf::from(dir);
    }
    match Os::current() {
        Some(Os::Windows) => dirs::data_local_dir().unwrap_or_else(home).join("BlindCraft Launcher"),
        Some(Os::MacOs) => dirs::data_dir().unwrap_or_else(home).join("BlindCraft Launcher"),
        _ => dirs::data_dir().unwrap_or_else(|| home().join(".local/share")).join("blindcraft-launcher"),
    }
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

/// Saved GitHub replies, for ETag checks and for when GitHub can't be reached.
pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

/// Downloads in progress and finished downloads waiting to be installed.
pub fn downloads_dir() -> PathBuf {
    data_dir().join("downloads")
}

/// The record of what the launcher installed.
pub fn records_file() -> PathBuf {
    data_dir().join("installed.json")
}

/// The launcher's settings.
pub fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}

static INSTALL_FOLDER: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Sets the folder new installs go into (the Install folder setting); `None` for the defaults.
pub fn set_install_folder(folder: Option<PathBuf>) {
    if let Ok(mut f) = INSTALL_FOLDER.write() {
        *f = folder.filter(|p| !p.as_os_str().is_empty());
    }
}

fn install_folder() -> Option<PathBuf> {
    INSTALL_FOLDER.read().ok().and_then(|f| f.clone())
}

/// Linux: apps unpacked from a tar.gz, `<data>/apps/<id>/<version>/` (or the Install folder).
pub fn linux_apps_dir() -> PathBuf {
    install_folder().unwrap_or_else(|| data_dir().join("apps"))
}

/// Linux and macOS: `~/Applications`, where AppImages and `.app` bundles go (or the Install
/// folder, for AppImages).
pub fn user_applications_dir() -> PathBuf {
    home().join("Applications")
}

/// Where AppImages go: the Install folder when set, else `~/Applications`.
pub fn appimage_dir() -> PathBuf {
    install_folder().unwrap_or_else(user_applications_dir)
}

/// Linux: `~/.local/share/applications`, where menu entries go.
pub fn linux_desktop_entries_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| home().join(".local/share")).join("applications")
}

/// Windows: `%LOCALAPPDATA%\Programs\BlindCraft`, where zip builds are unpacked.
pub fn windows_programs_dir() -> PathBuf {
    install_folder().unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(home).join("Programs").join("BlindCraft"))
}

/// Windows: the Start menu folder for BlindCraft shortcuts.
pub fn windows_start_menu_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(home)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("BlindCraft")
}
