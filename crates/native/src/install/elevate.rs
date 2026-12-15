//! Work that needs an administrator: installing for everyone on the computer.
//!
//! - Windows: one PowerShell script run elevated through `Start-Process -Verb RunAs`, so Windows
//!   shows its own permission prompt (User Account Control), read by screen readers. The script
//!   travels base64-encoded (`-EncodedCommand`), so nothing in a path can break out of it, and
//!   every path inside it is a single-quoted PowerShell string.
//! - macOS: `osascript … with administrator privileges`, which shows the system's password
//!   dialog. Every path is single-quoted for the shell, and the shell command is escaped again for
//!   the AppleScript string around it.

use super::InstallError;
use crate::{log, util};

/// Standard base64 of `bytes`.
fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(TABLE[((n >> shift) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `script` as PowerShell's `-EncodedCommand` wants it: UTF-16LE, then base64.
fn encoded_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

/// Runs `script` in an elevated PowerShell and waits for it. Windows asks the person first.
pub fn windows_admin_script(script: &str) -> Result<(), InstallError> {
    super::queue::INSTALLER.alone(|| windows_admin_script_now(script))
}

fn windows_admin_script_now(script: &str) -> Result<(), InstallError> {
    let encoded = encoded_command(&format!("$ErrorActionPreference = 'Stop'\n{script}"));
    let outer = format!(
        "try {{ $p = Start-Process -FilePath powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand','{encoded}'; exit $p.ExitCode }} catch {{ exit 1223 }}"
    );
    log::line("elevate: asking Windows for administrator permission");
    let ran = util::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &outer])?;
    if ran.success {
        return Ok(());
    }
    // 1223: the permission prompt was declined.
    let declined = ran.stdout.contains("1223") || ran.stderr.contains("canceled") || ran.stderr.contains("cancelled");
    Err(InstallError::Failed(if declined {
        "Cancelled: Windows' permission prompt was declined.".into()
    } else {
        format!("The install for everyone didn't finish. {}", ran.stderr.trim())
    }))
}

/// `text` as a single-quoted PowerShell string.
pub fn ps_quote(text: &str) -> String {
    util::powershell_quote(text)
}

/// `text` as a single-quoted POSIX shell word.
pub fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The AppleScript that runs `command` as an administrator.
fn applescript_for(command: &str) -> String {
    let escaped = command.replace('\\', "\\\\").replace('"', "\\\"");
    format!("do shell script \"{escaped}\" with administrator privileges")
}

/// Runs a shell `command` as an administrator on macOS, after the system's password dialog.
pub fn mac_admin_shell(command: &str) -> Result<(), InstallError> {
    super::queue::INSTALLER.alone(|| mac_admin_shell_now(command))
}

fn mac_admin_shell_now(command: &str) -> Result<(), InstallError> {
    log::line("elevate: asking macOS for an administrator password");
    let ran = util::run("osascript", &["-e", &applescript_for(command)])?;
    if ran.success {
        Ok(())
    } else if ran.stderr.contains("-128") {
        Err(InstallError::Failed("Cancelled: the password dialog was closed.".into()))
    } else {
        Err(InstallError::Failed(format!("The install for everyone didn't finish. {}", ran.stderr.trim())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // PowerShell's own: [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('dir'))
        assert_eq!(encoded_command("dir"), "ZABpAHIA");
    }

    #[test]
    fn quoting_keeps_paths_whole() {
        assert_eq!(sh_quote("/Applications/It's Here.app"), r"'/Applications/It'\''s Here.app'");
        assert_eq!(ps_quote(r"C:\Program Files\O'Brien"), r"'C:\Program Files\O''Brien'");
        let script = applescript_for(r#"/usr/bin/ditto '/tmp/a "b"\c' '/Applications/x.app'"#);
        assert_eq!(script, r#"do shell script "/usr/bin/ditto '/tmp/a \"b\"\\c' '/Applications/x.app'" with administrator privileges"#);
    }
}
