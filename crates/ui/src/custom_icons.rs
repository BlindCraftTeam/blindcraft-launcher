//! Your own picture for an app's icon, as ArtCraft Launcher's `custom_icons.rs` (MIT OR
//! Apache-2.0, see ATTRIBUTION.md). It is kept as a PNG in the launcher's data folder
//! (`app-icon-overrides/<app>.png`), shown on the app's card, table row and details, and, with
//! "Update app shortcuts" on, on the shortcut the launcher made for the app.

use std::io::Read;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, ImageReader};

use blindcraft_native::{log, paths, util};

/// The picture formats an icon may be picked in, and their file endings for the dialog. The kind
/// is read from the file's first bytes, never from its name.
const FORMATS: [ImageFormat; 4] = [ImageFormat::Png, ImageFormat::Ico, ImageFormat::Jpeg, ImageFormat::Bmp];
const ENDINGS: [&str; 5] = ["png", "ico", "jpg", "jpeg", "bmp"];
/// The largest picture file read.
const MAX_BYTES: usize = 4 * 1024 * 1024;

pub fn folder() -> PathBuf {
    paths::data_dir().join("app-icon-overrides")
}

/// An app id as a file name: letters, digits, '-', '_' and '.', nothing that leaves the folder.
fn safe_id(id: &str) -> Option<&str> {
    let ok = !id.is_empty() && !id.starts_with('.') && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then_some(id)
}

fn destination(id: &str) -> Result<PathBuf, String> {
    let id = safe_id(id).ok_or_else(|| format!("{id} can't have a custom icon"))?;
    Ok(folder().join(format!("{id}.png")))
}

/// Reads a picture, bounded in bytes and in decoded size.
fn decode(bytes: Vec<u8>) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    if !reader.format().is_some_and(|format| FORMATS.contains(&format)) {
        return Err("Pick a PNG, ICO, JPEG or BMP picture.".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|e| format!("The picture could not be read: {e}"))
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("The picture is larger than 4 MB.".into());
    }
    Ok(bytes)
}

pub fn texture(image: &DynamicImage) -> egui::ColorImage {
    let pixels = image.to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied([pixels.width() as usize, pixels.height() as usize], pixels.as_raw())
}

/// The custom icon of every app that has one, as (app id, picture).
pub fn load_all() -> Vec<(String, egui::ColorImage)> {
    let Ok(entries) = std::fs::read_dir(folder()) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".png")) else { continue };
        // Copies for shortcuts are named "<app>-<fingerprint>.png"; they aren't icons of their own.
        if id.contains("--") {
            continue;
        }
        match read_file(&path).and_then(decode) {
            Ok(image) => out.push((id.to_string(), texture(&image))),
            Err(e) => log::line(format!("custom icon: {} could not be read: {e}", path.display())),
        }
    }
    out
}

/// Asks for a picture with the system's file dialog. `None` when the dialog was closed.
pub fn pick(app_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(format!("Choose an icon for {app_name}")).add_filter("PNG, ICO, JPEG or BMP picture", &ENDINGS).pick_file()
}

/// Makes `source` the app's icon: read, made 256 pixels at most, and saved as a PNG.
pub fn set(id: &str, source: &Path) -> Result<egui::ColorImage, String> {
    let path = destination(id)?;
    let image = decode(read_file(source)?)?.thumbnail(256, 256);
    let mut png = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png).map_err(|e| e.to_string())?;
    util::write_atomic(&path, &png).map_err(|e| e.to_string())?;
    log::line(format!("custom icon: {id} now uses {}", source.display()));
    Ok(texture(&image))
}

/// Takes the app's custom icon away.
pub fn reset(id: &str) -> Result<(), String> {
    match std::fs::remove_file(destination(id)?) {
        Ok(()) => {
            log::line(format!("custom icon: {id} back to its own icon"));
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// A short, stable name for `bytes` (FNV-1a), so a new picture is a new file: desktops and
/// Windows keep showing the old picture for a path they have drawn before.
fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The app's custom icon as a file for its shortcut: a fingerprinted PNG copy (Linux), or an
/// `.ico` (Windows), written if it isn't there yet. `None` when the app has no custom icon.
///
/// These files are kept after Reset: a shortcut the person changed since may still name one.
pub fn shortcut_file(id: &str) -> Result<Option<PathBuf>, String> {
    let png = destination(id)?;
    let Ok(bytes) = std::fs::read(&png) else { return Ok(None) };
    let name = format!("{id}--{}", fingerprint(&bytes));
    if cfg!(windows) {
        let ico = png.with_file_name(format!("{name}.ico"));
        if !ico.exists() {
            // An .ico is 256 pixels at most and needs an alpha channel.
            let picture = DynamicImage::ImageRgba8(decode(bytes)?.thumbnail(256, 256).to_rgba8());
            let mut out = Vec::new();
            picture.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Ico).map_err(|e| e.to_string())?;
            util::write_atomic(&ico, &out).map_err(|e| e.to_string())?;
        }
        Ok(Some(ico))
    } else {
        let copy = png.with_file_name(format!("{name}.png"));
        if !copy.exists() {
            util::write_atomic(&copy, &bytes).map_err(|e| e.to_string())?;
        }
        Ok(Some(copy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_never_leave_the_folder() {
        assert_eq!(safe_id("tagcraft"), Some("tagcraft"));
        assert_eq!(safe_id("DesktopEditors"), Some("DesktopEditors"));
        assert_eq!(safe_id("../x"), None);
        assert_eq!(safe_id(".hidden"), None);
        assert_eq!(safe_id("a/b"), None);
        assert_eq!(safe_id(""), None);
    }

    #[test]
    fn only_pictures_are_read() {
        assert!(decode(b"not a picture".to_vec()).is_err());
        let mut png = Vec::new();
        DynamicImage::new_rgba8(4, 4).write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png).unwrap();
        assert_eq!(decode(png).unwrap().width(), 4);
    }

    #[test]
    fn a_new_picture_gets_a_new_name() {
        assert_ne!(fingerprint(b"one"), fingerprint(b"two"));
        assert_eq!(fingerprint(b"one"), fingerprint(b"one"));
    }
}
