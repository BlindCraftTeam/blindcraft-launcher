//! Linux: Flatpak bundles (`flatpak install --user`), AppImages (`~/Applications`) and tar.gz
//! builds (`<data>/apps/<id>/<version>`), with a menu entry for the last two.

use std::fs;
use std::path::{Path, PathBuf};

use blindcraft_core::App;

use super::{remove_dir_if_there, unpack, InstallError};
use crate::records::{How, Record};
use crate::{log, paths, util};

fn flatpak_available() -> bool {
    util::run("flatpak", &["--version"]).is_ok_and(|r| r.success)
}

/// Installed Flatpak apps: (application id, version, true for a user install).
pub fn flatpak_list() -> Vec<(String, String, bool)> {
    let Ok(ran) = util::run("flatpak", &["list", "--app", "--columns=application,version,installation"]) else {
        return Vec::new();
    };
    ran.stdout
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let id = cols.next()?.trim().to_string();
            let version = cols.next().unwrap_or("").trim().to_string();
            let installation = cols.next().unwrap_or("").trim();
            (!id.is_empty()).then(|| (id, version, installation == "user"))
        })
        .collect()
}

pub fn install_flatpak(app: &App, file: &Path) -> Result<Record, InstallError> {
    if !flatpak_available() {
        return Err(InstallError::MissingTool("flatpak"));
    }
    let file_text = file.to_string_lossy();
    // Flatpak takes one install at a time too: in turn with the other system installer jobs.
    let ran = super::queue::INSTALLER.alone(|| util::run("flatpak", &["install", "--user", "--noninteractive", "--reinstall", "--bundle", &file_text]))?;
    if !ran.success {
        let reason = ran.stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no reason given").trim().to_string();
        return Err(InstallError::Failed(format!("Flatpak could not install it: {reason}")));
    }
    let found = flatpak_list().into_iter().find(|(id, _, user)| *user && app.owns_flatpak_id(id));
    let Some((app_id, _, _)) = found else {
        return Err(InstallError::Failed("Flatpak said it installed the bundle, but the app isn't in Flatpak's list.".into()));
    };
    Ok(Record { id: app.id.clone(), version: None, how: How::Flatpak { app_id, user: true }, shortcut: None, by_launcher: true, installed_at: None })
}

pub fn uninstall_flatpak(app_id: &str, user: bool) -> Result<(), InstallError> {
    if !user {
        return Err(InstallError::Failed(format!(
            "{app_id} is installed for everyone on this computer, which needs an administrator. Remove it with your software centre or \"flatpak uninstall {app_id}\"."
        )));
    }
    let ran = super::queue::INSTALLER.alone(|| util::run("flatpak", &["uninstall", "--user", "--noninteractive", app_id]))?;
    if ran.success {
        Ok(())
    } else {
        Err(InstallError::Failed(format!("Flatpak could not remove it: {}", ran.stderr.trim())))
    }
}

pub fn install_appimage(app: &App, version: &str, file: &Path, previous: Option<&Record>) -> Result<Record, InstallError> {
    let dir = paths::appimage_dir();
    fs::create_dir_all(&dir)?;
    let target = dir.join(format!("{}.AppImage", app.name));
    let staged = dir.join(format!(".{}.AppImage.new", app.name));
    fs::copy(file, &staged)?;
    set_executable(&staged)?;
    fs::rename(&staged, &target)?;
    log::line(format!("install: placed {}", target.display()));
    // An AppImage from an earlier install under another name is replaced, not kept beside it.
    if let Some(Record { how: How::AppImage { file: old }, .. }) = previous
        && *old != target
    {
        super::remove_file_if_there(old)?;
    }
    let shortcut = write_desktop_entry(app, version, &target, None)?;
    Ok(Record { id: app.id.clone(), version: None, how: How::AppImage { file: target }, shortcut: Some(shortcut), by_launcher: true, installed_at: None })
}

pub fn install_unpacked(app: &App, version: &str, file: &Path, previous: Option<&Record>) -> Result<Record, InstallError> {
    let app_dir = paths::linux_apps_dir().join(&app.id);
    let folder = app_dir.join(version);
    let staging = app_dir.join(format!(".{version}.partial"));
    remove_dir_if_there(&staging)?;
    if let Err(e) = unpack::untar_gz(file, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(InstallError::Failed(format!("The download could not be unpacked: {e}")));
    }
    let Some(_) = unpack::find_executable(&staging, &app.id, false) else {
        let _ = fs::remove_dir_all(&staging);
        return Err(InstallError::NoExecutable);
    };
    remove_dir_if_there(&folder)?;
    fs::rename(&staging, &folder)?;
    let executable = unpack::find_executable(&folder, &app.id, false).ok_or(InstallError::NoExecutable)?;
    log::line(format!("install: program is {}", executable.display()));
    let icon = unpack::find_icon(&folder, &app.id);
    let shortcut = write_desktop_entry(app, version, &executable, icon.as_deref())?;

    // Remove the versions this one replaces (the app's `home` folder, its settings when it runs
    // inside the launcher's sandbox, stays).
    if let Ok(entries) = fs::read_dir(&app_dir) {
        for entry in entries.flatten() {
            if entry.path() != folder && entry.file_name() != "home" {
                remove_dir_if_there(&entry.path())?;
            }
        }
    }
    if let Some(Record { how: How::AppImage { file: old }, .. }) = previous {
        super::remove_file_if_there(old)?;
    }
    Ok(Record {
        id: app.id.clone(),
        version: None,
        how: How::Unpacked { folder, executable },
        shortcut: Some(shortcut),
        by_launcher: true,
        installed_at: None,
    })
}

fn set_executable(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Where an app run inside the launcher's sandbox keeps its settings: `home` beside its version
/// folders (`<apps>/<id>/home`), so they last across updates.
pub fn sandbox_home(executable: &Path) -> PathBuf {
    let mut dir = executable.parent();
    while let Some(d) = dir {
        if d.parent().is_some_and(|p| p.parent().is_some_and(|pp| pp == paths::linux_apps_dir())) {
            return d.parent().map_or_else(|| d.join("home"), |app| app.join("home"));
        }
        dir = d.parent();
    }
    executable.parent().unwrap_or(executable).join("home")
}

/// The text of a menu entry for an app the launcher installed.
pub fn desktop_entry_text(app: &App, version: &str, exec: &Path, icon: Option<&Path>) -> String {
    let one_line = |s: &str| s.replace(['\n', '\r'], " ");
    let mut text = String::from("[Desktop Entry]\nType=Application\n");
    text.push_str(&format!("Name={}\n", one_line(&app.name)));
    if !app.description.is_empty() {
        text.push_str(&format!("Comment={}\n", one_line(&app.description)));
    }
    if util::sandboxed_only() {
        // Started through the launcher's Flatpak, inside its sandbox, with the app's own home.
        let home = sandbox_home(exec);
        text.push_str(&format!(
            "Exec=flatpak run --env=HOME={} --command={} {}\n",
            util::desktop_exec_quote(&home),
            util::desktop_exec_quote(exec),
            std::env::var("FLATPAK_ID").unwrap_or_default()
        ));
    } else {
        text.push_str(&format!("Exec={}\n", util::desktop_exec_quote(exec)));
    }
    if let Some(dir) = exec.parent() {
        text.push_str(&format!("Path={}\n", one_line(&dir.to_string_lossy())));
    }
    match icon {
        Some(icon) => text.push_str(&format!("Icon={}\n", one_line(&icon.to_string_lossy()))),
        None => text.push_str(&format!("Icon={}\n", app.id)),
    }
    text.push_str("Terminal=false\nCategories=Accessibility;Utility;\n");
    text.push_str(&format!("X-BlindCraft-Launcher-App={}\nX-BlindCraft-Launcher-Version={}\n", app.id, one_line(version)));
    text
}

fn write_desktop_entry(app: &App, version: &str, exec: &Path, icon: Option<&Path>) -> Result<PathBuf, InstallError> {
    let path = paths::linux_desktop_entries_dir().join(format!("blindcraft-{}.desktop", app.id));
    util::write_atomic(&path, desktop_entry_text(app, version, exec, icon).as_bytes())?;
    log::line(format!("install: menu entry {}", path.display()));
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry() {
        let app = blindcraft_core::catalog::builtin().remove(0);
        let text = desktop_entry_text(&app, "0.1.0", Path::new("/home/a b/apps/scancraft/0.1.0/bin/scancraft"), None);
        assert!(text.contains("Name=ScanCraft\n"));
        assert!(text.contains("Exec=\"/home/a b/apps/scancraft/0.1.0/bin/scancraft\"\n"));
        assert!(text.contains("Path=/home/a b/apps/scancraft/0.1.0/bin\n"));
        assert!(text.contains("Icon=scancraft\n"));
    }
}

#[cfg(test)]
mod sandbox_tests {
    use super::*;

    /// An app run inside the launcher's sandbox keeps one home beside its versions, so an update
    /// (a new version folder) keeps its settings.
    #[test]
    fn the_sandbox_home_is_beside_the_versions() {
        let apps = paths::linux_apps_dir();
        let exe = apps.join("scancraft").join("0.1.0").join("scancraft-0.1.0").join("scancraft");
        assert_eq!(sandbox_home(&exe), apps.join("scancraft").join("home"));
        let flat = apps.join("tagcraft").join("0.2.0").join("tagcraft");
        assert_eq!(sandbox_home(&flat), apps.join("tagcraft").join("home"));
    }
}
