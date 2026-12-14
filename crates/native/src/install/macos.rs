//! macOS: a disk image's `.app` (or a zipped `.app`) copied into `~/Applications`.

use std::fs;
use std::path::{Path, PathBuf};

use blindcraft_core::App;

use super::{remove_dir_if_there, unpack, InstallError};
use crate::records::{How, Record};
use crate::{log, paths, util};

/// The `.app` at the top of `dir`: the one named after the app, else the only one.
fn find_app_bundle(dir: &Path, app: &App) -> Option<PathBuf> {
    let bundles: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .collect();
    bundles
        .iter()
        .find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&app.name)))
        .cloned()
        .or_else(|| (bundles.len() == 1).then(|| bundles[0].clone()))
}

/// Copies a bundle into `~/Applications`, replacing an older copy only once the new one is in.
fn place_bundle(app: &App, source: &Path) -> Result<Record, InstallError> {
    let dir = paths::user_applications_dir();
    fs::create_dir_all(&dir)?;
    let name = source.file_name().ok_or(InstallError::NoExecutable)?;
    let target = dir.join(name);
    let staged = dir.join(format!(".{}.new", name.to_string_lossy()));
    remove_dir_if_there(&staged)?;
    let (src, dst) = (source.to_string_lossy(), staged.to_string_lossy());
    let ran = util::run("ditto", &[&src, &dst])?;
    if !ran.success {
        let _ = fs::remove_dir_all(&staged);
        return Err(InstallError::Failed(format!("The app could not be copied: {}", ran.stderr.trim())));
    }
    remove_dir_if_there(&target)?;
    fs::rename(&staged, &target)?;
    log::line(format!("install: placed {}", target.display()));
    Ok(Record { id: app.id.clone(), version: None, how: How::MacApp { bundle: target }, shortcut: None, by_launcher: true, installed_at: None })
}

pub fn install_dmg(app: &App, file: &Path) -> Result<Record, InstallError> {
    let mount = paths::downloads_dir().join(format!("mount-{}", app.id));
    fs::create_dir_all(&mount)?;
    let (file_text, mount_text) = (file.to_string_lossy(), mount.to_string_lossy());
    let ran = util::run("hdiutil", &["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", &mount_text, &file_text])
        .map_err(|_| InstallError::MissingTool("hdiutil"))?;
    if !ran.success {
        let _ = fs::remove_dir(&mount);
        return Err(InstallError::Failed(format!("The disk image could not be opened: {}", ran.stderr.trim())));
    }
    let result = match find_app_bundle(&mount, app) {
        Some(bundle) => place_bundle(app, &bundle),
        None => Err(InstallError::NoExecutable),
    };
    let _ = util::run("hdiutil", &["detach", "-quiet", &mount_text]);
    let _ = fs::remove_dir(&mount);
    result
}

pub fn install_zip(app: &App, file: &Path) -> Result<Record, InstallError> {
    let staging = paths::downloads_dir().join(format!("unzip-{}", app.id));
    remove_dir_if_there(&staging)?;
    let result = match unpack::unzip(file, &staging) {
        Ok(()) => match find_app_bundle(&staging, app) {
            Some(bundle) => place_bundle(app, &bundle),
            None => Err(InstallError::NoExecutable),
        },
        Err(e) => Err(InstallError::Failed(format!("The download could not be unpacked: {e}"))),
    };
    let _ = fs::remove_dir_all(&staging);
    result
}

/// A bundle's version (`CFBundleShortVersionString`).
pub fn bundle_version(bundle: &Path) -> Option<String> {
    let plist = bundle.join("Contents").join("Info");
    let ran = util::run("defaults", &["read", &plist.to_string_lossy(), "CFBundleShortVersionString"]).ok()?;
    let version = ran.stdout.trim().to_string();
    (ran.success && !version.is_empty()).then_some(version)
}
