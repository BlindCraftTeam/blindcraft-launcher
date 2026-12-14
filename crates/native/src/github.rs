//! The BlindCraft apps and their latest releases, from GitHub.

use blindcraft_core::catalog::{self, App};
use blindcraft_core::release::{self, Release};

use crate::http::{Client, HttpError};
use crate::log;

/// One app and what GitHub says about its latest release.
#[derive(Clone, Debug)]
pub struct AppRelease {
    pub app: App,
    pub release: Option<Release>,
    /// Why the release couldn't be read, when it couldn't.
    pub error: Option<String>,
    /// The release shown is the saved copy, because GitHub couldn't be asked.
    pub stale: bool,
    /// GitHub answered: the app has no release yet ("Coming soon").
    pub no_release: bool,
}

/// The whole list, as of one check.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub apps: Vec<AppRelease>,
    /// Why the live list of apps couldn't be read (the built-in list is used then).
    pub list_error: Option<String>,
    /// Anything shown came from saved copies.
    pub stale: bool,
    /// When the check finished.
    pub checked_at: Option<chrono::DateTime<chrono::Local>>,
}

pub fn org_repos_url() -> String {
    format!("https://api.github.com/orgs/{}/repos?type=public&per_page=100", catalog::GITHUB_OWNER)
}

/// Asks GitHub for the app list and each app's latest release. An app without a release is
/// listed as coming soon; an app whose release couldn't be read stays in, with the reason.
pub fn fetch_catalog(client: &Client) -> Catalog {
    log::line("check: start");
    let mut out = Catalog::default();
    let mut apps = match client.get_api(&org_repos_url()) {
        Ok(reply) => {
            out.stale |= reply.stale;
            match catalog::from_org_repos(&reply.body) {
                Ok(apps) => apps,
                Err(e) => {
                    out.list_error = Some(e.to_string());
                    catalog::builtin()
                }
            }
        }
        Err(e) => {
            out.list_error = Some(e.to_string());
            catalog::builtin()
        }
    };
    let (listed, listed_stale) = listed_apps(client, &apps);
    out.stale |= listed_stale;
    catalog::merge(&mut apps, listed);
    let mut limited = false;
    for app in apps {
        // Once GitHub's limit is reached, don't keep asking (each call would be refused).
        let result = if limited { Err(HttpError::RateLimited { until: client.held_until() }) } else { latest_release(client, &app) };
        match result {
            Ok(Some((release, stale))) => {
                out.stale |= stale;
                out.apps.push(AppRelease { app, release: Some(release), error: None, stale, no_release: false });
            }
            Ok(None) => {
                log::line(format!("check: {} has no release yet; listed as coming soon", app.name));
                out.apps.push(AppRelease { app, release: None, error: None, stale: false, no_release: true });
            }
            Err(e) => {
                limited |= matches!(e, HttpError::RateLimited { .. });
                out.apps.push(AppRelease { app, release: None, error: Some(e.to_string()), stale: false, no_release: false });
            }
        }
    }
    out.checked_at = Some(chrono::Local::now());
    log::line(format!("check: done, {} apps", out.apps.len()));
    out
}

/// The apps listed in the launcher repository's `apps.md` that aren't in `apps` yet, and whether
/// anything came from saved copies. A repository GitHub says doesn't exist is left out; one GitHub
/// couldn't be asked about is listed under its address.
fn listed_apps(client: &Client, apps: &[App]) -> (Vec<App>, bool) {
    let mut stale = false;
    let text = match client.get_api(catalog::APPS_LIST_URL) {
        Ok(reply) => {
            stale |= reply.stale;
            reply.body
        }
        Err(e) => {
            log::line(format!("check: apps.md not read: {e}"));
            return (Vec::new(), false);
        }
    };
    let (out, more_stale) = apps_from_list(client, &text, apps);
    (out, stale || more_stale)
}

fn apps_from_list(client: &Client, text: &str, apps: &[App]) -> (Vec<App>, bool) {
    let mut stale = false;
    let repos = catalog::parse_apps_list(text);
    log::line(format!("check: apps.md lists {} repositories", repos.len()));
    let mut out = Vec::new();
    for repo in repos {
        if apps.iter().any(|a| a.repo.eq_ignore_ascii_case(&repo)) {
            continue;
        }
        let info = match client.get_api(&format!("https://api.github.com/repos/{repo}")) {
            Ok(reply) => {
                stale |= reply.stale;
                Some(reply.body)
            }
            Err(HttpError::NotFound) => {
                log::line(format!("check: {repo} from apps.md does not exist on GitHub; left out"));
                continue;
            }
            Err(e) => {
                log::line(format!("check: {repo} from apps.md listed by its address only: {e}"));
                None
            }
        };
        match catalog::listed_app(&repo, info.as_deref()) {
            Ok(app) => out.push(app),
            Err(e) => log::line(format!("check: {repo} from apps.md left out: {e}")),
        }
    }
    (out, stale)
}

/// The latest non-draft release of an app, and whether it's the saved copy. `None` when it has
/// no release.
pub fn latest_release(client: &Client, app: &App) -> Result<Option<(Release, bool)>, HttpError> {
    latest_release_of(client, &app.latest_release_api())
}

/// The launcher's own latest release.
pub fn launcher_release(client: &Client) -> Result<Option<(Release, bool)>, HttpError> {
    latest_release_of(client, &format!("https://api.github.com/repos/{}/releases/latest", catalog::LAUNCHER_REPO))
}

fn latest_release_of(client: &Client, url: &str) -> Result<Option<(Release, bool)>, HttpError> {
    match client.get_api(url) {
        Ok(reply) => match release::parse_release(&reply.body) {
            Ok(r) => Ok(Some((r, reply.stale))),
            Err(e) => Err(HttpError::Body(e.to_string())),
        },
        Err(HttpError::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Every release of an app, newest first (drafts left out). One page of up to 30.
pub fn all_releases(client: &Client, app: &App) -> Result<Vec<Release>, HttpError> {
    let url = format!("https://api.github.com/repos/{}/releases?per_page=30", app.repo);
    let reply = client.get_api(&url)?;
    release::parse_releases(&reply.body).map_err(|e| HttpError::Body(e.to_string()))
}

/// For apps on the Beta channel, puts the newest release, pre-releases included, in place of the
/// latest full release when it's newer.
pub fn apply_beta(client: &Client, catalog: &mut Catalog, default_beta: bool, overrides: &std::collections::BTreeMap<String, bool>) {
    for entry in &mut catalog.apps {
        let beta = overrides.get(&entry.app.id).copied().unwrap_or(default_beta);
        if !beta {
            continue;
        }
        let Ok(releases) = all_releases(client, &entry.app) else { continue };
        let newest = releases.into_iter().filter(|r| r.version.is_some()).max_by(|a, b| a.version.cmp(&b.version));
        if let Some(newest) = newest {
            let newer = match &entry.release {
                Some(current) => newest.version > current.version,
                None => true,
            };
            if newer {
                log::line(format!("check: {} follows Beta; offering {}", entry.app.name, newest.tag));
                entry.release = Some(newest);
                entry.error = None;
                entry.no_release = false;
            }
        }
    }
}
