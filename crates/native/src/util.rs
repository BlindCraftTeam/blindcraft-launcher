//! Small helpers shared by the other modules.

use std::fs;
use std::io;
use std::path::Path;

use sha2::{Digest, Sha256};

/// Lower-case hex SHA-256 of some bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes a file so that a crash never leaves half of it: to `<path>.tmp`, then renamed.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

/// Text for a file-name or path that is safe inside a `.desktop` `Exec=` line.
pub fn desktop_exec_quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Text that is safe inside a PowerShell single-quoted string.
pub fn powershell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Is the launcher running as a Flatpak? Then the apps it installs and opens live on the host,
/// so every program it runs is run there (`flatpak-spawn --host`).
pub fn in_flatpak() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("FLATPAK_ID").is_some()
}

/// Whether the launcher's Flatpak can run programs on the host (`flatpak-spawn --host`), worked
/// out once per run. Always true outside a Flatpak.
pub fn host_reachable() -> bool {
    static REACHABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REACHABLE.get_or_init(|| {
        if !in_flatpak() {
            return true;
        }
        let ok = std::process::Command::new("flatpak-spawn")
            .args(["--host", "true"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        crate::log::line(if ok { "flatpak: the host can be reached" } else { "flatpak: the host can't be reached; apps are installed and run inside this sandbox" });
        ok
    })
}

/// The launcher is a Flatpak that can't reach the host: apps are unpacked into its own folder
/// and run inside its sandbox, as ArtCraft Launcher does.
pub fn sandboxed_only() -> bool {
    in_flatpak() && !host_reachable()
}

/// A command for `program`, run on the host when the launcher is a Flatpak.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    command_in(program, None)
}

/// A command for `program`, started in folder `dir` when given; run on the host when the
/// launcher is a Flatpak.
pub fn command_in(program: impl AsRef<std::ffi::OsStr>, dir: Option<&Path>) -> std::process::Command {
    if in_flatpak() && host_reachable() {
        let mut c = std::process::Command::new("flatpak-spawn");
        c.arg("--host");
        if let Some(dir) = dir {
            let mut flag = std::ffi::OsString::from("--directory=");
            flag.push(dir);
            c.arg(flag);
        }
        c.arg(program);
        c
    } else {
        let mut c = std::process::Command::new(program);
        if let Some(dir) = dir {
            c.current_dir(dir);
        }
        c
    }
}

/// A run of a program that has finished: its exit status and what it printed, for the log.
pub struct Ran {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a program and waits for it, logging the command and how it ended.
pub fn run(program: &str, args: &[&str]) -> io::Result<Ran> {
    crate::log::line(format!("run: {program} {}", args.join(" ")));
    let mut command = command(program);
    // The launcher has no console: without this, Windows opens a console window for each helper
    // program it runs here (reg, tasklist, powershell), which flashes up and takes focus from
    // where the person was, so a screen reader announces it (2.4.3, 3.2.1). Only for helpers
    // whose output the launcher reads; apps it opens keep their own windows.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.args(args).stdin(std::process::Stdio::null()).output()?;
    let ran = Ran {
        success: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    };
    crate::log::line(format!("run: {program} ended: {}", out.status));
    if !ran.stderr.trim().is_empty() {
        crate::log::line(format!("run: {program} said: {}", ran.stderr.trim()));
    }
    Ok(ran)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn hashes() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn quotes() {
        assert_eq!(desktop_exec_quote(&PathBuf::from("/a b/$x\"%")), r#""/a b/\$x\"%%""#);
        assert_eq!(powershell_quote("it's"), "'it''s'");
    }
}
