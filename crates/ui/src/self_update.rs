//! Updating the launcher itself: download the new release's build for this copy's kind
//! (AppImage, Flatpak, a .deb, .rpm or Arch package, Windows installer, macOS disk image), check
//! its SHA-256, put it in place of this copy, start it, and quit. A system package is installed
//! with the system's package tool, through its password prompt, as the launcher installs other
//! apps' packages. Any other kind of copy gets a Download button instead.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use blindcraft_core::platform::{self, FileInfo};
use blindcraft_core::{Asset, Os, PackageKind, Release};
use blindcraft_native::{download, log, paths, util};

use crate::app::LauncherApp;

/// What kind of copy this is, for updating it in place.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Copy {
    AppImage(PathBuf),
    Flatpak(String),
    Windows,
    MacApp(PathBuf),
    /// Installed from the system's own kind of package (`/usr/bin/blindcraft-launcher`).
    SystemPackage(PackageKind),
}

/// The package the launcher's own .deb, .rpm and Arch package are called.
const PACKAGE: &str = "blindcraft-launcher";

/// A Linux copy installed from a system package: its program is the one a package put in
/// `/usr/bin`, the system takes that `kind` of package, and its package tool lists the
/// launcher's package (`listed`).
fn system_copy(exe: &std::path::Path, kind: Option<PackageKind>, listed: impl FnOnce(PackageKind) -> bool) -> Option<Copy> {
    let kind = kind?;
    (exe == std::path::Path::new("/usr/bin/blindcraft-launcher") && listed(kind)).then_some(Copy::SystemPackage(kind))
}

fn this_copy() -> Option<Copy> {
    if let Some(app_id) = std::env::var_os("FLATPAK_ID") {
        return Some(Copy::Flatpak(app_id.to_string_lossy().into_owned()));
    }
    if let Some(file) = std::env::var_os("APPIMAGE") {
        return Some(Copy::AppImage(PathBuf::from(file)));
    }
    match Os::current()? {
        Os::Windows => Some(Copy::Windows),
        Os::MacOs => {
            let exe = std::env::current_exe().ok()?;
            exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(|p| Copy::MacApp(p.to_path_buf()))
        }
        Os::Linux => {
            let exe = std::env::current_exe().ok()?;
            system_copy(&exe, blindcraft_native::install::system::system_kind(), |kind| {
                blindcraft_native::install::system::manager_for(kind).is_some_and(|m| blindcraft_native::install::system::is_installed(m, PACKAGE))
            })
        }
    }
}

/// The new release's file for this copy.
fn asset_for(release: &Release, copy: &Copy) -> Option<(Asset, FileInfo)> {
    let (os, arch) = (Os::current()?, blindcraft_core::Arch::current()?);
    let want = match copy {
        Copy::AppImage(_) => PackageKind::AppImage,
        Copy::Flatpak(_) => PackageKind::Flatpak,
        Copy::Windows => PackageKind::SetupExe,
        Copy::MacApp(_) => PackageKind::Dmg,
        Copy::SystemPackage(kind) => *kind,
    };
    platform::downloads(&release.assets)
        .into_iter()
        .find(|(_, info)| info.os == os && info.kind == want && info.arch.is_none_or(|a| a == arch))
        .map(|(a, i)| (a.clone(), i))
}

impl LauncherApp {
    /// Whether this copy can replace itself with the newer release.
    pub(crate) fn can_self_update(&self) -> bool {
        match (this_copy(), &self.launcher_update) {
            (Some(copy), Some(release)) => asset_for(release, &copy).is_some(),
            _ => false,
        }
    }

    pub(crate) fn self_update(&mut self, ctx: &egui::Context) {
        let (Some(copy), Some(release)) = (this_copy(), self.launcher_update.clone()) else { return };
        let Some((asset, _)) = asset_for(&release, &copy) else { return };
        self.set_status(format!("Downloading BlindCraft Launcher {}.", release.version_text()));
        let (client, ctx) = (self.client.clone(), ctx.clone());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = download::download(&client, &asset, &paths::downloads_dir(), &AtomicBool::new(false), |_, _| {})
                .map_err(|e| e.to_string())
                .and_then(|file| apply(&copy, &file));
            let text = match result {
                Ok(()) => "restart".to_string(),
                Err(e) => format!("BlindCraft Launcher was not updated: {e}"),
            };
            let _ = tx.send(crate::app::Msg::SelfUpdate(text));
            ctx.request_repaint();
        });
    }
}

/// Puts the downloaded, checked file in place of this copy and starts the new one.
fn apply(copy: &Copy, file: &std::path::Path) -> Result<(), String> {
    log::line(format!("self-update: applying {}", file.display()));
    match copy {
        Copy::AppImage(target) => {
            let staged = target.with_extension("AppImage.new");
            std::fs::copy(file, &staged).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
            }
            std::fs::rename(&staged, target).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(file);
            std::process::Command::new(target).arg("--after-update").spawn().map_err(|e| e.to_string())?;
        }
        Copy::Flatpak(app_id) => {
            let path = file.to_string_lossy();
            let ran = util::run("flatpak", &["install", "--user", "--noninteractive", "--reinstall", "--bundle", &path])
                .map_err(|e| e.to_string())?;
            if !ran.success {
                return Err(ran.stderr.trim().to_string());
            }
            let _ = std::fs::remove_file(file);
            util::command("flatpak").args(["run", app_id]).spawn().map_err(|e| e.to_string())?;
        }
        Copy::Windows => {
            // The installer replaces this copy once it has quit, with no screens (/S), and starts
            // the new one (/after-update, the launcher's own installer only).
            std::process::Command::new(file).args(["/S", "/after-update"]).spawn().map_err(|e| e.to_string())?;
        }
        Copy::MacApp(bundle) => {
            let mount = paths::downloads_dir().join("mount-launcher");
            std::fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
            let (f, m) = (file.to_string_lossy(), mount.to_string_lossy());
            let ran = util::run("hdiutil", &["attach", "-nobrowse", "-readonly", "-mountpoint", &m, &f]).map_err(|e| e.to_string())?;
            if !ran.success {
                return Err(ran.stderr.trim().to_string());
            }
            let source = std::fs::read_dir(&mount)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|e| e == "app"))
                .ok_or("The disk image has no app.")?;
            let staged = bundle.with_extension("app.new");
            let _ = std::fs::remove_dir_all(&staged);
            let copied = util::run("ditto", &[&source.to_string_lossy(), &staged.to_string_lossy()]).map_err(|e| e.to_string())?;
            let _ = util::run("hdiutil", &["detach", "-quiet", &m]);
            if !copied.success {
                return Err(copied.stderr.trim().to_string());
            }
            let old = bundle.with_extension("app.old");
            let _ = std::fs::remove_dir_all(&old);
            std::fs::rename(bundle, &old).map_err(|e| e.to_string())?;
            std::fs::rename(&staged, bundle).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir_all(&old);
            std::process::Command::new("open").arg("-n").arg(bundle).spawn().map_err(|e| e.to_string())?;
        }
        Copy::SystemPackage(kind) => {
            let launcher = blindcraft_core::App {
                id: PACKAGE.into(),
                name: blindcraft_core::catalog::LAUNCHER_NAME.into(),
                description: String::new(),
                repo: blindcraft_core::catalog::LAUNCHER_REPO.into(),
                publisher: "BlindCraft Team".into(),
                flatpak_ids: Vec::new(),
                icon_url: None,
            };
            blindcraft_native::install::system::install_package(&launcher, *kind, file).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(file);
            std::process::Command::new("/usr/bin/blindcraft-launcher").arg("--after-update").spawn().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_from_a_system_package_updates_through_its_package_tool() {
        let usr = std::path::Path::new("/usr/bin/blindcraft-launcher");
        assert_eq!(system_copy(usr, Some(PackageKind::Rpm), |_| true), Some(Copy::SystemPackage(PackageKind::Rpm)));
        assert_eq!(system_copy(usr, Some(PackageKind::Deb), |_| false), None, "the package tool doesn't list it: someone copied the program there");
        assert_eq!(system_copy(std::path::Path::new("/home/a/bin/blindcraft-launcher"), Some(PackageKind::Deb), |_| true), None);
        assert_eq!(system_copy(usr, None, |_| true), None, "the system takes no package the launcher can install");
    }
}
