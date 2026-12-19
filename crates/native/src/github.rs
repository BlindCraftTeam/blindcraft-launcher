//! The BlindCraft apps and their latest releases, from GitHub.

use blindcraft_core::catalog::{self, App};
use blindcraft_core::release::{self, Release};

use crate::http::{Ask, Client, HttpError, Priority};
use crate::log;

/// What kind of check this is: one the person asked for (Check now, refresh), or an automatic one
/// (at start, on the schedule), and which apps are installed (they go first when GitHub requests
/// are short).
#[derive(Clone, Debug, Default)]
pub struct Check {
    pub asked: bool,
    pub installed: std::collections::BTreeSet<String>,
}

impl Check {
    fn ask(&self, priority: Priority) -> Ask {
        if self.asked { Ask::now() } else { Ask::auto(priority) }
    }

    fn for_app(&self, id: &str) -> Ask {
        self.ask(if self.installed.contains(id) { Priority::Installed } else { Priority::NotInstalled })
    }
}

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
    /// Anything shown came from saved copies, or from a catalog more than
    /// [`crate::http::CATALOG_OLD_AFTER`] old.
    pub stale: bool,
    /// GitHub couldn't be reached on this check: what's shown is from the last one. (Not set when
    /// GitHub was reached but its catalog is old: the catalog builder's runs can be hours late.)
    pub offline: bool,
    /// When the check finished.
    pub checked_at: Option<chrono::DateTime<chrono::Local>>,
}

pub fn org_repos_url() -> String {
    format!("https://api.github.com/orgs/{}/repos?type=public&per_page=100", catalog::GITHUB_OWNER)
}

/// Asks GitHub for the app list and each app's latest release. An app without a release is
/// listed as coming soon; an app whose release couldn't be read stays in, with the reason.
pub fn fetch_catalog(client: &Client, check: &Check) -> Catalog {
    log::line(format!("check: start ({})", if check.asked { "asked for" } else { "automatic" }));
    let mut out = Catalog::default();
    let mut apps = match client.get_api_as(&org_repos_url(), check.ask(Priority::Background)) {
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
    let (listed, listed_stale) = listed_apps(client, &apps, check);
    out.stale |= listed_stale;
    catalog::merge(&mut apps, listed);
    let mut limited = false;
    for app in apps {
        // Once GitHub's limit is reached, don't keep asking (each call would be refused).
        let result = if limited { latest_from_pages(client, &app) } else { latest_release_as(client, &app, check.for_app(&app.id)) };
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
    // With the catalog, what's shown is as of when the catalog was built.
    let built_at = client.catalog_built_at();
    out.checked_at = Some(built_at.unwrap_or_else(chrono::Local::now));
    // Without a catalog, a saved copy is only used when GitHub couldn't be asked.
    out.offline = client.catalog_unreachable() || (out.stale && built_at.is_none());
    log::line(format!("check: done, {} apps", out.apps.len()));
    out
}

/// The apps listed in the launcher repository's `apps.md` that aren't in `apps` yet, and whether
/// anything came from saved copies. A repository GitHub says doesn't exist is left out; one GitHub
/// couldn't be asked about is listed under its address.
fn listed_apps(client: &Client, apps: &[App], check: &Check) -> (Vec<App>, bool) {
    let mut stale = false;
    let text = match client.get_api_as(catalog::APPS_LIST_URL, check.ask(Priority::Background)) {
        Ok(reply) => {
            stale |= reply.stale;
            reply.body
        }
        Err(e) => {
            log::line(format!("check: apps.md not read: {e}"));
            return (Vec::new(), false);
        }
    };
    let (out, more_stale) = apps_from_list(client, &text, apps, check);
    (out, stale || more_stale)
}

fn apps_from_list(client: &Client, text: &str, apps: &[App], check: &Check) -> (Vec<App>, bool) {
    let mut stale = false;
    let repos = catalog::parse_apps_list(text);
    log::line(format!("check: apps.md lists {} repositories", repos.len()));
    let mut out = Vec::new();
    for catalog::ListedRepo { repo, name } in repos {
        if apps.iter().any(|a| a.repo.eq_ignore_ascii_case(&repo)) {
            continue;
        }
        // A repository's name and description change rarely: a day-old answer stands.
        let mut ask = check.ask(Priority::Background);
        ask.max_age = ask.max_age.max(if check.asked { 0 } else { 24 * 60 * 60 });
        let info = match client.get_api_as(&format!("https://api.github.com/repos/{repo}"), ask) {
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
        match catalog::listed_app(&repo, name.as_deref(), info.as_deref()) {
            Ok(app) => out.push(app),
            Err(e) => log::line(format!("check: {repo} from apps.md left out: {e}")),
        }
    }
    (out, stale)
}

/// The latest non-draft release of an app, and whether it's the saved copy. `None` when it has
/// no release.
pub fn latest_release(client: &Client, app: &App) -> Result<Option<(Release, bool)>, HttpError> {
    latest_release_as(client, app, Ask::auto(Priority::Installed))
}

/// [`latest_release`], asked as `ask`. When the API gives no answer and nothing is saved (out of
/// requests, or `api.github.com` blocked where `github.com` isn't), github.com's release pages
/// are read instead, which costs none of GitHub's limit.
pub fn latest_release_as(client: &Client, app: &App, ask: Ask) -> Result<Option<(Release, bool)>, HttpError> {
    match latest_release_of(client, &app.latest_release_api(), ask) {
        Err(e @ (HttpError::RateLimited { .. } | HttpError::Network(_) | HttpError::Status(_))) => {
            log::line(format!("check: {} from its release page: the API gave no answer ({e})", app.name));
            latest_from_pages(client, app).or(Err(e))
        }
        other => other,
    }
}

/// An app's latest release from github.com's pages: the tag the `releases/latest` address points
/// at, and the files its `SHA256SUMS.txt` lists with their checksums. Not an API request.
pub fn latest_from_pages(client: &Client, app: &App) -> Result<Option<(Release, bool)>, HttpError> {
    let repo = &app.repo;
    let Some(location) = client.redirect_target(&format!("https://github.com/{repo}/releases/latest"))? else {
        return Ok(None);
    };
    let list = format!("https://github.com/{repo}/releases");
    if location == list || location.strip_suffix('/') == Some(list.as_str()) {
        return Ok(None);
    }
    let Some(tag) = release::tag_from_redirect(&location, repo) else {
        return Err(HttpError::Body(format!("github.com sent the latest release to {location}, which isn't a release")));
    };
    let sums = client
        .get_text(&format!("https://github.com/{repo}/releases/download/{tag}/SHA256SUMS.txt"))
        .ok()
        .flatten()
        .map(|t| release::parse_sha256sums(&t))
        .unwrap_or_default();
    log::line(format!("check: {} {tag} from its release page, {} files with checksums", app.name, sums.len()));
    Ok(Some((release::release_from_pages(repo, &tag, &sums), true)))
}

/// The launcher's own releases, newest first (for Settings › Updates › What's new).
pub fn launcher_releases(client: &Client) -> Result<Vec<Release>, HttpError> {
    let url = format!("https://api.github.com/repos/{}/releases?per_page=30", catalog::LAUNCHER_REPO);
    // A release's notes don't change after it's out: a day-old list stands.
    let reply = client.get_api_as(&url, Ask { priority: Priority::Background, max_age: 24 * 60 * 60 })?;
    release::parse_releases(&reply.body).map_err(|e| HttpError::Body(e.to_string()))
}

/// The launcher's own latest release.
pub fn launcher_release(client: &Client, check: &Check) -> Result<Option<(Release, bool)>, HttpError> {
    latest_release_of(client, &format!("https://api.github.com/repos/{}/releases/latest", catalog::LAUNCHER_REPO), check.ask(Priority::Background))
}

fn latest_release_of(client: &Client, url: &str, ask: Ask) -> Result<Option<(Release, bool)>, HttpError> {
    match client.get_api_as(url, ask) {
        Ok(reply) => match release::parse_release(&reply.body) {
            Ok(r) => Ok(Some((r, reply.stale))),
            Err(e) => Err(HttpError::Body(e.to_string())),
        },
        Err(HttpError::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Every release of an app, newest first (drafts left out). One page of up to 30. Asked for by
/// the person (Choose version): a list less than 15 minutes old stands.
pub fn all_releases(client: &Client, app: &App) -> Result<Vec<Release>, HttpError> {
    all_releases_as(client, app, Ask { priority: Priority::User, max_age: 15 * 60 })
}

fn all_releases_as(client: &Client, app: &App, ask: Ask) -> Result<Vec<Release>, HttpError> {
    let url = format!("https://api.github.com/repos/{}/releases?per_page=30", app.repo);
    let reply = client.get_api_as(&url, ask)?;
    release::parse_releases(&reply.body).map_err(|e| HttpError::Body(e.to_string()))
}

/// For apps on the Beta channel, puts the newest release, pre-releases included, in place of the
/// latest full release when it's newer.
pub fn apply_beta(client: &Client, catalog: &mut Catalog, default_beta: bool, overrides: &std::collections::BTreeMap<String, bool>, check: &Check) {
    for entry in &mut catalog.apps {
        let beta = overrides.get(&entry.app.id).copied().unwrap_or(default_beta);
        if !beta {
            continue;
        }
        let Ok(releases) = all_releases_as(client, &entry.app, check.for_app(&entry.app.id)) else { continue };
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
