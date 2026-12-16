//! Builds `catalog.json`: every GitHub reply BlindCraft Launcher shows, asked once, so each
//! launcher reads this one file instead of asking GitHub's API itself (see the launcher's
//! `http` module). Run by `.github/workflows/catalog.yml`:
//!
//! ```text
//! GITHUB_TOKEN=… cargo run --release -p catalog-builder -- catalog.json
//! ```
//!
//! It asks GitHub with the launcher's own code, so the catalog holds exactly the addresses the
//! launcher asks for: the team's repositories, `apps.md` and the repositories it lists, each
//! app's latest release, its last 30 releases (Beta and Choose version), its README, the
//! launcher's own releases, the announcements, `nvda.md`, and each GitHub add-on's latest release.
//! Any request that fails (other than "not found") stops it without writing, so a half-built
//! catalog is never published.

use std::process::ExitCode;

use blindcraft_core::{catalog, nvda_list};
use blindcraft_native::github::{self, Check};
use blindcraft_native::http::{CatalogFile, Client};
use blindcraft_native::{log, nvda};

fn main() -> ExitCode {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("Usage: catalog-builder <catalog.json>");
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
    for entry in &apps.apps {
        // Every release (Beta, Choose version) and the README.
        let _ = github::all_releases(&client, &entry.app);
        let _ = client.get_api(&entry.app.readme_url());
    }

    // The launcher's own releases (its update, What's new) and the announcements.
    let _ = github::launcher_releases(&client);
    let _ = github::launcher_release(&client, &check);
    let _ = client.get_api(catalog::ANNOUNCEMENTS_URL);

    // NVDA add-ons: nvda.md and each GitHub add-on's latest release.
    let categories = nvda_list::parse(&nvda::category_text(&client));
    let repos: Vec<String> = categories.iter().flat_map(|c| c.repos.iter().map(|r| r.repo.clone())).collect();
    log::line(format!("builder: nvda.md lists {} GitHub add-ons", repos.len()));
    for repo in &repos {
        let _ = nvda::github_release(&client, repo);
    }

    let (replies, errors) = client.recorded();
    let _ = std::fs::remove_dir_all(&work);
    if !errors.is_empty() {
        for e in &errors {
            log::line(format!("builder: failed: {e}"));
        }
        log::line(format!("builder: {} requests failed; no catalog written", errors.len()));
        return ExitCode::FAILURE;
    }
    let file = CatalogFile { version: 1, built_at: chrono::Local::now().timestamp(), replies };
    let text = match serde_json::to_vec(&file) {
        Ok(t) => t,
        Err(e) => {
            log::line(format!("builder: {e}"));
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::write(&out, &text) {
        log::line(format!("builder: {out} not written: {e}"));
        return ExitCode::FAILURE;
    }
    log::line(format!("builder: wrote {out}: {} replies, {} bytes", file.replies.len(), text.len()));
    ExitCode::SUCCESS
}
