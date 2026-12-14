//! Start at login, folder sizes, clearing the download cache, diagnostics.

use std::fs;
use std::path::{Path, PathBuf};

use blindcraft_core::Os;

use crate::{log, paths, util};

/// Linux: the autostart entry. Windows: the Run key value. macOS: the LaunchAgent.
fn autostart_file() -> PathBuf {
    match Os::current() {
        Some(Os::MacOs) => dirs::home_dir().unwrap_or_default().join("Library/LaunchAgents/io.github.BlindCraftTeam.Launcher.plist"),
        _ => dirs::config_dir().unwrap_or_default().join("autostart").join("blindcraft-launcher.desktop"),
    }
}

/// Whether the launcher opens when the user signs in.
pub fn starts_at_login() -> bool {
    match Os::current() {
        Some(Os::Windows) => util::run("reg", &["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "BlindCraft Launcher"])
            .is_ok_and(|r| r.success),
        _ => autostart_file().is_file(),
    }
}

/// Turns opening at sign-in on or off. The launcher starts in the tray when the tray is on.
pub fn set_start_at_login(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).unwrap_or(exe);
    log::line(format!("system: start at login {}", if on { "on" } else { "off" }));
    match Os::current() {
        Some(Os::Windows) => {
            let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            let ran = if on {
                let value = format!("\"{}\" --background", exe.display());
                util::run("reg", &["add", key, "/v", "BlindCraft Launcher", "/t", "REG_SZ", "/d", &value, "/f"])
            } else {
                util::run("reg", &["delete", key, "/v", "BlindCraft Launcher", "/f"])
            }
            .map_err(|e| e.to_string())?;
            if ran.success || !on { Ok(()) } else { Err(ran.stderr.trim().to_string()) }
        }
        Some(Os::MacOs) => {
            let file = autostart_file();
            if on {
                let plist = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>io.github.BlindCraftTeam.Launcher</string><key>ProgramArguments</key><array><string>{}</string><string>--background</string></array><key>RunAtLoad</key><true/></dict></plist>\n",
                    xml_escape(&exe.to_string_lossy())
                );
                util::write_atomic(&file, plist.as_bytes()).map_err(|e| e.to_string())
            } else {
                remove(&file)
            }
        }
        _ => {
            let file = autostart_file();
            if on {
                let exec = match std::env::var("FLATPAK_ID") {
                    Ok(id) => format!("flatpak run {id}"),
                    Err(_) => util::desktop_exec_quote(&exe),
                };
                let text = format!(
                    "[Desktop Entry]\nType=Application\nName=BlindCraft Launcher\nExec={exec} --background\nX-GNOME-Autostart-enabled=true\n"
                );
                util::write_atomic(&file, text.as_bytes()).map_err(|e| e.to_string())
            } else {
                remove(&file)
            }
        }
    }
}

fn remove(file: &Path) -> Result<(), String> {
    match fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The size of a folder and everything in it, in bytes (symbolic links not followed).
pub fn folder_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    fs::read_dir(path).map(|entries| entries.flatten().map(|e| folder_size(&e.path())).sum()).unwrap_or(0)
}

/// Removes everything in the downloads folder.
pub fn clear_download_cache() -> Result<u64, String> {
    let dir = paths::downloads_dir();
    let size = folder_size(&dir);
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    let _ = fs::create_dir_all(&dir);
    log::line(format!("system: download cache cleared ({size} bytes)"));
    Ok(size)
}

/// Resets the launcher: removes its settings and saved GitHub replies. Installed apps, their
/// record and the log stay.
pub fn reset() -> Result<(), String> {
    remove(&paths::settings_file())?;
    match fs::remove_dir_all(paths::cache_dir()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    log::line("system: launcher reset");
    Ok(())
}

/// Facts for a bug report.
pub fn diagnostics() -> String {
    format!(
        "BlindCraft Launcher {}\nSystem: {} {}\nData folder: {}\nLog: {}\nInstalled apps record: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        paths::data_dir().display(),
        crate::log::path().display(),
        paths::records_file().display(),
    )
}

/// Puts a shortcut to an installed app on the desktop. Linux: a `.desktop` file; Windows: a
/// `.lnk`. Returns the shortcut's path.
pub fn add_desktop_shortcut(name: &str, description: &str, record: &crate::records::Record) -> Result<PathBuf, String> {
    use crate::records::How;
    let desktop = dirs::desktop_dir().ok_or("This computer has no desktop folder.")?;
    fs::create_dir_all(&desktop).map_err(|e| e.to_string())?;
    match Os::current() {
        Some(Os::Windows) => {
            let target = match &record.how {
                How::Unpacked { executable, .. } => executable.clone(),
                How::WindowsInstaller { executable: Some(e), .. } => e.clone(),
                _ => return Err("The launcher can't tell which program to point the shortcut at.".into()),
            };
            let link = desktop.join(format!("{name}.lnk"));
            let script = format!(
                "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.TargetPath={};$s.WorkingDirectory={};$s.Description={};$s.Save()",
                util::powershell_quote(&link.to_string_lossy()),
                util::powershell_quote(&target.to_string_lossy()),
                util::powershell_quote(&target.parent().unwrap_or(&target).to_string_lossy()),
                util::powershell_quote(description),
            );
            let ran = util::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).map_err(|e| e.to_string())?;
            if ran.success { Ok(link) } else { Err(ran.stderr.trim().to_string()) }
        }
        Some(Os::Linux) => {
            let exec = match &record.how {
                How::Flatpak { app_id, user } => format!("flatpak run {} {app_id}", if *user { "--user" } else { "--system" }),
                How::AppImage { file } => util::desktop_exec_quote(file),
                How::Unpacked { executable, .. } => util::desktop_exec_quote(executable),
                _ => return Err("The launcher can't tell which program to point the shortcut at.".into()),
            };
            let file = desktop.join(format!("{}.desktop", name.replace(['/', ' '], "-")));
            let text = format!("[Desktop Entry]\nType=Application\nName={name}\nComment={description}\nExec={exec}\nTerminal=false\n");
            util::write_atomic(&file, text.as_bytes()).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&file, fs::Permissions::from_mode(0o755));
            }
            log::line(format!("system: desktop shortcut {}", file.display()));
            Ok(file)
        }
        _ => Err("Desktop shortcuts aren't made on this system. The app is in Applications.".into()),
    }
}
