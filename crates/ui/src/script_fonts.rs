//! The system's own fonts for the scripts that Figtree and egui's fonts don't have: Chinese,
//! Japanese, Korean, Arabic, Hebrew, Thai, the Indian scripts, Ethiopic and others. Without them,
//! names and descriptions in those scripts (NVDA add-ons from all over the world) are drawn as
//! boxes. They go after Figtree and egui's fonts, so they draw only the characters those lack.
//!
//! Windows and macOS always ship these fonts, so they are looked up by file. On Linux, fontconfig
//! names the best font it has for each language.
//!
//! The files are mapped into memory, not read: the system loads only the parts of a font that are
//! drawn, so the 20–50 MB of CJK fonts cost next to nothing until Chinese text is shown, and the
//! pages are shared with every other program using the same font.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use egui::FontData;

/// One font file (or one face of a collection) loaded for its script.
pub struct ScriptFont {
    /// The name it is known by in egui's font definitions.
    pub name: String,
    pub data: Arc<FontData>,
}

/// A font file larger than this is left out (the largest CJK collections are about 30 MB).
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The script fonts found on this computer, read once.
pub fn fonts() -> &'static [ScriptFont] {
    static FONTS: OnceLock<Vec<ScriptFont>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let started = std::time::Instant::now();
        let found = load(candidates());
        let bytes: usize = found.iter().map(|f| f.data.bytes().len()).sum();
        blindcraft_native::log::line(format!(
            "fonts: {} script fonts mapped, {} MB of files, in {} ms: {}",
            found.len(),
            bytes / (1024 * 1024),
            started.elapsed().as_millis(),
            found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")
        ));
        found
    })
}

/// Maps each file once, in order, leaving out ones that are missing or too large.
fn load(candidates: Vec<(PathBuf, u32)>) -> Vec<ScriptFont> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (path, index) in candidates {
        if !seen.insert((path.clone(), index)) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if !meta.is_file() || meta.len() > MAX_BYTES {
            continue;
        }
        let blob = match map(&path) {
            Ok(b) => b,
            Err(e) => {
                blindcraft_native::log::line(format!("fonts: {} not read: {e}", path.display()));
                continue;
            }
        };
        let stem = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(ScriptFont { name: format!("script/{stem}#{index}"), data: Arc::new(FontData::from_blob(blob, index)) });
    }
    out
}

/// The font file mapped into memory, or read when it can't be mapped.
fn map(path: &std::path::Path) -> std::io::Result<egui::epaint::text::Blob> {
    let file = std::fs::File::open(path)?;
    // SAFETY: a system font file, opened read-only. A font being replaced while the launcher runs
    // is written as a new file (package managers, Windows' font installer), which leaves this
    // mapping of the old one whole.
    match unsafe { memmap2::Mmap::map(&file) } {
        Ok(map) => Ok(Arc::new(map)),
        Err(_) => Ok(Arc::new(std::fs::read(path)?)),
    }
}

#[cfg(windows)]
fn candidates() -> Vec<(PathBuf, u32)> {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    [
        "segoeui.ttf",  // Arabic, Hebrew, Greek, Armenian, Georgian
        "msyh.ttc",     // Microsoft YaHei: Chinese, Japanese kana, Bopomofo
        "malgun.ttf",   // Malgun Gothic: Korean
        "YuGothR.ttc",  // Yu Gothic: Japanese
        "Nirmala.ttf",  // Nirmala UI: Devanagari, Bengali, Tamil and the other Indian scripts
        "Nirmala.ttc",  // the same, on Windows 11
        "LeelawUI.ttf", // Leelawadee UI: Thai, Lao
        "ebrima.ttf",   // Ebrima: Ethiopic and African scripts
        "mmrtext.ttf",  // Myanmar Text
        "seguisym.ttf", // Segoe UI Symbol: arrows and other symbols
    ]
    .into_iter()
    .map(|f| (dir.join(f), 0))
    .collect()
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<(PathBuf, u32)> {
    [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        "/System/Library/Fonts/SFArabic.ttf",
        "/System/Library/Fonts/GeezaPro.ttc",
        "/System/Library/Fonts/SFHebrew.ttf",
        "/System/Library/Fonts/Supplemental/ArialHB.ttc",
        "/System/Library/Fonts/Thonburi.ttc",
        "/System/Library/Fonts/Kohinoor.ttc",
        "/System/Library/Fonts/Supplemental/Kefa.ttc",
        "/System/Library/Fonts/Kefa.ttc",
        "/System/Library/Fonts/Apple Symbols.ttf",
    ]
    .into_iter()
    .map(|f| (PathBuf::from(f), 0))
    .collect()
}

/// Asks fontconfig, once per language and all at the same time, for its best font.
#[cfg(not(any(windows, target_os = "macos")))]
fn candidates() -> Vec<(PathBuf, u32)> {
    use std::process::{Command, Stdio};
    const LANGS: [&str; 18] =
        ["zh-cn", "zh-tw", "ja", "ko", "ar", "fa", "he", "th", "hi", "bn", "ta", "te", "am", "ka", "hy", "km", "my", "si"];
    let children: Vec<_> = LANGS
        .iter()
        .filter_map(|lang| {
            Command::new("fc-match")
                .args(["-f", "%{file}\n%{index}\n", &format!(":lang={lang}")])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        })
        .collect();
    children
        .into_iter()
        .filter_map(|c| c.wait_with_output().ok())
        .filter_map(|out| {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let mut lines = text.lines();
            let file = lines.next().filter(|f| !f.is_empty())?;
            let index = lines.next().and_then(|i| i.trim().parse().ok()).unwrap_or(0);
            Some((PathBuf::from(file), index))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_repeated_files_are_left_out() {
        let dir = std::env::temp_dir().join(format!("bc-script-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.ttf");
        std::fs::write(&file, b"not really a font").unwrap();
        let found = load(vec![(file.clone(), 0), (dir.join("missing.ttf"), 0), (file.clone(), 0), (file.clone(), 1)]);
        let names: Vec<_> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["script/a.ttf#0", "script/a.ttf#1"]);
        assert_eq!(found[1].data.index, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
