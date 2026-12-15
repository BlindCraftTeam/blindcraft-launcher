//! Installs, checks, measures, moves and removes a stand-in app through the launcher's own install
//! code, on whatever system it runs on. GitHub's test machines run it (`.github/workflows/
//! platform-tests.yml`) on Ubuntu (.deb, tar.gz), Fedora (.rpm), Windows (zip for you and for
//! everyone), macOS (zip and disk image, for you and for everyone) and inside the launcher's own
//! Flatpak (tar.gz in sandbox-only mode, and a Flatpak bundle).
//!
//!     platform_check <package file> [--everyone] [--expect-sandbox]
//!
//! Set BLINDCRAFT_LAUNCHER_DATA to a scratch folder first. Each step prints a timestamped line;
//! the first thing that isn't as it should be stops it with exit code 1.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use blindcraft_core::catalog::App;
use blindcraft_core::platform;
use blindcraft_native::records::How;
use blindcraft_native::{install, paths, storage, util};

fn step(text: impl AsRef<str>) {
    println!("{} {}", chrono::Local::now().format("%H:%M:%S"), text.as_ref());
}

fn app() -> App {
    App {
        id: "bc-test-app".into(),
        name: "BC Test App".into(),
        description: "A stand-in app for the launcher's platform tests".into(),
        repo: "BlindCraftTeam/bc-test-app".into(),
        publisher: "BlindCraft Team".into(),
        flatpak_ids: vec!["io.github.BlindCraftTeam.Launcher".into()],
        icon_url: None,
    }
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        step(format!("ok: {what}"));
        Ok(())
    } else {
        Err(format!("NOT AS IT SHOULD BE: {what}"))
    }
}

fn flatpak_has(app_id: &str, user: bool) -> bool {
    let scope = if user { "--user" } else { "--system" };
    util::run("flatpak", &["info", scope, app_id]).map(|r| r.success).unwrap_or(false)
}

/// Whether the app is where its record says, with its shortcut.
fn present(how: &How, shortcut: Option<&Path>) -> Result<(), String> {
    match how {
        How::SystemPackage { manager, package, executable } => {
            check(install::system::is_installed(manager, package), &format!("{manager} says {package} is installed"))?;
            check(executable.as_deref().is_some_and(Path::is_file), &format!("its program is there: {executable:?}"))?;
        }
        How::Unpacked { folder, executable } => {
            check(folder.is_dir(), &format!("its folder is there: {}", folder.display()))?;
            check(executable.is_file(), &format!("its program is there: {}", executable.display()))?;
        }
        How::AppImage { file } => check(file.is_file(), &format!("its AppImage is there: {}", file.display()))?,
        How::MacApp { bundle } => check(bundle.is_dir(), &format!("its app bundle is there: {}", bundle.display()))?,
        How::Flatpak { app_id, user } => check(flatpak_has(app_id, *user), &format!("flatpak lists {app_id}"))?,
        How::WindowsInstaller { .. } => {}
    }
    if let Some(s) = shortcut {
        check(s.exists(), &format!("its shortcut is there: {}", s.display()))?;
    }
    Ok(())
}

/// Whether nothing of it is left.
fn gone(how: &How, shortcut: Option<&Path>) -> Result<(), String> {
    match how {
        How::SystemPackage { manager, package, executable } => {
            check(!install::system::is_installed(manager, package), &format!("{manager} no longer lists {package}"))?;
            check(!executable.as_deref().is_some_and(Path::is_file), "its program is gone")?;
        }
        How::Unpacked { folder, .. } => check(!folder.exists(), &format!("its folder is gone: {}", folder.display()))?,
        How::AppImage { file } => check(!file.exists(), "its AppImage is gone")?,
        How::MacApp { bundle } => check(!bundle.exists(), &format!("its app bundle is gone: {}", bundle.display()))?,
        How::Flatpak { app_id, user } => check(!flatpak_has(app_id, *user), &format!("flatpak no longer lists {app_id}"))?,
        How::WindowsInstaller { .. } => {}
    }
    if let Some(s) = shortcut {
        check(!s.exists(), &format!("its shortcut is gone: {}", s.display()))?;
    }
    Ok(())
}

/// What the launcher's `main` does first as a Flatpak (`use_host_folders`): the person's own
/// `~/.local/share` and `~/.config`, not the sandbox's private ones.
fn use_host_folders() {
    if std::env::var_os("FLATPAK_ID").is_none() {
        return;
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return };
    // SAFETY: first thing in main, before any other thread exists.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));
        std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = PathBuf::from(args.first().ok_or("usage: platform_check <package file> [--everyone] [--expect-sandbox]")?);
    let everyone = args.iter().any(|a| a == "--everyone");
    let expect_sandbox = args.iter().any(|a| a == "--expect-sandbox");
    let data = std::env::var_os("BLINDCRAFT_LAUNCHER_DATA").ok_or("set BLINDCRAFT_LAUNCHER_DATA to a scratch folder")?;
    step(format!("data folder {}", PathBuf::from(&data).display()));
    let os = blindcraft_core::Os::current().ok_or("this system isn't one the launcher knows")?;
    step(format!("system {os:?}, in a Flatpak: {}, sandbox only: {}", util::in_flatpak(), util::sandboxed_only()));
    check(util::sandboxed_only() == expect_sandbox, if expect_sandbox { "the launcher sees it can't reach the host" } else { "the launcher isn't in sandbox-only mode" })?;
    paths::set_install_for_everyone(everyone);
    step(format!("installing for {}", if everyone { "everyone" } else { "this user only" }));
    let kinds = install::available_kinds(os);
    step(format!("kinds this system takes, best first: {kinds:?}"));
    let name = file.file_name().and_then(|n| n.to_str()).ok_or("the file has no name")?;
    let info = platform::classify(name).ok_or(format!("{name} isn't read as an app build"))?;
    step(format!("{name} is a {} for {:?}", info.kind, info.os));
    check(kinds.contains(&info.kind), &format!("{} is one of the kinds this system takes", info.kind))?;

    let app = app();
    let record = install::install(&app, "1.0.0", &file, info, None).map_err(|e| format!("install failed: {e}"))?;
    step(format!("installed: {}", record.how.describe()));
    present(&record.how, record.shortcut.as_deref())?;
    // On Linux, the menu reads ~/.local/share/applications: a menu entry anywhere else (the
    // Flatpak's private folder) would never show up.
    if os == blindcraft_core::Os::Linux
        && let Some(s) = record.shortcut.as_deref()
        && let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && std::env::var_os("XDG_DATA_HOME").is_none_or(|d| PathBuf::from(d) == home.join(".local/share"))
    {
        check(s.starts_with(home.join(".local/share/applications")), "its menu entry is where the desktop's menu reads")?;
    }
    if everyone {
        let shared = match &record.how {
            How::Unpacked { folder, .. } => folder.starts_with(paths::windows_all_users_programs_dir()),
            How::MacApp { bundle } => bundle.starts_with("/Applications"),
            How::SystemPackage { .. } => true,
            _ => false,
        };
        check(shared, "it went where every user of this computer has it")?;
    }
    match storage::app_size(&record) {
        Some(bytes) => step(format!("it takes {}", blindcraft_core::release::human_size(bytes))),
        None => return Err("NOT AS IT SHOULD BE: its size couldn't be measured".into()),
    }

    let mut record = record;
    match storage::move_support(&record) {
        storage::MoveSupport::Yes => {
            let target = PathBuf::from(&data).join("moved-here");
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            let moved = storage::move_app(&record, &target).map_err(|e| format!("move failed: {e}"))?;
            step(format!("moved: {}", moved.how.describe()));
            present(&moved.how, moved.shortcut.as_deref())?;
            if let (Some(s), How::Unpacked { executable, .. }) = (&moved.shortcut, &moved.how) {
                if s.extension().is_some_and(|e| e == "desktop") {
                    let text = std::fs::read_to_string(s).map_err(|e| e.to_string())?;
                    check(text.contains(&*executable.to_string_lossy()), "its menu entry points at the new place")?;
                } else if s.extension().is_some_and(|e| e == "lnk") {
                    let script = format!("(New-Object -ComObject WScript.Shell).CreateShortcut({}).TargetPath", util::powershell_quote(&s.to_string_lossy()));
                    let target = util::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).map_err(|e| e.to_string())?;
                    step(format!("its shortcut opens {}", target.stdout.trim()));
                    check(Path::new(target.stdout.trim()) == executable.as_path(), "its Start menu shortcut opens the program in the new place")?;
                }
            }
            gone(&record.how, None)?;
            record = moved;
        }
        storage::MoveSupport::No(why) => step(format!("Move doesn't apply here: {why}")),
    }

    install::uninstall(&app, &record).map_err(|e| format!("uninstall failed: {e}"))?;
    step("uninstalled");
    gone(&record.how, record.shortcut.as_deref())?;
    step("all checks passed");
    Ok(())
}

fn main() -> ExitCode {
    use_host_folders();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            step(e);
            ExitCode::FAILURE
        }
    }
}
