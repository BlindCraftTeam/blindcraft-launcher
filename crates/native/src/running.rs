//! Is an installed app open right now? Apps are never replaced or removed while they run.

use std::path::Path;

use crate::records::{How, Record};
use crate::util;

pub fn is_running(record: &Record) -> bool {
    match &record.how {
        How::Flatpak { app_id, .. } => util::run("flatpak", &["ps", "--columns=application"])
            .is_ok_and(|r| r.stdout.lines().any(|l| l.trim() == app_id)),
        How::AppImage { file } => any_process_from(file),
        How::Unpacked { folder, executable } => {
            if cfg!(windows) {
                windows_image_running(executable)
            } else {
                any_process_from(folder)
            }
        }
        How::WindowsInstaller { executable: Some(exe), .. } => windows_image_running(exe),
        How::WindowsInstaller { executable: None, .. } => false,
        How::SystemPackage { executable: Some(exe), .. } => any_process_from(exe),
        How::SystemPackage { executable: None, .. } => false,
        How::MacApp { bundle } => {
            let exe_dir = bundle.join("Contents").join("MacOS");
            util::run("pgrep", &["-f", &exe_dir.to_string_lossy()]).is_ok_and(|r| r.success)
        }
    }
}

/// Linux: a process whose program is `path` or lies under it (`/proc/<pid>/exe`).
fn any_process_from(path: &Path) -> bool {
    if util::in_flatpak() && util::host_reachable() {
        // The sandbox's /proc shows only its own processes: ask the host.
        return util::run("pgrep", &["-f", &path.to_string_lossy()]).is_ok_and(|r| r.success);
    }
    let Ok(entries) = std::fs::read_dir("/proc") else { return false };
    entries.flatten().any(|entry| {
        let is_pid = entry.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit());
        is_pid && std::fs::read_link(entry.path().join("exe")).is_ok_and(|exe| exe.starts_with(path))
    })
}

/// Windows: a process with the same program file name (`tasklist`).
pub fn windows_image_running(executable: &Path) -> bool {
    let Some(name) = executable.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return false };
    let filter = format!("IMAGENAME eq {name}");
    util::run("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"])
        .is_ok_and(|r| r.stdout.to_lowercase().contains(&format!("\"{name}\"")))
}
