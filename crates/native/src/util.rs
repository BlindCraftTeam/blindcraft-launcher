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

/// A run of a program that has finished: its exit status and what it printed, for the log.
pub struct Ran {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a program and waits for it, logging the command and how it ended.
pub fn run(program: &str, args: &[&str]) -> io::Result<Ran> {
    crate::log::line(format!("run: {program} {}", args.join(" ")));
    let out = std::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).output()?;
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
