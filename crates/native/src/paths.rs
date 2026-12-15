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

static DOWNLOADS_FOLDER: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Downloads in progress and finished downloads waiting to be installed: in the launcher's own
/// folder, or in a folder of the launcher's own inside the one chosen in Settings › Storage.
pub fn downloads_dir() -> PathBuf {
    match DOWNLOADS_FOLDER.read().ok().and_then(|f| f.clone()) {
        Some(chosen) => chosen.join("BlindCraft Launcher downloads"),
        None => data_dir().join("downloads"),
    }
}

/// Sets the folder the downloads go inside (Settings › Storage › Installer cache); `None` for the
/// launcher's own folder. [`crate::system::move_download_cache`] moves what is already there.
pub fn set_downloads_folder(folder: Option<PathBuf>) {
    if let Ok(mut f) = DOWNLOADS_FOLDER.write() {
        *f = folder.filter(|p| !p.as_os_str().is_empty());
    }
}

/// Whether the downloads go in a folder the person chose.
pub fn downloads_folder_is_custom() -> bool {
    DOWNLOADS_FOLDER.read().map(|f| f.is_some()).unwrap_or(false)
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

/// Whether the Install folder setting names a folder of the person's own.
pub fn has_install_folder() -> bool {
    install_folder().is_some()
}

fn install_folder() -> Option<PathBuf> {
    INSTALL_FOLDER.read().ok().and_then(|f| f.clone())
}

static FOR_EVERYONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets whether new apps are installed for everyone on this computer (Windows and macOS), which
/// asks for an administrator password, rather than for this user only.
pub fn set_install_for_everyone(on: bool) {
    FOR_EVERYONE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether new apps are installed for everyone on this computer.
pub fn install_for_everyone() -> bool {
    FOR_EVERYONE.load(std::sync::atomic::Ordering::Relaxed)
}

/// macOS: where `.app` bundles go: `/Applications` for everyone, else `~/Applications`.
pub fn mac_applications_dir() -> PathBuf {
    if install_for_everyone() { PathBuf::from("/Applications") } else { user_applications_dir() }
}

/// Windows: `%ProgramFiles%\BlindCraft`, where zip builds for everyone are unpacked.
pub fn windows_all_users_programs_dir() -> PathBuf {
    std::env::var_os("ProgramFiles").map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from).join("BlindCraft")
}

/// Windows: the Start menu folder every user sees, for shortcuts of apps installed for everyone.
pub fn windows_common_start_menu_dir() -> PathBuf {
    std::env::var_os("ProgramData")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("BlindCraft")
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
