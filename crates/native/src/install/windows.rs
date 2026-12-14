//! Windows: installer programs and MSI packages (run and waited on, so the installer's own
//! screens are used), and zip builds unpacked into `%LOCALAPPDATA%\Programs\BlindCraft\<App>`
//! with a Start menu shortcut.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use blindcraft_core::App;

use super::{remove_dir_if_there, unpack, InstallError};
use crate::records::{How, Record};
use crate::{detect, log, paths, util};

pub fn run_installer(app: &App, file: &Path, msi: bool) -> Result<Record, InstallError> {
    log::line(format!("install: starting the {} installer and waiting for it to finish", app.name));
    let status = if msi {
        Command::new("msiexec").arg("/i").arg(file).status()?
    } else {
        Command::new(file).status()?
    };
    log::line(format!("install: installer ended: {status}"));
    if !status.success() {
        return Err(InstallError::Failed(format!(
            "The {} installer ended without installing (code {}).",
            app.name,
            status.code().map_or_else(|| "none".to_string(), |c| c.to_string())
        )));
    }
    let found = detect::windows_registry_entries(app).into_iter().next();
    let how = match found {
        Some(entry) => How::WindowsInstaller { executable: entry.executable, uninstall: entry.uninstall, location: entry.location },
        None => How::WindowsInstaller { executable: None, uninstall: None, location: None },
    };
    Ok(Record { id: app.id.clone(), version: None, how, shortcut: None, by_launcher: true, installed_at: None })
}

pub fn run_uninstaller(app: &App, uninstall: Option<&str>) -> Result<(), InstallError> {
    let Some(command) = uninstall.filter(|c| !c.trim().is_empty()) else {
        return Err(InstallError::Failed(format!(
            "Windows has no uninstaller recorded for {}. Remove it in Settings, Apps, Installed apps.",
            app.name
        )));
    };
    log::line(format!("uninstall: running {command}"));
    // UninstallString is a command line; let cmd parse it the way Windows does.
    let status = Command::new("cmd").args(["/C", command]).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(InstallError::Failed(format!("The {} uninstaller ended without removing it.", app.name)))
    }
}

pub fn install_zip(app: &App, _version: &str, file: &Path, previous: Option<&Record>) -> Result<Record, InstallError> {
    let base = paths::windows_programs_dir();
    let folder = base.join(&app.name);
    let staging = base.join(format!("{}.new", app.name));
    let old = base.join(format!("{}.old", app.name));
    remove_dir_if_there(&staging)?;
    if let Err(e) = unpack::unzip(file, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(InstallError::Failed(format!("The download could not be unpacked: {e}")));
    }
    if unpack::find_executable(&staging, &app.id, true).is_none() {
        let _ = fs::remove_dir_all(&staging);
        return Err(InstallError::NoExecutable);
    }
    remove_dir_if_there(&old)?;
    if folder.exists() {
        fs::rename(&folder, &old)?;
    }
    if let Err(e) = fs::rename(&staging, &folder) {
        // Put the old copy back so the app keeps working.
        let _ = fs::rename(&old, &folder);
        return Err(e.into());
    }
    remove_dir_if_there(&old)?;
    let executable = unpack::find_executable(&folder, &app.id, true).ok_or(InstallError::NoExecutable)?;
    let shortcut = make_shortcut(app, &executable).ok();
    if let Some(Record { shortcut: Some(old_shortcut), .. }) = previous
        && Some(old_shortcut) != shortcut.as_ref()
    {
        super::remove_file_if_there(old_shortcut)?;
    }
    Ok(Record { id: app.id.clone(), version: None, how: How::Unpacked { folder, executable }, shortcut, by_launcher: true, installed_at: None })
}

/// A Start menu shortcut, made through PowerShell's WScript.Shell.
fn make_shortcut(app: &App, executable: &Path) -> Result<PathBuf, InstallError> {
    let dir = paths::windows_start_menu_dir();
    fs::create_dir_all(&dir)?;
    let link = dir.join(format!("{}.lnk", app.name));
    let working = executable.parent().unwrap_or(executable);
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.TargetPath={};$s.WorkingDirectory={};$s.Description={};$s.Save()",
        util::powershell_quote(&link.to_string_lossy()),
        util::powershell_quote(&executable.to_string_lossy()),
        util::powershell_quote(&working.to_string_lossy()),
        util::powershell_quote(&app.description),
    );
    let ran = util::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script])?;
    if ran.success {
        log::line(format!("install: Start menu shortcut {}", link.display()));
        Ok(link)
    } else {
        Err(InstallError::Failed(format!("The Start menu shortcut could not be made: {}", ran.stderr.trim())))
    }
}
