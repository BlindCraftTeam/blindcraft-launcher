//! Which release file fits this computer, read from the file's name.

use std::fmt;

use crate::release::Asset;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Os {
    Linux,
    Windows,
    MacOs,
}

impl Os {
    /// The system this program was built for.
    pub fn current() -> Option<Self> {
        if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else if cfg!(target_os = "windows") {
            Some(Self::Windows)
        } else if cfg!(target_os = "macos") {
            Some(Self::MacOs)
        } else {
            None
        }
    }

    pub const ALL: [Self; 3] = [Self::Linux, Self::Windows, Self::MacOs];
}

impl fmt::Display for Os {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Linux => "Linux",
            Self::Windows => "Windows",
            Self::MacOs => "macOS",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arch {
    X86_64,
    Aarch64,
}

impl Arch {
    pub fn current() -> Option<Self> {
        if cfg!(target_arch = "x86_64") {
            Some(Self::X86_64)
        } else if cfg!(target_arch = "aarch64") {
            Some(Self::Aarch64)
        } else {
            None
        }
    }
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::X86_64 => "Intel/AMD 64-bit",
            Self::Aarch64 => "ARM 64-bit",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PackageKind {
    Flatpak,
    AppImage,
    TarGz,
    Deb,
    Rpm,
    /// An Arch Linux package (`.pkg.tar.zst`).
    ArchPkg,
    /// A Windows installer program (`…-setup.exe`).
    SetupExe,
    Msi,
    Zip,
    Dmg,
}

impl fmt::Display for PackageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Flatpak => "Flatpak",
            Self::AppImage => "AppImage",
            Self::TarGz => "tar.gz archive",
            Self::Deb => ".deb package",
            Self::Rpm => ".rpm package",
            Self::ArchPkg => "Arch package",
            Self::SetupExe => "installer",
            Self::Msi => "Windows Installer package",
            Self::Zip => "zip archive",
            Self::Dmg => "disk image",
        })
    }
}

/// What a release file's name says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub os: Os,
    /// `None` for a universal macOS build, which runs on both.
    pub arch: Option<Arch>,
    pub kind: PackageKind,
}

/// Reads a release file's name. `None` for files that aren't an app build (checksums,
/// signatures, zsync files, source archives) or whose system can't be told.
pub fn classify(file_name: &str) -> Option<FileInfo> {
    let lower = file_name.to_ascii_lowercase();
    const SKIP: [&str; 7] = [".zsync", ".sha256", ".sha512", ".asc", ".sig", ".txt", ".json"];
    if SKIP.iter().any(|s| lower.ends_with(s)) || lower.contains("source") || lower.contains("-src.") {
        return None;
    }
    let kind = if lower.ends_with(".flatpak") || lower.ends_with(".flatpakref") {
        if lower.ends_with(".flatpakref") {
            return None;
        }
        PackageKind::Flatpak
    } else if lower.ends_with(".appimage") {
        PackageKind::AppImage
    } else if lower.ends_with(".pkg.tar.zst") || lower.ends_with(".pkg.tar.xz") {
        PackageKind::ArchPkg
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        PackageKind::TarGz
    } else if lower.ends_with(".deb") {
        PackageKind::Deb
    } else if lower.ends_with(".rpm") {
        PackageKind::Rpm
    } else if lower.ends_with(".msi") {
        PackageKind::Msi
    } else if lower.ends_with(".dmg") {
        PackageKind::Dmg
    } else if lower.ends_with(".zip") {
        PackageKind::Zip
    } else if lower.ends_with(".exe") && !lower.contains("portable") && !lower.contains("uninstall") {
        // An installer, whether or not its name says so (`nvda_2026.3.2.exe`).
        PackageKind::SetupExe
    } else {
        return None;
    };

    let tokens: Vec<&str> = lower.split(['-', '.', ' ', '+']).collect();
    let has = |words: &[&str]| tokens.iter().any(|t| words.contains(t));

    let os = if has(&["linux"]) {
        Os::Linux
    } else if has(&["windows", "win", "win64", "win32", "msvc"]) {
        Os::Windows
    } else if has(&["macos", "mac", "darwin", "osx", "apple"]) {
        Os::MacOs
    } else {
        match kind {
            PackageKind::Flatpak | PackageKind::AppImage | PackageKind::Deb | PackageKind::Rpm | PackageKind::ArchPkg => Os::Linux,
            PackageKind::SetupExe | PackageKind::Msi => Os::Windows,
            PackageKind::Dmg => Os::MacOs,
            PackageKind::TarGz | PackageKind::Zip => return None,
        }
    };

    let arch = if has(&["aarch64", "arm64"]) {
        Some(Arch::Aarch64)
    } else if has(&["universal", "universal2"]) && os == Os::MacOs {
        None
    } else if has(&["x86", "i686", "i386", "win32", "armv7", "armhf", "riscv64", "ppc64le", "s390x"]) {
        // 32-bit and other processors this launcher doesn't serve.
        return None;
    } else {
        // `x86_64`, `x64`, `amd64`, or nothing said: the common case is 64-bit Intel/AMD.
        Some(Arch::X86_64)
    };

    Some(FileInfo { os, arch, kind })
}

/// The kinds the launcher installs on each system, best first. `.deb` and `.rpm` need an
/// administrator, so they're offered as downloads but not installed.
pub fn install_preference(os: Os) -> &'static [PackageKind] {
    match os {
        Os::Linux => &[PackageKind::Flatpak, PackageKind::AppImage, PackageKind::TarGz],
        Os::Windows => &[PackageKind::SetupExe, PackageKind::Msi, PackageKind::Zip],
        Os::MacOs => &[PackageKind::Dmg, PackageKind::Zip],
    }
}

/// Processors whose builds run here, best first: the native one, then one the system emulates
/// (Windows on ARM and Apple silicon run Intel/AMD 64-bit builds).
fn runnable_arches(os: Os, arch: Arch) -> &'static [Arch] {
    match (os, arch) {
        (_, Arch::X86_64) => &[Arch::X86_64],
        (Os::Linux, Arch::Aarch64) => &[Arch::Aarch64],
        (Os::Windows | Os::MacOs, Arch::Aarch64) => &[Arch::Aarch64, Arch::X86_64],
    }
}

/// The file to install on `os`/`arch`: the best kind first, then the native processor (a
/// universal build counts as native).
pub fn pick(assets: &[Asset], os: Os, arch: Arch) -> Option<(&Asset, FileInfo)> {
    pick_with(assets, os, arch, install_preference(os))
}

/// [`pick`] from the kinds this computer can install, best first (Linux works them out at run
/// time: a `.deb`, `.rpm` or Arch package first where the system takes one).
pub fn pick_with<'a>(assets: &'a [Asset], os: Os, arch: Arch, preference: &[PackageKind]) -> Option<(&'a Asset, FileInfo)> {
    let arches = runnable_arches(os, arch);
    let mut best: Option<(usize, usize, &Asset, FileInfo)> = None;
    for asset in assets {
        let Some(info) = classify(&asset.name) else { continue };
        if info.os != os {
            continue;
        }
        let Some(kind_rank) = preference.iter().position(|k| *k == info.kind) else { continue };
        let arch_rank = match info.arch {
            None => 0,
            Some(a) => match arches.iter().position(|x| *x == a) {
                Some(rank) => rank,
                None => continue,
            },
        };
        let better = best.as_ref().is_none_or(|(k, a, _, _)| (kind_rank, arch_rank) < (*k, *a));
        if better {
            best = Some((kind_rank, arch_rank, asset, info));
        }
    }
    best.map(|(_, _, asset, info)| (asset, info))
}

/// Every app build in a release with what it's for, for the download page: sorted by system,
/// processor, then kind.
pub fn downloads(assets: &[Asset]) -> Vec<(&Asset, FileInfo)> {
    let mut out: Vec<(&Asset, FileInfo)> =
        assets.iter().filter_map(|a| classify(&a.name).map(|info| (a, info))).collect();
    let os_rank = |os: Os| Os::ALL.iter().position(|o| *o == os).unwrap_or(9);
    let arch_rank = |arch: Option<Arch>| match arch {
        Some(Arch::X86_64) => 0,
        Some(Arch::Aarch64) => 1,
        None => 2,
    };
    out.sort_by_key(|(a, info)| (os_rank(info.os), arch_rank(info.arch), a.name.to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset { name: name.into(), size: 1, download_url: format!("https://example.invalid/{name}"), sha256: None }
    }

    #[test]
    fn classifies_real_blindcraft_files() {
        let c = |n| classify(n).unwrap();
        assert_eq!(c("scancraft-0.1.0-linux-x86_64.tar.gz"), FileInfo { os: Os::Linux, arch: Some(Arch::X86_64), kind: PackageKind::TarGz });
        assert_eq!(c("scancraft-0.1.0-windows-x86_64.zip"), FileInfo { os: Os::Windows, arch: Some(Arch::X86_64), kind: PackageKind::Zip });
        assert_eq!(c("TagCraft-0.1.0-windows-x64-setup.exe").kind, PackageKind::SetupExe);
        assert_eq!(c("TagCraft-0.1.0-windows-x64.zip").os, Os::Windows);
        assert_eq!(c("TagCraft-0.1.0.flatpak"), FileInfo { os: Os::Linux, arch: Some(Arch::X86_64), kind: PackageKind::Flatpak });
    }

    #[test]
    fn classifies_other_names() {
        assert_eq!(classify("app-1.0-macos-universal.dmg").unwrap().arch, None);
        assert_eq!(classify("app-1.0-macos-aarch64.dmg").unwrap().arch, Some(Arch::Aarch64));
        assert_eq!(classify("app-1.0-linux-aarch64.AppImage").unwrap().kind, PackageKind::AppImage);
        assert!(classify("app-1.0-linux-x86_64.AppImage.zsync").is_none());
        assert!(classify("SHA256SUMS.txt").is_none());
        assert!(classify("app-1.0-windows-x86.msi").is_none());
        assert!(classify("app-1.0.tar.gz").is_none());
        assert!(classify("app-portable.exe").is_none());
        assert!(classify("app-uninstall.exe").is_none());
    }

    #[test]
    fn classifies_nvda_installer() {
        assert_eq!(
            classify("nvda_2026.3.2.exe").unwrap(),
            FileInfo { os: Os::Windows, arch: Some(Arch::X86_64), kind: PackageKind::SetupExe }
        );
        let nvda = [asset("nvda_2026.3.2.exe")];
        assert_eq!(pick(&nvda, Os::Windows, Arch::X86_64).unwrap().0.name, "nvda_2026.3.2.exe");
        assert!(pick(&nvda, Os::Linux, Arch::X86_64).is_none());
    }

    #[test]
    fn picks_for_each_system() {
        let tag: Vec<Asset> = ["TagCraft-0.1.0-windows-x64-setup.exe", "TagCraft-0.1.0-windows-x64.zip", "TagCraft-0.1.0.flatpak"]
            .into_iter()
            .map(asset)
            .collect();
        assert_eq!(pick(&tag, Os::Linux, Arch::X86_64).unwrap().0.name, "TagCraft-0.1.0.flatpak");
        assert_eq!(pick(&tag, Os::Windows, Arch::X86_64).unwrap().0.name, "TagCraft-0.1.0-windows-x64-setup.exe");
        assert_eq!(pick(&tag, Os::Windows, Arch::Aarch64).unwrap().0.name, "TagCraft-0.1.0-windows-x64-setup.exe");
        assert!(pick(&tag, Os::MacOs, Arch::Aarch64).is_none());
        assert!(pick(&tag, Os::Linux, Arch::Aarch64).is_none());

        let scan: Vec<Asset> =
            ["scancraft-0.1.0-linux-x86_64.tar.gz", "scancraft-0.1.0-windows-x86_64.zip"].into_iter().map(asset).collect();
        assert_eq!(pick(&scan, Os::Linux, Arch::X86_64).unwrap().0.name, "scancraft-0.1.0-linux-x86_64.tar.gz");
        assert_eq!(pick(&scan, Os::Windows, Arch::X86_64).unwrap().0.name, "scancraft-0.1.0-windows-x86_64.zip");
    }

    #[test]
    fn prefers_native_processor_and_kind() {
        let files: Vec<Asset> = [
            "a-1-macos-x86_64.dmg",
            "a-1-macos-aarch64.dmg",
            "a-1-linux-x86_64.tar.gz",
            "a-1-linux-x86_64.AppImage",
            "a-1-linux-x86_64.deb",
        ]
        .into_iter()
        .map(asset)
        .collect();
        assert_eq!(pick(&files, Os::MacOs, Arch::Aarch64).unwrap().0.name, "a-1-macos-aarch64.dmg");
        assert_eq!(pick(&files, Os::MacOs, Arch::X86_64).unwrap().0.name, "a-1-macos-x86_64.dmg");
        assert_eq!(pick(&files, Os::Linux, Arch::X86_64).unwrap().0.name, "a-1-linux-x86_64.AppImage");
    }

    #[test]
    fn arch_packages_and_system_preferences() {
        assert_eq!(classify("blindcraft-launcher-0.1.2-1-x86_64.pkg.tar.zst").unwrap(), FileInfo { os: Os::Linux, arch: Some(Arch::X86_64), kind: PackageKind::ArchPkg });
        let files: Vec<Asset> = ["a_1.0_amd64.deb", "a-1.0-1-x86_64.pkg.tar.zst", "a-1.0-linux-x86_64.AppImage"].into_iter().map(asset).collect();
        // By default the launcher's own per-user kinds win.
        assert_eq!(pick(&files, Os::Linux, Arch::X86_64).unwrap().0.name, "a-1.0-linux-x86_64.AppImage");
        // Where the system takes its own packages, they come first.
        let arch_first = [PackageKind::ArchPkg, PackageKind::Flatpak, PackageKind::AppImage, PackageKind::TarGz];
        assert_eq!(pick_with(&files, Os::Linux, Arch::X86_64, &arch_first).unwrap().0.name, "a-1.0-1-x86_64.pkg.tar.zst");
        let deb_first = [PackageKind::Deb, PackageKind::Flatpak, PackageKind::AppImage, PackageKind::TarGz];
        assert_eq!(pick_with(&files, Os::Linux, Arch::X86_64, &deb_first).unwrap().0.name, "a_1.0_amd64.deb");
    }

    #[test]
    fn download_list_is_sorted() {
        let files: Vec<Asset> =
            ["b-macos-universal.dmg", "b-windows-x64.zip", "b-linux-x86_64.tar.gz", "SHA256SUMS.txt"].into_iter().map(asset).collect();
        let names: Vec<_> = downloads(&files).iter().map(|(a, _)| a.name.as_str()).collect();
        assert_eq!(names, ["b-linux-x86_64.tar.gz", "b-windows-x64.zip", "b-macos-universal.dmg"]);
    }
}
