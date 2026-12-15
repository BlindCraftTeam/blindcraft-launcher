//! Opening an installed app, detached from the launcher.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::{log, util};
use crate::records::{How, Record};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchError {
    /// The launcher doesn't know which program to start.
    NoProgram,
    Failed(String),
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoProgram => write!(f, "The launcher can't tell which program to start. Open it from your applications menu."),
            Self::Failed(e) => write!(f, "It could not be started ({e})."),
        }
    }
}

impl std::error::Error for LaunchError {}

pub fn open(record: &Record) -> Result<(), LaunchError> {
    open_with(record, "")
}

/// Opens an app with extra arguments (its Launch options), split like a shell would:
/// `--safe "My File.pdf"` is two arguments.
pub fn open_with(record: &Record, options: &str) -> Result<(), LaunchError> {
    let args = split_args(options).map_err(LaunchError::Failed)?;
    let mut command = match &record.how {
        How::Flatpak { app_id, user } => {
            let mut c = util::command("flatpak");
            c.arg("run");
            c.arg(if *user { "--user" } else { "--system" });
            c.arg(app_id);
            c
        }
        How::AppImage { file } => program(file),
        How::Unpacked { executable, .. } if util::sandboxed_only() => {
            // Inside the launcher's sandbox, with its own home folder for its settings.
            let home = crate::install::sandbox_home(executable);
            let _ = std::fs::create_dir_all(&home);
            let mut c = program(executable);
            c.env("HOME", home);
            c
        }
        How::Unpacked { executable, .. } => program(executable),
        How::WindowsInstaller { executable: Some(exe), .. } => program(exe),
        How::WindowsInstaller { executable: None, .. } => return Err(LaunchError::NoProgram),
        How::SystemPackage { executable: Some(exe), .. } => program(exe),
        How::SystemPackage { executable: None, .. } => return Err(LaunchError::NoProgram),
        How::MacApp { bundle } => {
            let mut c = Command::new("open");
            c.arg(bundle);
            if !args.is_empty() {
                c.arg("--args");
            }
            c
        }
    };
    command.args(&args);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    clean_environment(&mut command);
    detach(&mut command);
    log::line(format!("open: {:?}", command));
    let mut child = command.spawn().map_err(|e| {
        log::line(format!("open: failed: {e}"));
        LaunchError::Failed(e.to_string())
    })?;
    // Collect the app when it exits, so no finished process is left behind.
    std::thread::spawn(move || {
        let status = child.wait();
        log::line(format!("open: app ended: {status:?}"));
    });
    Ok(())
}

/// Splits launch options into arguments: spaces separate, quotes group. A quote left open is an
/// error.
pub fn split_args(text: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (None, c) => {
                current.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("A quote isn't closed.".to_string());
    }
    if started {
        args.push(current);
    }
    Ok(args)
}

/// The app runs in its own process group, so it isn't closed with the launcher.
fn detach(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

fn program(path: &Path) -> Command {
    util::command_in(path, path.parent())
}

/// When the launcher itself runs as an AppImage, its own AppImage settings must not leak into the
/// apps it opens.
fn clean_environment(command: &mut Command) {
    if std::env::var_os("APPIMAGE").is_some() {
        for var in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "LD_LIBRARY_PATH", "LD_PRELOAD", "PYTHONHOME", "PYTHONPATH", "GSETTINGS_SCHEMA_DIR", "QT_PLUGIN_PATH", "GDK_PIXBUF_MODULE_FILE"] {
            command.env_remove(var);
        }
    }
}

/// Opens a web address or folder with the system's default program.
pub fn open_path_or_url(target: &str) -> Result<(), LaunchError> {
    let mut command = if cfg!(windows) {
        let mut c = Command::new("explorer");
        c.arg(target);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(target);
        c
    } else {
        let mut c = util::command("xdg-open");
        c.arg(target);
        c
    };
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    clean_environment(&mut command);
    log::line(format!("open: {target}"));
    let mut child = command.spawn().map_err(|e| LaunchError::Failed(e.to_string()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_launch_options() {
        assert_eq!(split_args("--safe \"My File.pdf\" -v").unwrap(), ["--safe", "My File.pdf", "-v"]);
        assert_eq!(split_args("  ").unwrap(), Vec::<String>::new());
        assert_eq!(split_args("a 'b c'").unwrap(), ["a", "b c"]);
        assert!(split_args("\"open").is_err());
    }
}
