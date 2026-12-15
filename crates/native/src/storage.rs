//! How much room each installed app takes, for Settings › Storage (as ArtCraft Launcher's
//! "Space used by apps", MIT OR Apache-2.0, see ATTRIBUTION.md). Walks never follow links, so a
//! link inside an app folder can't pull another disk into the count. Sizes are what the files
//! hold, not what the disk sets aside for them.

use std::path::{Path, PathBuf};

use crate::records::{How, Record};
use crate::{log, records, system, util};

/// The room left for this account on the disk that holds `path`, and the disk's size, in bytes
/// (as ArtCraft Launcher's `native::storage::disk_space`).
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    let folder = path.ancestors().find(|folder| folder.is_dir())?;
    #[cfg(windows)]
    {
        let (mut free, mut total) = (0u64, 0u64);
        winsafe::GetDiskFreeSpaceEx(folder.to_str(), Some(&mut free), Some(&mut total), None).ok()?;
        Some((free, total))
    }
    #[cfg(unix)]
    {
        let stat = rustix::fs::statvfs(folder).ok()?;
        Some((stat.f_bavail.saturating_mul(stat.f_frsize), stat.f_blocks.saturating_mul(stat.f_frsize)))
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = folder;
        None
    }
}

/// Whether the launcher can move an installed app to another folder, and why not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveSupport {
    Yes,
    No(&'static str),
}

/// What Settings › Storage › Move can do with `record`'s app.
pub fn move_support(record: &Record) -> MoveSupport {
    if !record.by_launcher {
        return MoveSupport::No("You installed this copy yourself, so the launcher doesn't move it.");
    }
    if util::sandboxed_only() {
        return MoveSupport::No("Apps the launcher runs inside its own Flatpak stay in its folder.");
    }
    match &record.how {
        How::Unpacked { folder, .. } if writable_parent(folder) => MoveSupport::Yes,
        How::AppImage { file } if writable_parent(file) => MoveSupport::Yes,
        How::Unpacked { .. } | How::AppImage { .. } => {
            MoveSupport::No("Installed for everyone. Moving it needs an administrator, which this can't ask for yet.")
        }
        How::Flatpak { .. } => MoveSupport::No("Flatpak keeps this copy, so the launcher can't move it."),
        How::SystemPackage { .. } => MoveSupport::No("Your system's package tool keeps this copy, so the launcher can't move it."),
        How::WindowsInstaller { .. } => MoveSupport::No("The system's installer keeps this copy, so the launcher can't move it."),
        How::MacApp { .. } => MoveSupport::No("Apps stay in an Applications folder, where macOS looks for them."),
    }
}

/// Whether this account can write where `path` is (to take it out of there).
fn writable_parent(path: &Path) -> bool {
    path.parent().and_then(|p| std::fs::metadata(p).ok()).is_some_and(|m| !m.permissions().readonly())
}

/// Where `record`'s app goes when moved into `folder`: the app's own folder keeps its name, and a
/// version folder (`apps/<id>/<version>`) keeps its app folder above it.
pub fn move_target(record: &Record, folder: &Path) -> Option<PathBuf> {
    match &record.how {
        How::Unpacked { folder: from, .. } => {
            let name = from.file_name()?;
            let above = from.parent().and_then(Path::file_name);
            Some(match above {
                Some(app) if app.to_string_lossy() == record.id => folder.join(app).join(name),
                _ => folder.join(name),
            })
        }
        How::AppImage { file } => Some(folder.join(file.file_name()?)),
        _ => None,
    }
}

/// Moves `record`'s app into `folder`, points its shortcut at the new place, and saves the new
/// record, which it returns. Refused while the app is running, or when something is already
/// where it would go.
pub fn move_app(record: &Record, folder: &Path) -> Result<Record, String> {
    if let MoveSupport::No(why) = move_support(record) {
        return Err(why.to_string());
    }
    if crate::running::is_running(record) {
        return Err("It is running. Close it first.".into());
    }
    let to = move_target(record, folder).ok_or("This copy can't be moved.")?;
    if to.exists() {
        return Err(format!("{} is already there.", to.display()));
    }
    let (from, how) = match &record.how {
        How::Unpacked { folder: from, executable } => {
            let exe = to.join(executable.strip_prefix(from).map_err(|_| "The program isn't inside the app's folder.")?);
            (from.clone(), How::Unpacked { folder: to.clone(), executable: exe })
        }
        How::AppImage { file } => (file.clone(), How::AppImage { file: to.clone() }),
        _ => return Err("This copy can't be moved.".into()),
    };
    log::line(format!("move: {} from {} to {}", record.id, from.display(), to.display()));
    system::move_tree(&from, &to).map_err(|e| format!("It could not be moved: {e}"))?;
    // An app folder left empty (`apps/<id>`) goes too.
    if let Some(parent) = from.parent()
        && parent.file_name().is_some_and(|n| n.to_string_lossy() == record.id)
    {
        let _ = std::fs::remove_dir(parent);
    }
    let mut moved = record.clone();
    moved.how = how;
    if let Some(shortcut) = &record.shortcut
        && let Err(e) = repoint_shortcut(shortcut, &from, &to, &moved)
    {
        log::line(format!("move: the shortcut {} was not changed: {e}", shortcut.display()));
    }
    records::put(moved.clone()).map_err(|e| format!("Moved, but the record could not be saved: {e}"))?;
    log::line(format!("move: {} moved", record.id));
    Ok(moved)
}

/// Points a launcher-made shortcut from `from` to `to`.
fn repoint_shortcut(shortcut: &Path, from: &Path, to: &Path, moved: &Record) -> Result<(), String> {
    match shortcut.extension().and_then(|e| e.to_str()) {
        Some("desktop") => {
            let text = std::fs::read_to_string(shortcut).map_err(|e| e.to_string())?;
            let changed = repointed_desktop(&text, from, to);
            util::write_atomic(shortcut, changed.as_bytes()).map_err(|e| e.to_string())
        }
        Some("lnk") => {
            let How::Unpacked { executable, .. } = &moved.how else { return Ok(()) };
            let working = executable.parent().unwrap_or(executable);
            let script = format!(
                "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.TargetPath={};$s.WorkingDirectory={};$s.Save()",
                util::powershell_quote(&shortcut.to_string_lossy()),
                util::powershell_quote(&executable.to_string_lossy()),
                util::powershell_quote(&working.to_string_lossy()),
            );
            let ran = util::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).map_err(|e| e.to_string())?;
            if ran.success { Ok(()) } else { Err(ran.stderr.trim().to_string()) }
        }
        _ => Ok(()),
    }
}

/// A menu entry with every mention of `from` (in Exec, Path and Icon, quoted or not) made `to`.
pub fn repointed_desktop(text: &str, from: &Path, to: &Path) -> String {
    let (from, to) = (from.to_string_lossy(), to.to_string_lossy());
    text.lines()
        .map(|line| {
            let is_path_key = ["Exec=", "Path=", "Icon=", "TryExec="].iter().any(|k| line.starts_with(k));
            if is_path_key { line.replace(from.as_ref(), to.as_ref()) } else { line.to_string() }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + if text.ends_with('\n') { "\n" } else { "" }
}

/// The bytes `record`'s app takes, or `None` when that can't be told here.
pub fn app_size(record: &Record) -> Option<u64> {
    let bytes = match &record.how {
        How::Unpacked { folder, .. } => system::folder_size(folder),
        How::AppImage { file } => std::fs::symlink_metadata(file).ok()?.len(),
        How::MacApp { bundle } => system::folder_size(bundle),
        How::WindowsInstaller { location: Some(location), .. } => system::folder_size(location),
        How::WindowsInstaller { executable: Some(exe), .. } => system::folder_size(own_folder(exe)?),
        How::WindowsInstaller { .. } => return None,
        How::Flatpak { app_id, user } => {
            let scope = if *user { "--user" } else { "--system" };
            let ran = util::run("flatpak", &["info", scope, "--show-size", app_id]).ok()?;
            if !ran.success {
                return None;
            }
            ran.stdout.trim().parse().ok()?
        }
        How::SystemPackage { manager, package, .. } => package_size(manager, package)?,
    };
    (bytes > 0).then_some(bytes)
}

/// A program's own folder: its parent, unless that is a folder of many apps or a drive's root
/// (`C:\Program Files\x.exe`), which would count other apps too.
fn own_folder(exe: &Path) -> Option<&Path> {
    let folder = exe.parent()?;
    folder.parent().and_then(Path::parent).map(|_| folder)
}

/// A system package's installed size: what its package tool records, or, where it records none
/// (a .deb without `Installed-Size`) and for pacman (which writes it in the system's language),
/// the sizes of the package's own files added up.
fn package_size(manager: &str, package: &str) -> Option<u64> {
    let recorded = match manager {
        // dpkg gives KiB.
        "apt" => util::run("dpkg-query", &["-W", "-f=${Installed-Size}", package])
            .ok()
            .filter(|r| r.success)
            .and_then(|r| r.stdout.trim().parse::<u64>().ok())
            .map(|kib| kib * 1024),
        "dnf" | "zypper" | "rpm" => util::run("rpm", &["-q", "--qf", "%{SIZE}", package]).ok().filter(|r| r.success).and_then(|r| r.stdout.trim().parse().ok()),
        _ => None,
    };
    recorded.filter(|b| *b > 0).or_else(|| files_size(manager, package))
}

/// The sizes of a package's own files, added up.
fn files_size(manager: &str, package: &str) -> Option<u64> {
    let files = crate::install::system::package_files(manager, package);
    if files.is_empty() {
        return None;
    }
    Some(files.iter().filter_map(|f| std::fs::symlink_metadata(f).ok()).filter(|m| m.is_file()).map(|m| m.len()).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_app_keeps_its_app_folder_and_its_entry_follows() {
        let record = Record {
            id: "scancraft".into(),
            version: None,
            how: How::Unpacked { folder: "/d/apps/scancraft/0.1.0".into(), executable: "/d/apps/scancraft/0.1.0/s/scancraft".into() },
            shortcut: None,
            by_launcher: true,
            installed_at: None,
        };
        assert_eq!(move_target(&record, Path::new("/big")), Some(PathBuf::from("/big/scancraft/0.1.0")));
        let zip = Record { how: How::Unpacked { folder: "/p/BlindCraft/TagCraft".into(), executable: "/p/BlindCraft/TagCraft/t.exe".into() }, ..record.clone() };
        assert_eq!(move_target(&zip, Path::new("/big")), Some(PathBuf::from("/big/TagCraft")));
        let entry = "[Desktop Entry]\nName=/d/apps/scancraft/0.1.0\nExec=\"/d/apps/scancraft/0.1.0/s/scancraft\"\nPath=/d/apps/scancraft/0.1.0/s\n";
        let moved = repointed_desktop(entry, Path::new("/d/apps/scancraft/0.1.0"), Path::new("/big/scancraft/0.1.0"));
        assert_eq!(moved, "[Desktop Entry]\nName=/d/apps/scancraft/0.1.0\nExec=\"/big/scancraft/0.1.0/s/scancraft\"\nPath=/big/scancraft/0.1.0/s\n");
    }

    #[test]
    fn free_space_is_read_for_a_folder_not_made_yet() {
        let (free, total) = disk_space(&std::env::temp_dir().join("not-made-yet/below")).unwrap();
        assert!(total > 0 && free <= total);
    }

    #[test]
    fn a_program_in_a_shared_folder_is_not_counted_as_a_folder() {
        assert_eq!(own_folder(Path::new("/opt/apps/Tag/tag.exe")), Some(Path::new("/opt/apps/Tag")));
        assert_eq!(own_folder(Path::new("/apps/tag.exe")), None, "a folder straight under the root is shared");
        assert_eq!(own_folder(Path::new("/tag.exe")), None);
    }

    #[test]
    fn an_unpacked_app_counts_its_folder() {
        let dir = std::env::temp_dir().join(format!("bc-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin/app"), vec![0u8; 1000]).unwrap();
        std::fs::write(dir.join("readme"), vec![0u8; 24]).unwrap();
        let record = Record {
            id: "x".into(),
            version: None,
            how: How::Unpacked { folder: dir.clone(), executable: dir.join("bin/app") },
            shortcut: None,
            by_launcher: true,
            installed_at: None,
        };
        assert_eq!(app_size(&record), Some(1024));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(app_size(&record), None, "a folder that is gone has no size");
    }
}
