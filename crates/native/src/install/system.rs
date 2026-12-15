//! Linux system packages, installed the system's own way, as ArtCraft Launcher does
//! (`install.rs` there, MIT OR Apache-2.0, see ATTRIBUTION.md): a `.deb` with apt-get on the
//! Debian family, an `.rpm` with dnf, zypper or rpm on the Fedora, Red Hat and SUSE families, an
//! Arch package (`.pkg.tar.zst`) with pacman on the Arch family. The family comes from
//! `os-release`, not from whichever tools happen to be on `PATH`.
//!
//! Each runs as root through polkit's `pkexec`, so the desktop shows its own password prompt (on
//! KDE and GNOME a dialog screen readers read). Every program run as root is given as an absolute
//! path from the system's own folders, because `pkexec` would look a bare name up on the caller's
//! `PATH`. The download has already passed its SHA-256 check.

use std::path::{Path, PathBuf};

use blindcraft_core::{App, PackageKind};

use super::InstallError;
use crate::records::{How, Record};
use crate::{log, util};

/// The root-owned folders programs run as root come from.
const SYSTEM_BIN_DIRS: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];
/// apt waits this long for another package tool (a software centre, automatic updates) to let go
/// of its lock, instead of failing at once.
const APT_WAITS: &str = "DPkg::Lock::Timeout=60";

/// A program in the system's own folders.
pub fn system_tool(name: &str) -> Option<PathBuf> {
    SYSTEM_BIN_DIRS.iter().map(|d| Path::new(d).join(name)).find(|p| p.is_file())
}

/// The kind of package the system's family takes, from `os-release` (`ID` and `ID_LIKE`).
pub fn native_kind(os_release: &str) -> Option<PackageKind> {
    let field = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
            .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
            .unwrap_or_default()
    };
    let ids = format!("{} {}", field("ID"), field("ID_LIKE"));
    let has = |names: &[&str]| ids.split_whitespace().any(|id| names.contains(&id));
    if has(&["debian", "ubuntu"]) {
        Some(PackageKind::Deb)
    } else if has(&["fedora", "rhel", "centos", "suse", "opensuse", "sles", "mageia"]) {
        Some(PackageKind::Rpm)
    } else if has(&["arch", "archlinux"]) {
        Some(PackageKind::ArchPkg)
    } else {
        None
    }
}

/// Whether pacman's settings demand a signature on a local package file, which a release's own
/// package doesn't carry ("Required" in `LocalFileSigLevel`; the default is "Optional").
fn pacman_requires_local_sig(policy: &str) -> bool {
    let mut recognized = false;
    let mut required = true;
    for token in policy.split_whitespace() {
        match token {
            "Required" | "PackageRequired" => {
                recognized = true;
                required = true;
            }
            "Optional" | "PackageOptional" | "Never" | "PackageNever" => {
                recognized = true;
                required = false;
            }
            _ => {}
        }
    }
    !recognized || required
}

/// The system package kind this computer can install, if any: its family's, when polkit (or
/// running as root already) and the family's tools are there and the system isn't an image-based
/// (ostree) one.
pub fn system_kind() -> Option<PackageKind> {
    if util::in_flatpak() || (system_tool("pkexec").is_none() && !is_root()) || Path::new("/run/ostree-booted").exists() {
        return None;
    }
    let os = ["/etc/os-release", "/usr/lib/os-release"].iter().find_map(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    match native_kind(&os)? {
        PackageKind::Deb if system_tool("apt-get").is_some() && system_tool("dpkg").is_some() => Some(PackageKind::Deb),
        PackageKind::Rpm if system_tool("rpm").is_some() => Some(PackageKind::Rpm),
        PackageKind::ArchPkg if system_tool("pacman").is_some() => {
            let policy = util::run("pacman-conf", &["LocalFileSigLevel"]).map(|r| r.stdout).unwrap_or_default();
            (!pacman_requires_local_sig(&policy)).then_some(PackageKind::ArchPkg)
        }
        _ => None,
    }
}

/// The kinds of download the launcher installs on this Linux computer, best first: in its own
/// Flatpak, a Flatpak (or, when it can't reach the host's Flatpak, only the tarball, unpacked and
/// run inside its sandbox, since an AppImage can't mount there and a system package needs root);
/// as an AppImage, an AppImage; otherwise the system's own package, then Flatpak, AppImage and
/// the tarball.
pub fn linux_kinds(in_flatpak: bool, is_appimage: bool, flatpak: bool, system: Option<PackageKind>) -> Vec<PackageKind> {
    let mut kinds = Vec::new();
    if in_flatpak && !flatpak {
        return vec![PackageKind::TarGz];
    }
    if in_flatpak {
        kinds.push(if flatpak { PackageKind::Flatpak } else { PackageKind::TarGz });
    } else if is_appimage {
        kinds.push(PackageKind::AppImage);
    } else if let Some(kind) = system {
        kinds.push(kind);
    }
    for kind in [PackageKind::Flatpak, PackageKind::AppImage, PackageKind::TarGz] {
        if (kind != PackageKind::Flatpak || flatpak) && !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

/// Runs `args` as root through `pkexec`, with the program as an absolute path. `pkexec` exits 126
/// when the password prompt is dismissed and 127 when permission is refused.
/// Whether this program runs as root.
fn is_root() -> bool {
    #[cfg(unix)]
    {
        rustix::process::geteuid().is_root()
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn as_root(args: &[&str]) -> Result<(), InstallError> {
    let (program, rest) = args.split_first().ok_or_else(|| InstallError::Failed("there is no command to run".into()))?;
    // Already root (the launcher run as root, or a test machine): no password to ask for.
    if is_root() {
        let tool = system_tool(program).ok_or(InstallError::MissingTool("the package tool"))?;
        log::line(format!("system: as root already: {} {}", tool.display(), rest.join(" ")));
        let out = std::process::Command::new(&tool)
            .args(rest)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| InstallError::Failed(format!("{} could not be started ({e}).", tool.display())))?;
        let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
        log::line(format!("system: ended: {}{}", out.status, if said.is_empty() { String::new() } else { format!(": {said}") }));
        return match out.status.code() {
            Some(0) => Ok(()),
            Some(c) => Err(InstallError::Failed(format!("The system's package tool stopped with error {c}. {}", last_line(&said)))),
            None => Err(InstallError::Failed("The system's package tool was interrupted.".into())),
        };
    }
    let pkexec = system_tool("pkexec").ok_or(InstallError::MissingTool("pkexec"))?;
    let program = system_tool(program).ok_or(InstallError::MissingTool(match *program {
        "apt-get" => "apt-get",
        "dpkg" => "dpkg",
        "dnf" => "dnf",
        "zypper" => "zypper",
        "rpm" => "rpm",
        "pacman" => "pacman",
        _ => "the package tool",
    }))?;
    log::line(format!("system: pkexec {} {}", program.display(), rest.join(" ")));
    let out = std::process::Command::new(pkexec).arg(&program).args(rest).stdin(std::process::Stdio::null()).output().map_err(|e| {
        InstallError::Failed(format!("The password prompt could not be shown ({e})."))
    })?;
    let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
    log::line(format!("system: ended: {}{}", out.status, if said.is_empty() { String::new() } else { format!(": {said}") }));
    match out.status.code() {
        Some(0) => Ok(()),
        Some(126) => Err(InstallError::Failed("Cancelled: the password prompt was closed.".into())),
        Some(127) => Err(InstallError::Failed("Permission was refused, or no password prompt could be shown.".into())),
        Some(c) => Err(InstallError::Failed(format!("The system's package tool stopped with error {c}. {}", last_line(&said)))),
        None => Err(InstallError::Failed("The system's package tool was interrupted.".into())),
    }
}

fn last_line(text: &str) -> &str {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim()
}

/// The package tool used for `kind` here, as recorded.
pub fn manager_for(kind: PackageKind) -> Option<&'static str> {
    match kind {
        PackageKind::Deb => Some("apt"),
        PackageKind::Rpm if system_tool("dnf").is_some() => Some("dnf"),
        PackageKind::Rpm if system_tool("zypper").is_some() => Some("zypper"),
        PackageKind::Rpm => Some("rpm"),
        PackageKind::ArchPkg => Some("pacman"),
        _ => None,
    }
}

/// The command that installs, upgrades or reinstalls a downloaded package with `manager`.
pub fn install_command(manager: &str) -> Option<&'static [&'static str]> {
    Some(match manager {
        // apt resolves dependencies; `--reinstall` installs when absent, upgrades or downgrades
        // when versions differ, and restores files when reinstalling the same version.
        "apt" => &["apt-get", "-o", APT_WAITS, "install", "-y", "--allow-downgrades", "--reinstall"],
        "dnf" => &["dnf", "install", "-y"],
        "zypper" => &["zypper", "--non-interactive", "install", "--allow-unsigned-rpm", "--force"],
        "rpm" => &["rpm", "-U", "--replacepkgs"],
        "pacman" => &["pacman", "-U", "--noconfirm"],
        _ => return None,
    })
}

/// The command that removes an installed package with `manager`.
pub fn remove_command(manager: &str) -> Option<&'static [&'static str]> {
    Some(match manager {
        "apt" => &["apt-get", "-o", APT_WAITS, "remove", "-y"],
        "dnf" => &["dnf", "remove", "-y"],
        "zypper" => &["zypper", "--non-interactive", "remove"],
        "rpm" => &["rpm", "-e"],
        "pacman" => &["pacman", "-R", "--noconfirm"],
        _ => return None,
    })
}

/// The package name inside a downloaded package file.
fn package_name(kind: PackageKind, file: &Path) -> Result<String, InstallError> {
    let f = file.to_string_lossy();
    let (program, args): (&str, Vec<&str>) = match kind {
        PackageKind::Deb => ("dpkg-deb", vec!["-f", &f, "Package"]),
        PackageKind::Rpm => ("rpm", vec!["-qp", "--nosignature", "--queryformat", "%{NAME}", &f]),
        PackageKind::ArchPkg => ("pacman", vec!["-Qqp", &f]),
        other => return Err(InstallError::Unsupported(other)),
    };
    let ran = util::run(program, &args).map_err(|e| InstallError::Failed(format!("The package could not be read ({e}).")))?;
    let name = ran.stdout.split_whitespace().next().unwrap_or("").to_string();
    if !ran.success || name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "+-._@".contains(c)) {
        return Err(InstallError::Failed("The package's name could not be read from the download.".into()));
    }
    Ok(name)
}

/// Whether `package` is installed with `manager` now.
pub fn is_installed(manager: &str, package: &str) -> bool {
    let ran = match manager {
        "apt" => util::run("dpkg-query", &["-W", "-f=${Status}", package]).map(|r| r.success && r.stdout.contains("install ok installed")),
        "dnf" | "zypper" | "rpm" => util::run("rpm", &["-q", package]).map(|r| r.success),
        "pacman" => util::run("pacman", &["-Q", package]).map(|r| r.success),
        _ => return false,
    };
    ran.unwrap_or(false)
}

/// The files `package` put on the computer.
pub fn package_files(manager: &str, package: &str) -> Vec<PathBuf> {
    let ran = match manager {
        "apt" => util::run("dpkg", &["-L", package]),
        "dnf" | "zypper" | "rpm" => util::run("rpm", &["-ql", package]),
        "pacman" => util::run("pacman", &["-Qlq", package]),
        _ => return Vec::new(),
    };
    ran.ok().filter(|r| r.success).map(|r| r.stdout.lines().map(|l| PathBuf::from(l.trim())).filter(|p| p.is_absolute()).collect()).unwrap_or_default()
}

/// The program a package's app starts with: the one in a system bin folder named after the app
/// or the package, else its only program there.
pub fn package_program(app_id: &str, package: &str, files: &[PathBuf]) -> Option<PathBuf> {
    let programs: Vec<&PathBuf> = files
        .iter()
        .filter(|p| p.parent().is_some_and(|d| d == Path::new("/usr/bin") || d == Path::new("/bin") || d == Path::new("/usr/local/bin")))
        .collect();
    let named = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).is_some_and(|n| n == app_id || n == package.to_ascii_lowercase());
    programs.iter().copied().find(|p| named(p)).or_else(|| (programs.len() == 1).then(|| programs[0])).cloned()
}

/// Installs (or updates) a downloaded system package. The record keeps the package tool and the
/// package's name, for opening, updating and removing it later.
pub fn install_package(app: &App, kind: PackageKind, file: &Path) -> Result<Record, InstallError> {
    let manager = manager_for(kind).ok_or(InstallError::Unsupported(kind))?;
    let package = package_name(kind, file)?;
    log::line(format!("system: {} is package {package}; installing with {manager}", app.name));
    let command = install_command(manager).ok_or(InstallError::Unsupported(kind))?;
    in_turn(command, &file.to_string_lossy())?;
    if !is_installed(manager, &package) {
        return Err(InstallError::Failed(format!("The system's package tool finished, but {package} isn't installed.")));
    }
    let files = package_files(manager, &package);
    let executable = package_program(&app.id, &package, &files);
    Ok(Record {
        id: app.id.clone(),
        version: None,
        how: How::SystemPackage { manager: manager.to_string(), package, executable },
        shortcut: None,
        by_launcher: true,
        installed_at: None,
    })
}

/// Removes an installed system package.
pub fn remove_package(manager: &str, package: &str) -> Result<(), InstallError> {
    let command = remove_command(manager).ok_or_else(|| InstallError::Failed(format!("The launcher doesn't know how to remove a {manager} package.")))?;
    in_turn(command, package)
}

/// Runs `command target` as root in the system installer's queue: jobs waiting for the same
/// command go into one call, so the password is asked for once.
fn in_turn(command: &[&str], target: &str) -> Result<(), InstallError> {
    super::queue::INSTALLER
        .batched(command, target, &|command, targets| {
            let args: Vec<&str> = command.iter().chain(targets).map(String::as_str).collect();
            as_root(&args).map_err(|e| e.to_string())
        })
        .map_err(InstallError::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_from_os_release() {
        assert_eq!(native_kind("ID=ubuntu\nID_LIKE=debian\n"), Some(PackageKind::Deb));
        assert_eq!(native_kind("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"), Some(PackageKind::Deb));
        assert_eq!(native_kind("ID=fedora\n"), Some(PackageKind::Rpm));
        assert_eq!(native_kind("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"), Some(PackageKind::Rpm));
        assert_eq!(native_kind("ID=\"endeavouros\"\nID_LIKE=\"arch\"\n"), Some(PackageKind::ArchPkg));
        assert_eq!(native_kind("ID=arch\n"), Some(PackageKind::ArchPkg));
        assert_eq!(native_kind("ID=nixos\n"), None);
    }

    #[test]
    fn pacman_signature_policy() {
        assert!(!pacman_requires_local_sig("PackageOptional\nPackageTrustedOnly"));
        assert!(!pacman_requires_local_sig("Optional"));
        assert!(pacman_requires_local_sig("Required DatabaseOptional"));
        assert!(pacman_requires_local_sig(""));
    }

    #[test]
    fn kinds_in_order() {
        use PackageKind::*;
        assert_eq!(linux_kinds(false, false, true, Some(Deb)), [Deb, Flatpak, AppImage, TarGz]);
        assert_eq!(linux_kinds(false, false, false, Some(ArchPkg)), [ArchPkg, AppImage, TarGz]);
        assert_eq!(linux_kinds(false, false, true, None), [Flatpak, AppImage, TarGz]);
        assert_eq!(linux_kinds(false, true, true, Some(Rpm)), [AppImage, Flatpak, TarGz]);
        assert_eq!(linux_kinds(true, false, true, Some(Deb)), [Flatpak, AppImage, TarGz]);
        assert_eq!(linux_kinds(true, false, false, None), [TarGz]);
    }

    #[test]
    fn commands() {
        assert_eq!(install_command("pacman"), Some(&["pacman", "-U", "--noconfirm"][..]));
        assert_eq!(remove_command("apt"), Some(&["apt-get", "-o", "DPkg::Lock::Timeout=60", "remove", "-y"][..]));
        assert_eq!(install_command("snap"), None);
    }

    #[test]
    fn the_program_of_a_package() {
        let files: Vec<PathBuf> = ["/usr/share/applications/x.desktop", "/usr/bin/scancraft", "/usr/bin/scancraft-helper", "/usr/lib/x.so"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(package_program("scancraft", "scancraft", &files), Some(PathBuf::from("/usr/bin/scancraft")));
        let one: Vec<PathBuf> = ["/usr/bin/blindcraft-launcher"].into_iter().map(PathBuf::from).collect();
        assert_eq!(package_program("launcher", "io.github.x", &one), Some(PathBuf::from("/usr/bin/blindcraft-launcher")));
        assert_eq!(package_program("a", "a", &files), None);
    }
}
