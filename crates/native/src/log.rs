//! The launcher's log: `logs/blindcraft-launcher.log` in the data folder, one timestamped line
//! per step, written and flushed as it happens. The two runs before are kept as `.1.log` and
//! `.2.log`.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static FILE: Mutex<Option<File>> = Mutex::new(None);

/// The current log file's path.
pub fn path() -> PathBuf {
    crate::paths::logs_dir().join("blindcraft-launcher.log")
}

/// Opens a new log for this run, keeping the two before it.
pub fn init() {
    init_as("blindcraft-launcher");
}

/// [`init`] under another name: `logs/<name>.log`, with `<name>.1.log` and `<name>.2.log` kept.
/// The MCP server logs as `blindcraft-launcher-mcp`, so it never turns over the window's log.
pub fn init_as(name: &str) {
    let dir = crate::paths::logs_dir();
    let _ = fs::create_dir_all(&dir);
    let current = dir.join(format!("{name}.log"));
    let one = dir.join(format!("{name}.1.log"));
    let two = dir.join(format!("{name}.2.log"));
    let _ = fs::rename(&one, &two);
    let _ = fs::rename(&current, &one);
    let file = OpenOptions::new().create(true).append(true).open(&current).ok();
    if let Ok(mut slot) = FILE.lock() {
        *slot = file;
    }
    line(format!("{} {} started", blindcraft_core::catalog::LAUNCHER_NAME, env!("CARGO_PKG_VERSION")));
}

/// Writes one line: `2026-12-13 11:47:01 <text>`. Also printed to stderr.
pub fn line(text: impl AsRef<str>) {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let text = format!("{stamp} {}", text.as_ref());
    eprintln!("{text}");
    if let Ok(mut slot) = FILE.lock()
        && let Some(file) = slot.as_mut()
    {
        let _ = writeln!(file, "{text}");
        let _ = file.flush();
    }
}
