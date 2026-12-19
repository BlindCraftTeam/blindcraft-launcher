//! Windows: installer programs and MSI packages (run and waited on, so the installer's own
//! screens are used), and zip builds unpacked into `%LOCALAPPDATA%\Programs\BlindCraft\<App>`
//! with a Start menu shortcut.
//!
//! Installed for everyone (Settings > Install folder), an MSI is installed per machine
//! (`ALLUSERS=1`, Windows asks for permission), and a zip build goes into
//! `%ProgramFiles%\BlindCraft\<App>` with a shortcut in the Start menu every user sees, copied there
//! by one elevated step. An installer program asks its own question about who it is for.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use blindcraft_core::App;

use super::{remove_dir_if_there, unpack, InstallError};
use crate::records::{How, Record};
use crate::{detect, log, paths, util};

/// Runs an installer program or MSI and waits for it. With `update` (the app is already installed
/// by its installer) and an installer of a kind `quiet` knows, it runs with no questions; if that
/// doesn't install, it runs once more with its screens so the person can see why.
pub fn run_installer(app: &App, file: &Path, msi: bool, update: bool) -> Result<Record, InstallError> {
    let quiet = if update { super::quiet::kind(&app.repo, file, msi) } else { None };
    let run = |silent: &[&str]| -> std::io::Result<std::process::ExitStatus> {
        super::queue::INSTALLER.alone(|| {
            if msi {
                // Windows Installer: per machine (Windows asks for permission) or for this user only.
                let scope: &[&str] = if paths::install_for_everyone() { &["ALLUSERS=1"] } else { &["ALLUSERS=2", "MSIINSTALLPERUSER=1"] };
                Command::new("msiexec").arg("/i").arg(file).args(scope).args(silent).status()
            } else {
                Command::new(file).args(silent).status()
            }
        })
    };
    let mut status = match quiet {
        Some(kind) => {
            log::line(format!("install: updating {} with no questions ({kind:?}: {})", app.name, kind.args().join(" ")));
            run(kind.args())?
        }
        None => {
            log::line(format!("install: starting the {} installer and waiting for it to finish", app.name));
            run(&[])?
        }
    };
    log::line(format!("install: installer ended: {status}"));
    // 1602 and 1223: the person said no (to Windows' permission prompt); don't ask again.
    if quiet.is_some() && !super::quiet::installed(status.code()) && !matches!(status.code(), Some(1602 | 1223)) {
        log::line(format!("install: the silent update of {} didn't install; showing its installer", app.name));
        status = run(&[])?;
        log::line(format!("install: installer ended: {status}"));
    }
    if !super::quiet::installed(status.code()) {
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

pub fn install_zip(app: &App, version: &str, file: &Path, previous: Option<&Record>) -> Result<Record, InstallError> {
    if paths::install_for_everyone() && !paths::has_install_folder() {
        return install_zip_for_everyone(app, version, file, previous);
    }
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

/// A zip build for everyone: unpacked where this user can write, then put into
/// `%ProgramFiles%\BlindCraft\<App>` (the old copy moved aside first and removed last) with an
/// all-users Start menu shortcut, all in one elevated step.
fn install_zip_for_everyone(app: &App, _version: &str, file: &Path, previous: Option<&Record>) -> Result<Record, InstallError> {
    use super::elevate::{ps_quote, windows_admin_script};
    let staging = paths::downloads_dir().join(format!("unzip-{}", app.id));
    remove_dir_if_there(&staging)?;
    if let Err(e) = unpack::unzip(file, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(InstallError::Failed(format!("The download could not be unpacked: {e}")));
    }
    let Some(staged_exe) = unpack::find_executable(&staging, &app.id, true) else {
        let _ = fs::remove_dir_all(&staging);
        return Err(InstallError::NoExecutable);
    };
    let folder = paths::windows_all_users_programs_dir().join(&app.name);
    let old = paths::windows_all_users_programs_dir().join(format!("{}.old", app.name));
    let executable = folder.join(staged_exe.strip_prefix(&staging).unwrap_or(&staged_exe));
    let menu = paths::windows_common_start_menu_dir();
    let link = menu.join(format!("{}.lnk", app.name));
    let working = executable.parent().unwrap_or(&executable).to_path_buf();
    let q = |p: &Path| ps_quote(&p.to_string_lossy());
    let script = format!(
        "$dst = {dst}; $old = {old}\n\
         if (Test-Path -LiteralPath $old) {{ Remove-Item -LiteralPath $old -Recurse -Force }}\n\
         New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dst) | Out-Null\n\
         if (Test-Path -LiteralPath $dst) {{ Move-Item -LiteralPath $dst -Destination $old }}\n\
         try {{ Copy-Item -LiteralPath {src} -Destination $dst -Recurse }} catch {{ if (Test-Path -LiteralPath $old) {{ Move-Item -LiteralPath $old -Destination $dst }}; throw }}\n\
         if (Test-Path -LiteralPath $old) {{ Remove-Item -LiteralPath $old -Recurse -Force }}\n\
         New-Item -ItemType Directory -Force -Path {menu} | Out-Null\n\
         $s = (New-Object -ComObject WScript.Shell).CreateShortcut({link}); $s.TargetPath = {exe}; $s.WorkingDirectory = {work}; $s.Description = {desc}; $s.Save()",
        dst = q(&folder),
        old = q(&old),
        src = q(&staging),
        menu = q(&menu),
        link = q(&link),
        exe = q(&executable),
        work = q(&working),
        desc = ps_quote(&app.description),
    );
    let result = windows_admin_script(&script);
    let _ = fs::remove_dir_all(&staging);
    result?;
    if !executable.is_file() {
        return Err(InstallError::Failed(format!("{} was not found in {} after the install.", app.name, folder.display())));
    }
    if let Some(Record { shortcut: Some(old_shortcut), .. }) = previous
        && *old_shortcut != link
    {
        super::remove_file_as_needed(old_shortcut)?;
    }
    log::line(format!("install: {} installed for everyone in {}", app.name, folder.display()));
    Ok(Record { id: app.id.clone(), version: None, how: How::Unpacked { folder, executable }, shortcut: Some(link), by_launcher: true, installed_at: None })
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
