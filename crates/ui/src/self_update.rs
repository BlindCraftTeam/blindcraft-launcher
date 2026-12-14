//! Updating the launcher itself: download the new release's build for this copy's kind
//! (AppImage, Flatpak, Windows installer, macOS disk image), check its SHA-256, put it in place
//! of this copy, start it, and quit. Any other kind of copy gets a Download button instead.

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
        Os::Linux => None,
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
            let ran = util::run("flatpak-spawn", &["--host", "flatpak", "install", "--user", "--noninteractive", "--reinstall", "--bundle", &path])
                .map_err(|e| e.to_string())?;
            if !ran.success {
                return Err(ran.stderr.trim().to_string());
            }
            let _ = std::fs::remove_file(file);
            std::process::Command::new("flatpak-spawn").args(["--host", "flatpak", "run", app_id]).spawn().map_err(|e| e.to_string())?;
        }
        Copy::Windows => {
            // The installer replaces this copy once it has quit.
            std::process::Command::new(file).spawn().map_err(|e| e.to_string())?;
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
    }
    Ok(())
}
