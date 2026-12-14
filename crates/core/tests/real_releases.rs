//! The core read against real replies from GitHub, saved in `tests/fixtures`.

use blindcraft_core::{catalog, platform, release, Arch, Os, PackageKind};

const TAGCRAFT: &str = include_str!("fixtures/tagcraft-release.json");
const SCANCRAFT: &str = include_str!("fixtures/scancraft-release.json");
const ORG: &str = include_str!("fixtures/org-repos.json");

#[test]
fn tagcraft_release() {
    let r = release::parse_release(TAGCRAFT).unwrap();
    assert_eq!(r.tag, "v0.1.0");
    assert_eq!(r.version_text(), "0.1.0");
    assert_eq!(r.assets.len(), 3);
    assert!(r.assets.iter().all(|a| a.sha256.as_ref().is_some_and(|h| h.len() == 64)));
    let (asset, info) = platform::pick(&r.assets, Os::Linux, Arch::X86_64).unwrap();
    assert_eq!(asset.name, "TagCraft-0.1.0.flatpak");
    assert_eq!(info.kind, PackageKind::Flatpak);
    assert!(asset.download_url.starts_with("https://github.com/BlindCraftTeam/tagcraft/releases/download/"));
}

#[test]
fn scancraft_release() {
    let r = release::parse_release(SCANCRAFT).unwrap();
    let (asset, _) = platform::pick(&r.assets, Os::Linux, Arch::X86_64).unwrap();
    assert_eq!(asset.name, "scancraft-0.1.0-linux-x86_64.tar.gz");
    let (asset, _) = platform::pick(&r.assets, Os::Windows, Arch::X86_64).unwrap();
    assert_eq!(asset.name, "scancraft-0.1.0-windows-x86_64.zip");
}

#[test]
fn org_repos() {
    let apps = catalog::from_org_repos(ORG).unwrap();
    let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["BrailleCraft", "ScanCraft", "TagCraft"]);
    assert!(apps.iter().all(|a| !a.description.is_empty()));
    assert_eq!(apps.iter().find(|a| a.id == "scancraft").unwrap().repo, "BlindCraftTeam/ScanCraft");
}
