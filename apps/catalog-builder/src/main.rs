//! Builds `catalog.json`: every GitHub reply BlindCraft Launcher shows, asked once, so each
//! launcher reads this one file instead of asking GitHub's API itself (see the launcher's
//! `http` module). Run by `.github/workflows/catalog.yml`:
//!
//! ```text
//! GITHUB_TOKEN=… cargo run --release -p catalog-builder -- <folder>
//! ```
//!
//! It writes `<folder>/catalog.json` and `<folder>/pictures/`, copies of the apps' icons and
//! README pictures, so the launcher never fetches a picture from GitHub either.
//!
//! It asks GitHub with the launcher's own code, so the catalog holds exactly the addresses the
//! launcher asks for: the team's repositories, `apps.md` and the repositories it lists, each
//! app's latest release, its last 30 releases (Beta and Choose version), its README, the
//! launcher's own releases, the announcements, `nvda.md`, and each GitHub add-on's latest release.
//! For each GitHub add-on it also reads the add-on file's `manifest.ini` and the repository's
//! licence, and writes an entry in the NVDA Add-on Store's form, so the launcher shows a GitHub
//! add-on as it shows a store add-on.
//! Any request that fails (other than "not found") stops it without writing, so a half-built
//! catalog is never published.

use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use blindcraft_core::{catalog, markdown, nvda_list};
use blindcraft_native::github::{self, Check};
use blindcraft_native::http::{CatalogFile, Client};
use blindcraft_native::{download, log, nvda};

/// A picture larger than this isn't copied (the launcher shows its description instead).
const MAX_PICTURE_BYTES: u64 = 12 * 1024 * 1024;

fn main() -> ExitCode {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("Usage: catalog-builder <folder>");
        return ExitCode::from(2);
    };
    let token = std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.trim().is_empty());
    log::line(format!("builder: start, {}", if token.is_some() { "with a GitHub token" } else { "without a GitHub token (60 requests an hour)" }));
    let work = std::env::temp_dir().join(format!("catalog-builder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let client = Client::recording(work.clone(), token);

    // The apps, their latest releases, and where the list came from.
    let check = Check { asked: true, installed: Default::default() };
    let apps = github::fetch_catalog(&client, &check);
    if let Some(e) = &apps.list_error {
        log::line(format!("builder: the team's repositories could not be read: {e}"));
        return ExitCode::FAILURE;
    }
    log::line(format!("builder: {} apps", apps.apps.len()));
    // Pictures to copy: each app's icon and its README's pictures, as the launcher finds them.
    let mut pictures: Vec<String> = Vec::new();
    for entry in &apps.apps {
        // Every release (Beta, Choose version) and the README.
        let _ = github::all_releases(&client, &entry.app);
        pictures.extend(entry.app.icon_url.clone());
        if let Ok(readme) = client.get_api(&entry.app.readme_url()) {
            let (_, found) = markdown::parse(&readme.body, &format!("https://raw.githubusercontent.com/{}/HEAD/", entry.app.repo));
            pictures.extend(found.into_iter().map(|p| p.url));
        }
    }

    // The launcher's own releases (its update, What's new) and the announcements.
    let _ = github::launcher_releases(&client);
    let _ = github::launcher_release(&client, &check);
    let _ = client.get_api(catalog::ANNOUNCEMENTS_URL);

    // NVDA add-ons: nvda.md and each GitHub add-on's latest release.
    let categories = nvda_list::parse(&nvda::category_text(&client));
    let repos: Vec<String> = categories.iter().flat_map(|c| c.repos.iter().map(|r| r.repo.clone())).collect();
    log::line(format!("builder: nvda.md lists {} GitHub add-ons", repos.len()));
    let addons = std::env::temp_dir().join(format!("catalog-builder-addons-{}", std::process::id()));
    for repo in &repos {
        let Ok(Some((release, Some(asset), _))) = nvda::github_release(&client, repo) else { continue };
        // The add-on file's manifest says what the store would: read it from the file itself,
        // checked against its SHA-256.
        let manifest = match download::download(&client, &asset, &addons, &AtomicBool::new(false), |_, _| {}) {
            Ok(file) => {
                let m = nvda::bundle_manifest(&file);
                let _ = std::fs::remove_file(&file);
                m
            }
            Err(e) => {
                log::line(format!("builder: {repo}: {} not downloaded: {e}", asset.name));
                continue;
            }
        };
        let manifest = match manifest {
            Ok(m) => m,
            Err(e) => {
                log::line(format!("builder: {repo}: {e}"));
                continue;
            }
        };
        let licence = client
            .get_api(&format!("https://api.github.com/repos/{repo}"))
            .ok()
            .and_then(|r| serde_json::from_str::<serde_json::Value>(&r.body).ok())
            .and_then(|info| info.get("license").and_then(|l| l.get("name")).and_then(|n| n.as_str()).map(str::to_string))
            .filter(|l| l != "Other");
        let entry = nvda::github_entry_from(repo, &release, &asset, &manifest, licence.as_deref());
        log::line(format!("builder: {repo}: {} {} by {}", manifest.summary, manifest.version, manifest.author));
        client.record_extra(&format!("nvda-entry:{repo}"), entry.to_string());
    }
    let _ = std::fs::remove_dir_all(&addons);

    // The pictures, copied beside the catalog. One that can't be fetched is left out (the
    // launcher shows its description); it doesn't stop the catalog.
    let out_dir = std::path::PathBuf::from(&out);
    let mut copies = std::collections::BTreeMap::new();
    pictures.sort();
    pictures.dedup();
    for url in &pictures {
        match client.get_bytes(url, MAX_PICTURE_BYTES) {
            Ok(bytes) if !bytes.is_empty() => {
                let path = format!("pictures/{}", &blindcraft_native::util::sha256_hex(url.as_bytes())[..24]);
                if let Err(e) = std::fs::create_dir_all(out_dir.join("pictures")).and_then(|()| std::fs::write(out_dir.join(&path), &bytes)) {
                    log::line(format!("builder: {path} not written: {e}"));
                    return ExitCode::FAILURE;
                }
                copies.insert(url.clone(), path);
            }
            Ok(_) => log::line(format!("builder: picture {url} is empty; left out")),
            Err(e) => log::line(format!("builder: picture {url} left out: {e}")),
        }
    }
    log::line(format!("builder: {} of {} pictures copied", copies.len(), pictures.len()));

    let (replies, errors) = client.recorded();
    let _ = std::fs::remove_dir_all(&work);
    if !errors.is_empty() {
        for e in &errors {
            log::line(format!("builder: failed: {e}"));
        }
        log::line(format!("builder: {} requests failed; no catalog written", errors.len()));
        return ExitCode::FAILURE;
    }
    let extras = client.recorded_extras();
    let file = CatalogFile { version: 1, built_at: chrono::Local::now().timestamp(), replies, extras, pictures: copies };
    let text = match serde_json::to_vec(&file) {
        Ok(t) => t,
        Err(e) => {
            log::line(format!("builder: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let path = out_dir.join("catalog.json");
    if let Err(e) = std::fs::create_dir_all(&out_dir).and_then(|()| std::fs::write(&path, &text)) {
        log::line(format!("builder: {} not written: {e}", path.display()));
        return ExitCode::FAILURE;
    }
    log::line(format!("builder: wrote {}: {} replies, {} add-on entries, {} pictures, {} bytes", path.display(), file.replies.len(), file.extras.len(), file.pictures.len(), text.len()));
    ExitCode::SUCCESS
}
