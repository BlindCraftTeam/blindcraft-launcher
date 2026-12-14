//! Unpacking tar.gz and zip builds, and finding the program inside.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::log;

/// Unpacks a `.tar.gz` into `dest` (which must not exist yet). Paths that would leave `dest` are
/// refused by the tar crate.
pub fn untar_gz(file: &Path, dest: &Path) -> io::Result<()> {
    log::line(format!("unpack: {} -> {}", file.display(), dest.display()));
    fs::create_dir_all(dest)?;
    let gz = flate2::read::GzDecoder::new(File::open(file)?);
    let mut archive = tar::Archive::new(gz);
    archive.set_preserve_permissions(true);
    archive.set_overwrite(true);
    archive.unpack(dest)?;
    Ok(())
}

/// Unpacks a `.zip` into `dest`. Entries with unsafe paths are skipped.
pub fn unzip(file: &Path, dest: &Path) -> io::Result<()> {
    log::line(format!("unpack: {} -> {}", file.display(), dest.display()));
    fs::create_dir_all(dest)?;
    let mut archive = zip::ZipArchive::new(File::open(file)?).map_err(io::Error::other)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(io::Error::other)?;
        let Some(relative) = entry.enclosed_name() else {
            log::line(format!("unpack: skipped unsafe path {}", entry.name()));
            continue;
        };
        let out = dest.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut target = File::create(&out)?;
        io::copy(&mut entry, &mut target)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o7777))?;
        }
    }
    Ok(())
}

/// Every file under `root`, up to `depth` folders down.
fn files_under(root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && depth > 0 {
            files_under(&path, depth - 1, out);
        } else if kind.is_file() {
            out.push(path);
        }
    }
}

fn is_executable(path: &Path, windows: bool) -> bool {
    if windows {
        return path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::metadata(path) else { return false };
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
        // A real program, not a script or library with the bit set.
        let mut magic = [0u8; 4];
        use std::io::Read;
        File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == b"\x7fELF"
            && !path.to_string_lossy().contains(".so")
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The app's program inside an unpacked build: a file named like the app (`scancraft`,
/// `ScanCraft.exe`), preferring one in a `bin` folder; else the only program there is.
pub fn find_executable(root: &Path, app_id: &str, windows: bool) -> Option<PathBuf> {
    let mut files = Vec::new();
    files_under(root, 4, &mut files);
    let programs: Vec<PathBuf> = files.into_iter().filter(|p| is_executable(p, windows)).collect();
    let named = |p: &&PathBuf| {
        p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(app_id))
    };
    let in_bin = |p: &&PathBuf| p.parent().and_then(Path::file_name).is_some_and(|n| n == "bin");
    if let Some(p) = programs.iter().filter(named).find(in_bin).or_else(|| programs.iter().find(named)) {
        return Some(p.clone());
    }
    let without_uninstallers: Vec<&PathBuf> = programs
        .iter()
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("unins")))
        .collect();
    match without_uninstallers.as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

/// An icon for the app inside an unpacked build: an `.svg`, or the largest `.png`, whose name
/// contains the app's id.
pub fn find_icon(root: &Path, app_id: &str) -> Option<PathBuf> {
    let mut files = Vec::new();
    files_under(root, 8, &mut files);
    let matches = |p: &PathBuf, ext: &str| {
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
            && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains(app_id))
    };
    if let Some(svg) = files.iter().find(|p| matches(p, "svg")) {
        return Some(svg.clone());
    }
    files
        .iter()
        .filter(|p| matches(p, "png"))
        .max_by_key(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_named_program_on_windows() {
        let dir = std::env::temp_dir().join(format!("bcl-unpack-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ScanCraft")).unwrap();
        fs::write(dir.join("ScanCraft/helper.exe"), b"x").unwrap();
        fs::write(dir.join("ScanCraft/ScanCraft.exe"), b"x").unwrap();
        fs::write(dir.join("ScanCraft/scancraft.png"), b"x").unwrap();
        assert_eq!(find_executable(&dir, "scancraft", true).unwrap(), dir.join("ScanCraft/ScanCraft.exe"));
        assert_eq!(find_icon(&dir, "scancraft").unwrap(), dir.join("ScanCraft/scancraft.png"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
