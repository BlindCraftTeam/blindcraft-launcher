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
//! add-on as it shows a store add-on. The add-ons are asked about in batches, and an add-on file
//! that hasn't changed since the last catalog isn't read again (see the `addons` module).
//! Any request that fails (other than "not found") stops it without writing, so a half-built
//! catalog is never published.

mod addons;

use std::process::ExitCode;

use blindcraft_core::{catalog, markdown, nvda_list};
use blindcraft_native::github::{self, Check};
use blindcraft_native::http::{CatalogFile, Client};
use blindcraft_native::{log, nvda};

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
    // `LISTS_DIR` is the builder's copy of the repository (the Action's checkout): the lists are
    // read from it, since GitHub's raw files can be up to 5 minutes old just after a push.
    if let Some(dir) = std::env::var_os("LISTS_DIR").filter(|d| !d.is_empty()) {
        let dir = std::path::PathBuf::from(dir);
        for (file, url) in [("apps.md", catalog::APPS_LIST_URL), ("nvda.md", nvda_list::NVDA_LIST_URL), ("announcements.json", catalog::ANNOUNCEMENTS_URL)] {
            match std::fs::read_to_string(dir.join(file)) {
                Ok(text) => {
                    log::line(format!("builder: {file} read from {}", dir.display()));
                    client.use_local(url, text);
                }
                Err(e) => log::line(format!("builder: {file} not read from {}: {e}; GitHub's copy is used", dir.display())),
            }
        }
    }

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
    // `NVDA_LIST_FILE` names a local nvda.md to try (the catalog made that way isn't for publishing).
    let list = match std::env::var("NVDA_LIST_FILE").ok().filter(|p| !p.trim().is_empty()) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                log::line(format!("builder: {path}: {e}"));
                return ExitCode::FAILURE;
            }
        },
        None => nvda::category_text(&client),
    };
    let categories = nvda_list::parse(&list);
    let repos: Vec<String> = categories.iter().flat_map(|c| c.repos.iter().map(|r| r.repo.clone())).collect();
    log::line(format!("builder: nvda.md lists {} GitHub add-ons", repos.len()));
    let addons = std::env::temp_dir().join(format!("catalog-builder-addons-{}", std::process::id()));
    let old = old_catalog(&client);
    if let Err(e) = addons::record(&client, &repos, old.as_ref(), &addons) {
        client.record_error(e);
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

/// The catalog now published (or the file `OLD_CATALOG` names), so add-on files that haven't
/// changed aren't read again. `None` when it can't be read: then every add-on file is read.
fn old_catalog(client: &Client) -> Option<CatalogFile> {
    let bytes = match std::env::var("OLD_CATALOG").ok().filter(|p| !p.trim().is_empty()) {
        Some(path) => std::fs::read(&path).map_err(|e| format!("{path}: {e}")),
        // Not `fetch`: that would record the catalog in itself.
        None => client.get_bytes(catalog::CATALOG_URL, 256 * 1024 * 1024).map_err(|e| e.to_string()),
    };
    match bytes.map(|b| serde_json::from_slice::<CatalogFile>(&b).map_err(|e| e.to_string())) {
        Ok(Ok(old)) => {
            log::line(format!("builder: the last catalog has {} add-on entries", old.extras.len()));
            Some(old)
        }
        Ok(Err(e)) | Err(e) => {
            log::line(format!("builder: the last catalog wasn't read ({e}); every add-on file is read"));
            None
        }
    }
}
