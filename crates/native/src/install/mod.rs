//! Installing, updating and removing apps, per user, without administrator rights.
//!
//! Every system's code is compiled everywhere (chosen at run time), so all of it is type-checked
//! on any machine.

mod linux;
mod macos;
pub mod system;
mod elevate;
pub mod queue;
pub mod unpack;
mod windows;
pub mod quiet;

pub use linux::{flatpak_list, sandbox_home};
pub use macos::bundle_version;

use std::path::Path;

use blindcraft_core::platform::FileInfo;
use blindcraft_core::{App, Os, PackageKind};

use crate::records::{self, How, Record};
use crate::{log, running};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// The app is open; it isn't replaced or removed while it runs.
    Running,
    /// This kind of file isn't installed on this system.
    Unsupported(PackageKind),
    /// A program the install needs isn't there (`flatpak`, `hdiutil`).
    MissingTool(&'static str),
    /// The installer or tool ran and failed.
    Failed(String),
    /// The unpacked build has no program the launcher can find.
    NoExecutable,
    Disk(String),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Running => write!(f, "It is open right now. Close it, then try again."),
            Self::Unsupported(kind) => write!(f, "The launcher can't install a {kind} on this system. Download it from the app's release page instead."),
            Self::MissingTool(tool) => write!(f, "This needs the program \"{tool}\", which isn't installed on this computer."),
            Self::Failed(e) => write!(f, "{e}"),
            Self::NoExecutable => write!(f, "The download has no program the launcher can start. Download it from the app's release page instead."),
            Self::Disk(e) => write!(f, "Files could not be written ({e}). Check the free space and try again."),
        }
    }
}

impl std::error::Error for InstallError {}

impl From<std::io::Error> for InstallError {
    fn from(e: std::io::Error) -> Self {
        Self::Disk(e.to_string())
    }
}

/// The kinds of download the launcher installs on `os`, best first. On Linux this depends on the
/// computer (its own package format, Flatpak) and on how the launcher itself runs; it is worked
/// out once per run.
pub fn available_kinds(os: Os) -> Vec<PackageKind> {
    static LINUX: std::sync::OnceLock<Vec<PackageKind>> = std::sync::OnceLock::new();
    if os != Os::Linux || Os::current() != Some(Os::Linux) {
        return blindcraft_core::platform::install_preference(os).to_vec();
    }
    LINUX
        .get_or_init(|| {
            let flatpak = crate::util::run("flatpak", &["--version"]).is_ok_and(|r| r.success);
            let kinds = system::linux_kinds(crate::util::in_flatpak(), std::env::var_os("APPIMAGE").is_some(), flatpak, system::system_kind());
            log::line(format!("install: this computer takes, best first: {}", kinds.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")));
            kinds
        })
        .clone()
}

/// Installs or updates `app` from a downloaded, checked `file`. `previous` is what's installed
/// now, if anything; it is replaced only when it isn't running.
pub fn install(app: &App, version: &str, file: &Path, info: FileInfo, previous: Option<&Record>) -> Result<Record, InstallError> {
    if let Some(prev) = previous
        && running::is_running(prev)
    {
        log::line(format!("install: {} is running; not replacing it", app.name));
        return Err(InstallError::Running);
    }
    log::line(format!("install: {} {version} from {} ({})", app.name, file.display(), info.kind));
    let os = Os::current().ok_or(InstallError::Unsupported(info.kind))?;
    // Already installed by its installer: the new one runs with no questions (see `quiet`).
    let update = matches!(previous, Some(Record { how: How::WindowsInstaller { .. }, .. }));
    let result = match (os, info.kind) {
        (Os::Linux, PackageKind::Flatpak) => linux::install_flatpak(app, file),
        (Os::Linux, PackageKind::AppImage) => linux::install_appimage(app, version, file, previous),
        (Os::Linux, PackageKind::TarGz) => linux::install_unpacked(app, version, file, previous),
        (Os::Linux, kind @ (PackageKind::Deb | PackageKind::Rpm | PackageKind::ArchPkg)) => system::install_package(app, kind, file),
        (Os::Windows, PackageKind::SetupExe) => windows::run_installer(app, file, false, update),
        (Os::Windows, PackageKind::Msi) => windows::run_installer(app, file, true, update),
        (Os::Windows, PackageKind::Zip) => windows::install_zip(app, version, file, previous),
        (Os::MacOs, PackageKind::Dmg) => macos::install_dmg(app, file),
        (Os::MacOs, PackageKind::Zip) => macos::install_zip(app, file),
        (_, kind) => Err(InstallError::Unsupported(kind)),
    };
    let mut record = match result {
        Ok(r) => r,
        Err(e) => {
            log::line(format!("install: {} failed: {e}", app.name));
            return Err(e);
        }
    };
    record.version = Some(version.to_string());
    record.by_launcher = true;
    record.installed_at = Some(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string());
    records::put(record.clone())?;
    log::line(format!("install: {} {version} installed: {}", app.name, record.how.describe()));
    Ok(record)
}

/// Removes an installed app. Refused while it runs.
pub fn uninstall(app: &App, record: &Record) -> Result<(), InstallError> {
    if running::is_running(record) {
        return Err(InstallError::Running);
    }
    log::line(format!("uninstall: {} ({})", app.name, record.how.describe()));
    match &record.how {
        How::Flatpak { app_id, user } => linux::uninstall_flatpak(app_id, *user)?,
        How::AppImage { file } => remove_file_if_there(file)?,
        How::Unpacked { folder, .. } => {
            // Unpacked builds live in <apps>/<id>/<version>; remove the app's whole folder when
            // that's the launcher's, otherwise only this one.
            let app_folder = folder.parent().filter(|p| p.file_name().is_some_and(|n| n == app.id.as_str()));
            remove_dir_as_needed(app_folder.unwrap_or(folder))?;
        }
        How::WindowsInstaller { uninstall, .. } => windows::run_uninstaller(app, uninstall.as_deref())?,
        How::MacApp { bundle } => remove_dir_as_needed(bundle)?,
        How::SystemPackage { manager, package, .. } => system::remove_package(manager, package)?,
    }
    if let Some(shortcut) = &record.shortcut {
        remove_file_as_needed(shortcut)?;
    }
    records::remove(&record.id)?;
    log::line(format!("uninstall: {} removed", app.name));
    Ok(())
}

/// [`remove_dir_if_there`], as an administrator when this account isn't allowed to (an app
/// installed for everyone): Windows or macOS asks for permission first.
pub(crate) fn remove_dir_as_needed(path: &Path) -> Result<(), InstallError> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => remove_as_admin(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(()) => {
            log::line(format!("removed {}", path.display()));
            Ok(())
        }
    }
}

/// [`remove_file_if_there`], as an administrator when needed.
pub(crate) fn remove_file_as_needed(path: &Path) -> Result<(), InstallError> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => remove_as_admin(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(()) => {
            log::line(format!("removed {}", path.display()));
            Ok(())
        }
    }
}

fn remove_as_admin(path: &Path) -> Result<(), InstallError> {
    log::line(format!("uninstall: {} needs an administrator to remove", path.display()));
    match Os::current() {
        Some(Os::Windows) => elevate::windows_admin_script(&format!("Remove-Item -LiteralPath {} -Recurse -Force", elevate::ps_quote(&path.to_string_lossy()))),
        Some(Os::MacOs) => elevate::mac_admin_shell(&format!("/bin/rm -rf {}", elevate::sh_quote(&path.to_string_lossy()))),
        _ => Err(InstallError::Disk(format!("{} could not be removed: permission denied", path.display()))),
    }
}

pub(crate) fn remove_file_if_there(path: &Path) -> Result<(), InstallError> {
    match std::fs::remove_file(path) {
        Ok(()) => {
            log::line(format!("removed {}", path.display()));
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn remove_dir_if_there(path: &Path) -> Result<(), InstallError> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => {
            log::line(format!("removed {}", path.display()));
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
