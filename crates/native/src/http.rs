//! Talking to GitHub's API: short timeouts, saved replies checked with ETags, and the GitHub
//! budget (`github_budget`), as ArtCraft Launcher does:
//!
//! - A saved reply less than an hour old is used without asking GitHub (two minutes old for a
//!   check the person asks for), so starting the launcher again doesn't ask again.
//! - At most 30 API requests an hour, counted across restarts, 10 short of GitHub's own count.
//! - No requests at all while GitHub's rate limit is in force.
//!
//! A "not changed" answer still counts against GitHub's limit for a launcher that isn't signed
//! in, so the ETags save bytes, not requests.
//!
//! The catalog: a GitHub Actions workflow in the launcher's repository asks GitHub everything the
//! launcher shows and puts the replies in one file, `catalog.json` ([`catalog::CATALOG_URL`]).
//! Once the launcher has that file, every GitHub address it asks for is answered from it, and it
//! never asks GitHub's API itself: the only request is for the catalog, sent with its ETag so an
//! unchanged catalog costs a few bytes, and it doesn't count against GitHub's API limit. An old
//! catalog is still used, marked as an old copy. Without any catalog yet (a first start with no
//! connection), nothing is asked of GitHub: the built-in list is shown until the catalog arrives.
//! The apps' icons and README pictures come from copies beside the catalog too. Only the files
//! people download (apps, add-ons, the launcher's update) come from GitHub's release pages.
//! The saved replies, ETags and budget below are what the catalog builder uses.
//!
//! [`catalog::CATALOG_URL`]: blindcraft_core::catalog::CATALOG_URL

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};

use crate::log;

/// Timeouts for API calls: connecting, and each read.
const API_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest a whole API call may take.
const API_TOTAL: Duration = Duration::from_secs(30);
/// Downloads fail when no bytes arrive for this long.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(60);
/// API replies larger than this are refused.
const MAX_API_BYTES: u64 = 8 * 1024 * 1024;

pub fn user_agent() -> String {
    format!("blindcraft-launcher/{}", env!("CARGO_PKG_VERSION"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// GitHub's hourly limit is used up; no requests until `until`.
    RateLimited { until: Option<DateTime<Local>> },
    NotFound,
    /// No connection, DNS failure, timeout.
    Network(String),
    /// Any other HTTP status.
    Status(u16),
    /// The reply couldn't be read.
    Body(String),
    /// The launcher has no catalog yet, and asks GitHub for nothing without one.
    NoCatalog,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RateLimited { until: Some(t) } => {
                write!(f, "GitHub's limit on checks is used up. The next check can run at {}.", t.format("%H:%M"))
            }
            Self::RateLimited { until: None } => write!(f, "GitHub's limit on checks is used up. Try again in an hour."),
            Self::NotFound => write!(f, "GitHub has no such page."),
            Self::Network(e) => write!(f, "GitHub could not be reached ({e}). Check the internet connection and try again."),
            Self::Status(code) => write!(f, "GitHub answered with error {code}. Try again later."),
            Self::Body(e) => write!(f, "GitHub's reply could not be read ({e}). Try again later."),
            Self::NoCatalog => write!(f, "The list from the BlindCraft Team hasn't been downloaded yet. Check the internet connection; it is tried again every few minutes."),
        }
    }
}

impl std::error::Error for HttpError {}

/// A reply, and whether it is the saved copy because GitHub couldn't be reached.
#[derive(Debug, Clone)]
pub struct Reply {
    pub body: String,
    pub stale: bool,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    url: String,
    etag: Option<String>,
    body: String,
    /// When GitHub last answered for this address (Unix seconds); 0 for replies saved before
    /// this was kept.
    #[serde(default)]
    fetched_at: i64,
}

/// How a request may be answered: who it is for, and how old a saved reply may be to stand in
/// without asking GitHub.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    pub priority: Priority,
    /// Seconds.
    pub max_age: i64,
}

impl Ask {
    /// An automatic check (at start, on the schedule): a reply less than an hour old stands.
    pub const fn auto(priority: Priority) -> Self {
        Self { priority, max_age: 60 * 60 }
    }

    /// A check the person asked for: GitHub is asked unless it answered in the last two minutes.
    pub const fn now() -> Self {
        Self { priority: Priority::User, max_age: 2 * 60 }
    }
}

pub use crate::github_budget::Priority;

/// The catalog file: every GitHub address the launcher asks for, with GitHub's reply (`None`
/// for an address GitHub answered with "not found").
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CatalogFile {
    pub version: u32,
    /// When the workflow built it (Unix seconds).
    pub built_at: i64,
    pub replies: std::collections::BTreeMap<String, Option<String>>,
    /// What the builder works out itself, by name: a GitHub add-on's entry in the NVDA Add-on
    /// Store's form (`nvda-entry:owner/repo`).
    #[serde(default)]
    pub extras: std::collections::BTreeMap<String, String>,
    /// README pictures copied next to the catalog: each picture's address, and the file's path
    /// beside `catalog.json` (`pictures/…`).
    #[serde(default)]
    pub pictures: std::collections::BTreeMap<String, String>,
}

/// The catalog as kept on disk with its ETag.
#[derive(Default, Serialize, Deserialize)]
struct SavedCatalog {
    etag: Option<String>,
    catalog: Option<CatalogFile>,
}

/// A catalog older than this is shown as an old copy (it is still used).
pub const CATALOG_OLD_AFTER: i64 = 6 * 60 * 60;
/// How often the launcher asks whether the catalog has changed: on an automatic check, and on a
/// check the person asked for.
const CATALOG_EVERY: i64 = 10 * 60;
const CATALOG_EVERY_ASKED: i64 = 30;
/// The catalog is refused when larger than this.
const MAX_CATALOG_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
struct CatalogState {
    saved: SavedCatalog,
    /// When the launcher last asked for the catalog (Unix seconds).
    tried_at: i64,
    /// Whether the last ask reached GitHub (`None` before the first).
    reached: Option<bool>,
}

/// Whether `url` is GitHub's: the API, raw files, or github.com.
fn is_github(url: &str) -> bool {
    ["https://api.github.com/", "https://raw.githubusercontent.com/", "https://github.com/"].iter().any(|p| url.starts_with(p))
}

pub struct Client {
    api: ureq::Agent,
    files: ureq::Agent,
    cache_dir: PathBuf,
    /// While set, GitHub's limit is used up: no API calls before this time.
    held_until: Mutex<Option<DateTime<Local>>>,
    /// This launcher's own ceiling on API requests, kept with the saved replies.
    budget: crate::github_budget::GitHubBudget,
    /// For reading where github.com's "latest release" address points, without following it.
    no_redirect: ureq::Agent,
    catalog: Mutex<CatalogState>,
    /// The catalog builder's mode: GitHub is asked directly with this token, nothing is saved,
    /// and every reply is recorded for the catalog.
    recording: Option<Recording>,
}

struct Recording {
    token: Option<String>,
    /// Files the builder reads from its own copy of the repository, by the address the launcher
    /// reads them from (see [`Client::use_local`]).
    local: Mutex<std::collections::BTreeMap<String, String>>,
    replies: Mutex<std::collections::BTreeMap<String, Option<String>>>,
    extras: Mutex<std::collections::BTreeMap<String, String>>,
    errors: Mutex<Vec<String>>,
}

impl Default for Client {
    fn default() -> Self {
        Self::new(crate::paths::cache_dir())
    }
}

impl Client {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self::with_proxy(cache_dir, None)
    }

    /// A client that sends everything through `proxy` (`http://host:port`), or through the
    /// proxy in the environment (`https_proxy`, `http_proxy`) when `proxy` is `None`.
    pub fn with_proxy(cache_dir: PathBuf, proxy: Option<&str>) -> Self {
        let proxy = match proxy.map(str::trim).filter(|p| !p.is_empty()) {
            Some(p) => match ureq::Proxy::new(p) {
                Ok(p) => Some(p),
                Err(e) => {
                    log::line(format!("http: proxy {p} not used: {e}"));
                    None
                }
            },
            None => None,
        };
        let builder = |b: ureq::AgentBuilder| match &proxy {
            Some(p) => b.proxy(p.clone()),
            None => b.try_proxy_from_env(true),
        };
        let api = builder(ureq::AgentBuilder::new())
            .timeout_connect(API_TIMEOUT)
            .timeout_read(API_TIMEOUT)
            .timeout(API_TOTAL)
            .user_agent(&user_agent())
            .redirects(5)
            .build();
        let files = builder(ureq::AgentBuilder::new())
            .timeout_connect(API_TIMEOUT)
            .timeout_read(STALL_TIMEOUT)
            .user_agent(&user_agent())
            .redirects(10)
            .build();
        // A hold GitHub gave before a restart still stands: asking again before it lifts is
        // refused anyway, and counts against the limit.
        let held = load_hold(&cache_dir);
        if let Some(until) = held {
            log::line(format!("github: still holding all checks until {}, as GitHub asked", until.format("%H:%M:%S")));
        }
        let no_redirect = builder(ureq::AgentBuilder::new())
            .timeout_connect(API_TIMEOUT)
            .timeout_read(API_TIMEOUT)
            .timeout(API_TOTAL)
            .user_agent(&user_agent())
            .redirects(0)
            .build();
        let budget = crate::github_budget::GitHubBudget::load(cache_dir.join("github-budget.json"), crate::github_budget::LIMIT);
        let saved: SavedCatalog = fs::read(cache_dir.join("catalog.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if let Some(c) = &saved.catalog {
            log::line(format!("catalog: saved copy from {}, {} replies", local_time(c.built_at), c.replies.len()));
        }
        let catalog = Mutex::new(CatalogState { saved, tried_at: 0, reached: None });
        Self { api, files, cache_dir, held_until: Mutex::new(held), budget, no_redirect, catalog, recording: None }
    }

    /// The catalog builder's client: asks GitHub directly (with `token`, when given, for GitHub's
    /// higher limit), keeps nothing on disk in `cache_dir` it reads back, and records every reply.
    pub fn recording(cache_dir: PathBuf, token: Option<String>) -> Self {
        let mut client = Self::with_proxy(cache_dir, None);
        client.catalog = Mutex::new(CatalogState::default());
        client.recording = Some(Recording { token, local: Mutex::new(Default::default()), replies: Mutex::new(Default::default()), extras: Mutex::new(Default::default()), errors: Mutex::new(Vec::new()) });
        client
    }

    /// The builder answers `url` with `text` (the file from its own copy of the repository) instead
    /// of fetching it: GitHub's raw files can be up to 5 minutes old just after a push.
    pub fn use_local(&self, url: &str, text: String) {
        if let Some(r) = &self.recording
            && let Ok(mut m) = r.local.lock()
        {
            m.insert(url.to_string(), text);
        }
    }

    fn local_copy(&self, url: &str) -> Option<String> {
        self.recording.as_ref()?.local.lock().ok()?.get(url).cloned()
    }

    /// The builder records something it worked out itself (see [`CatalogFile::extras`]).
    pub fn record_extra(&self, key: &str, value: String) {
        if let Some(r) = &self.recording
            && let Ok(mut m) = r.extras.lock()
        {
            m.insert(key.to_string(), value);
        }
    }

    /// The builder notes a failure of its own, so no catalog is written.
    pub fn record_error(&self, text: String) {
        if let Some(r) = &self.recording
            && let Ok(mut e) = r.errors.lock()
        {
            e.push(text);
        }
    }

    /// The builder records the reply for a GitHub address that it worked out another way (from
    /// GitHub's GraphQL API, or from the last catalog), as if it had asked for it: `None` for
    /// "not found".
    pub fn record_reply(&self, url: &str, body: Option<String>) {
        if let Some(r) = &self.recording
            && let Ok(mut m) = r.replies.lock()
        {
            m.insert(url.to_string(), body);
        }
    }

    /// The builder asks GitHub's GraphQL API `query` with its token, and gets the reply's text.
    /// Not recorded: the launcher never asks this itself.
    pub fn graphql(&self, query: &str) -> Result<String, HttpError> {
        let Some(token) = self.recording.as_ref().and_then(|r| r.token.as_deref()) else {
            return Err(HttpError::Body("GitHub's GraphQL API needs a token".into()));
        };
        let body = serde_json::json!({ "query": query }).to_string();
        log::line(format!("github: POST https://api.github.com/graphql, {} bytes", body.len()));
        let response = self
            .api
            .post("https://api.github.com/graphql")
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_string(&body)
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => HttpError::Status(code),
                ureq::Error::Transport(t) => HttpError::Network(t.to_string()),
            })?;
        let mut text = String::new();
        response.into_reader().take(64 * 1024 * 1024).read_to_string(&mut text).map_err(|e| HttpError::Body(e.to_string()))?;
        Ok(text)
    }

    /// GETs a GitHub API address with the builder's token (the catalog builder only), without
    /// recording the reply in the catalog.
    pub fn api_get(&self, url: &str) -> Result<String, HttpError> {
        let Some(token) = self.recording.as_ref().and_then(|r| r.token.as_deref()) else {
            return Err(HttpError::Body("GitHub's API needs a token here".into()));
        };
        log::line(format!("github: GET {url}"));
        let response = self
            .api
            .get(url)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(404, _) => HttpError::NotFound,
                ureq::Error::Status(code, _) => HttpError::Status(code),
                ureq::Error::Transport(t) => HttpError::Network(t.to_string()),
            })?;
        let mut text = String::new();
        response.into_reader().take(64 * 1024 * 1024).read_to_string(&mut text).map_err(|e| HttpError::Body(e.to_string()))?;
        Ok(text)
    }

    /// Bytes `start..=end` of the file at `url` (an HTTP range request). A server that answers
    /// with the whole file instead is an error, so nothing large is downloaded by mistake.
    pub fn fetch_range(&self, url: &str, start: u64, end: u64) -> Result<Vec<u8>, HttpError> {
        let response = self.files.get(url).set("Range", &format!("bytes={start}-{end}")).call().map_err(|e| match e {
            ureq::Error::Status(404, _) => HttpError::NotFound,
            ureq::Error::Status(code, _) => HttpError::Status(code),
            ureq::Error::Transport(t) => HttpError::Network(t.to_string()),
        })?;
        if response.status() != 206 {
            return Err(HttpError::Body(format!("the server sent the whole file ({}), not the part asked for", response.status())));
        }
        let mut bytes = Vec::new();
        response.into_reader().take(end - start + 1).read_to_end(&mut bytes).map_err(|e| HttpError::Body(e.to_string()))?;
        Ok(bytes)
    }

    /// The builder's extras.
    pub fn recorded_extras(&self) -> std::collections::BTreeMap<String, String> {
        self.recording.as_ref().and_then(|r| r.extras.lock().ok().map(|m| m.clone())).unwrap_or_default()
    }

    /// Something the catalog builder worked out (see [`CatalogFile::extras`]), from the catalog;
    /// in the builder, what it has recorded so far.
    pub fn catalog_extra(&self, key: &str) -> Option<String> {
        if let Some(r) = &self.recording {
            return r.extras.lock().ok()?.get(key).cloned();
        }
        self.refresh_catalog(false);
        let state = self.catalog.lock().ok()?;
        state.saved.catalog.as_ref()?.extras.get(key).cloned()
    }

    /// The address of a README picture's copy beside the catalog, when the catalog has one.
    fn picture_copy(&self, url: &str) -> Option<String> {
        let state = self.catalog.lock().ok()?;
        let path = state.saved.catalog.as_ref()?.pictures.get(url)?.clone();
        let base = catalog_url();
        Some(format!("{}{path}", &base[..base.rfind('/').map_or(0, |i| i + 1)]))
    }

    /// The builder's recorded replies, and the requests that failed (anything but "not found").
    pub fn recorded(&self) -> (std::collections::BTreeMap<String, Option<String>>, Vec<String>) {
        match &self.recording {
            Some(r) => (r.replies.lock().map(|m| m.clone()).unwrap_or_default(), r.errors.lock().map(|e| e.clone()).unwrap_or_default()),
            None => Default::default(),
        }
    }

    fn record(&self, url: &str, result: &Result<String, HttpError>) {
        let Some(r) = &self.recording else { return };
        match result {
            Ok(body) => {
                if let Ok(mut m) = r.replies.lock() {
                    m.insert(url.to_string(), Some(body.clone()));
                }
            }
            Err(HttpError::NotFound) => {
                if let Ok(mut m) = r.replies.lock() {
                    m.insert(url.to_string(), None);
                }
            }
            Err(e) => {
                if let Ok(mut errors) = r.errors.lock() {
                    errors.push(format!("{url}: {e}"));
                }
            }
        }
    }

    /// Whether the last ask for the catalog couldn't reach GitHub (so what's shown is the saved
    /// copy). False when it was reached, even if the catalog it had was old.
    pub fn catalog_unreachable(&self) -> bool {
        self.catalog.lock().is_ok_and(|s| s.reached == Some(false))
    }

    /// When the catalog in use was built, if there is one.
    pub fn catalog_built_at(&self) -> Option<DateTime<Local>> {
        let state = self.catalog.lock().ok()?;
        state.saved.catalog.as_ref().and_then(|c| Local.timestamp_opt(c.built_at, 0).single())
    }

    /// Asks for the catalog when it hasn't been asked for in a while (sooner when the person
    /// asked to check), with its ETag.
    fn refresh_catalog(&self, asked: bool) {
        if self.recording.is_some() {
            return;
        }
        let Ok(mut state) = self.catalog.lock() else { return };
        let now = Local::now().timestamp();
        let every = if asked { CATALOG_EVERY_ASKED } else { CATALOG_EVERY };
        if now - state.tried_at < every && now >= state.tried_at {
            return;
        }
        state.tried_at = now;
        let url = catalog_url();
        let mut request = self.files.get(&url);
        if state.saved.catalog.is_some()
            && let Some(etag) = &state.saved.etag
        {
            request = request.set("If-None-Match", etag);
        }
        log::line(format!("catalog: GET {url}"));
        let answer = request.call();
        state.reached = Some(answer.is_ok());
        match answer {
            Ok(r) if r.status() == 304 => log::line("catalog: unchanged"),
            Ok(r) => {
                let etag = r.header("etag").map(str::to_string);
                let mut bytes = Vec::new();
                if let Err(e) = r.into_reader().take(MAX_CATALOG_BYTES).read_to_end(&mut bytes) {
                    log::line(format!("catalog: not read: {e}"));
                    return;
                }
                match serde_json::from_slice::<CatalogFile>(&bytes) {
                    Ok(c) if c.version == 1 => {
                        log::line(format!("catalog: built {}, {} replies, {} bytes", local_time(c.built_at), c.replies.len(), bytes.len()));
                        state.saved = SavedCatalog { etag, catalog: Some(c) };
                        if let Ok(text) = serde_json::to_vec(&state.saved) {
                            let _ = crate::util::write_atomic(&self.cache_dir.join("catalog.json"), &text);
                        }
                    }
                    Ok(c) => log::line(format!("catalog: version {} is newer than this launcher reads; kept the one it has", c.version)),
                    Err(e) => log::line(format!("catalog: could not be read: {e}")),
                }
            }
            Err(e) => log::line(format!("catalog: not reached{}: {e}", if state.saved.catalog.is_some() { ", using the saved copy" } else { "; nothing from GitHub until it is" })),
        }
    }

    /// The catalog's answer for a GitHub address (`None` for any other address, and in the
    /// builder). GitHub itself is never asked: without a catalog yet, the answer is
    /// [`HttpError::NoCatalog`].
    fn from_catalog(&self, url: &str, asked: bool) -> Option<Result<Reply, HttpError>> {
        if self.recording.is_some() || !is_github(url) {
            return None;
        }
        self.refresh_catalog(asked);
        let state = self.catalog.lock().ok()?;
        let Some(catalog) = state.saved.catalog.as_ref() else { return Some(Err(HttpError::NoCatalog)) };
        let old = Local::now().timestamp() - catalog.built_at > CATALOG_OLD_AFTER;
        Some(match catalog.replies.get(url) {
            Some(Some(body)) => Ok(Reply { body: body.clone(), stale: old }),
            Some(None) => Err(HttpError::NotFound),
            None => {
                log::line(format!("catalog: {url} isn't in the catalog"));
                Err(HttpError::Body("this isn't in the launcher's list from GitHub yet; the list is updated every 3 hours".into()))
            }
        })
    }

    /// GETs a file (a picture) of at most `max` bytes. Kept on disk for a week, so a picture is
    /// fetched once, not every time the launcher opens.
    pub fn get_bytes(&self, url: &str, max: u64) -> Result<Vec<u8>, HttpError> {
        // README pictures come from their copies beside the catalog, never from GitHub.
        let source = if self.recording.is_some() {
            url.to_string()
        } else {
            self.refresh_catalog(false);
            self.picture_copy(url).ok_or(HttpError::NotFound)?
        };
        let key = &crate::util::sha256_hex(url.as_bytes())[..24];
        let saved = self.cache_dir.join("files").join(key);
        let fresh = fs::metadata(&saved)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() < 7 * 24 * 3600);
        if fresh && let Ok(bytes) = fs::read(&saved) {
            return Ok(bytes);
        }
        let bytes = self.fetch_bytes(&source, max)?;
        let _ = crate::util::write_atomic(&saved, &bytes);
        Ok(bytes)
    }

    /// GETs a file of at most `max` bytes, every time (no saved copy). A GitHub file is answered
    /// from the catalog when there is one.
    pub fn fetch(&self, url: &str, max: u64) -> Result<Vec<u8>, HttpError> {
        if let Some(reply) = self.from_catalog(url, false) {
            return reply.map(|r| r.body.into_bytes());
        }
        let result = match self.local_copy(url) {
            Some(text) => Ok(text.into_bytes()),
            None => self.fetch_bytes(url, max),
        };
        if self.recording.is_some() && is_github(url) {
            self.record(url, &result.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()).map_err(Clone::clone));
        }
        result
    }

    fn fetch_bytes(&self, url: &str, max: u64) -> Result<Vec<u8>, HttpError> {
        log::line(format!("http: GET {url}"));
        let response = self.files.get(url).call().map_err(|e| match e {
            ureq::Error::Status(404, _) => HttpError::NotFound,
            ureq::Error::Status(code, _) => HttpError::Status(code),
            ureq::Error::Transport(t) => HttpError::Network(t.to_string()),
        })?;
        let mut bytes = Vec::new();
        response.into_reader().take(max).read_to_end(&mut bytes).map_err(|e| HttpError::Body(e.to_string()))?;
        Ok(bytes)
    }

    /// The agent for downloading release files (a read that waits [`STALL_TIMEOUT`] fails).
    pub fn files_agent(&self) -> &ureq::Agent {
        &self.files
    }

    fn saved_path(&self, url: &str) -> PathBuf {
        let key = &crate::util::sha256_hex(url.as_bytes())[..20];
        self.cache_dir.join("api").join(format!("{key}.json"))
    }

    fn load_saved(&self, url: &str) -> Option<Saved> {
        let text = fs::read_to_string(self.saved_path(url)).ok()?;
        serde_json::from_str::<Saved>(&text).ok().filter(|s| s.url == url)
    }

    fn save(&self, saved: &Saved) {
        if let Ok(text) = serde_json::to_vec(saved) {
            let _ = crate::util::write_atomic(&self.saved_path(&saved.url), &text);
        }
    }

    /// The time GitHub's limit lifts, while it is in force (also after a restart), or when this
    /// launcher's own budget lets an automatic check ask again.
    pub fn held_until(&self) -> Option<DateTime<Local>> {
        let hold = {
            let mut held = self.held_until.lock().ok()?;
            if held.is_some_and(|t| t <= Local::now()) {
                *held = None;
            }
            *held
        };
        let budget = self
            .budget
            .next_free(Priority::Background, Local::now().timestamp())
            .and_then(|at| Local.timestamp_opt(at, 0).single());
        match (hold, budget) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }

    /// GETs a GitHub API address for an automatic check of the launcher's own (see [`Ask::auto`]).
    pub fn get_api(&self, url: &str) -> Result<Reply, HttpError> {
        self.get_api_as(url, Ask::auto(Priority::Background))
    }

    /// GETs a GitHub API address. A saved reply younger than `ask.max_age` is used as it is.
    /// Otherwise GitHub is asked, within the budget, with the saved reply's ETag. When GitHub
    /// can't be asked or can't be reached, the saved reply is returned marked `stale`, or the
    /// error when there's none.
    pub fn get_api_as(&self, url: &str, ask: Ask) -> Result<Reply, HttpError> {
        if let Some(reply) = self.from_catalog(url, ask.priority == Priority::User) {
            return reply;
        }
        if self.recording.is_some() {
            let result = match self.local_copy(url) {
                Some(body) => Ok(Reply { body, stale: false }),
                None => self.ask_github(url, ask),
            };
            self.record(url, &result.as_ref().map(|r| r.body.clone()).map_err(Clone::clone));
            return result;
        }
        self.ask_github(url, ask)
    }

    fn ask_github(&self, url: &str, ask: Ask) -> Result<Reply, HttpError> {
        let saved = if self.recording.is_some() { None } else { self.load_saved(url) };
        let now = Local::now().timestamp();
        if let Some(s) = saved.as_ref().filter(|s| s.fetched_at > 0 && now - s.fetched_at < ask.max_age && now >= s.fetched_at) {
            log::line(format!("github: {url} answered from the reply saved {} min ago", (now - s.fetched_at) / 60));
            return Ok(Reply { body: s.body.clone(), stale: false });
        }
        let stale_or = |err: HttpError| match &saved {
            Some(s) if !matches!(err, HttpError::NotFound) => {
                log::line(format!("github: using the saved reply for {url}: {err}"));
                Ok(Reply { body: s.body.clone(), stale: true })
            }
            _ => Err(err),
        };
        {
            let hold = self.held_until.lock().ok().and_then(|h| *h).filter(|t| *t > Local::now());
            if let Some(until) = hold {
                return stale_or(HttpError::RateLimited { until: Some(until) });
            }
        }
        let budgeted = url.starts_with("https://api.github.com/") && self.recording.is_none();
        if budgeted && let Err(at) = self.budget.take(ask.priority, now) {
            let until = Local.timestamp_opt(at, 0).single();
            log::line(format!(
                "github: {url} not asked: the launcher's GitHub budget is used up until {}",
                until.map_or_else(|| "later".into(), |t| t.format("%H:%M").to_string())
            ));
            return stale_or(HttpError::RateLimited { until });
        }

        let mut request = self
            .api
            .get(url)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        if let Some(etag) = saved.as_ref().and_then(|s| s.etag.as_deref()) {
            request = request.set("If-None-Match", etag);
        }
        if let Some(token) = self.recording.as_ref().and_then(|r| r.token.as_deref())
            && url.starts_with("https://api.github.com/")
        {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        log::line(format!("github: GET {url}"));
        let observe = |response: &ureq::Response| {
            if budgeted {
                let count = |name: &str| response.header(name).and_then(|v| v.trim().parse::<i64>().ok());
                self.budget.observe(count("x-ratelimit-remaining"), count("x-ratelimit-reset"), Local::now().timestamp());
            }
        };
        match request.call() {
            Ok(response) if response.status() == 304 => {
                observe(&response);
                log::line(format!("github: {url} unchanged (304)"));
                match saved {
                    Some(mut s) => {
                        s.fetched_at = now;
                        self.save(&s);
                        Ok(Reply { body: s.body, stale: false })
                    }
                    None => Err(HttpError::Body("unchanged, but no saved copy".into())),
                }
            }
            Ok(response) => {
                observe(&response);
                let etag = response.header("etag").map(str::to_string);
                let mut body = String::new();
                if let Err(e) = response.into_reader().take(MAX_API_BYTES).read_to_string(&mut body) {
                    return stale_or(HttpError::Body(e.to_string()));
                }
                log::line(format!("github: {url} ok, {} bytes", body.len()));
                self.save(&Saved { url: url.to_string(), etag, body: body.clone(), fetched_at: now });
                Ok(Reply { body, stale: false })
            }
            Err(ureq::Error::Status(404, response)) => {
                observe(&response);
                log::line(format!("github: {url} not found (404)"));
                Err(HttpError::NotFound)
            }
            Err(ureq::Error::Status(code @ (403 | 429), response)) => {
                observe(&response);
                let remaining = response.header("x-ratelimit-remaining").map(str::to_string);
                let reset = response.header("x-ratelimit-reset").and_then(|r| r.parse::<i64>().ok());
                let retry_after = response.header("retry-after").and_then(|r| r.parse::<i64>().ok());
                if code == 429 || remaining.as_deref() == Some("0") || retry_after.is_some() {
                    let until = reset
                        .and_then(|secs| Local.timestamp_opt(secs, 0).single())
                        .or_else(|| retry_after.map(|s| Local::now() + chrono::Duration::seconds(s)))
                        .unwrap_or_else(|| Local::now() + chrono::Duration::hours(1))
                        .min(Local::now() + chrono::Duration::hours(1));
                    log::line(format!("github: rate limit reached, holding all checks until {}", until.format("%H:%M:%S")));
                    if let Ok(mut held) = self.held_until.lock() {
                        *held = Some(until);
                    }
                    save_hold(&self.cache_dir, until);
                    stale_or(HttpError::RateLimited { until: Some(until) })
                } else {
                    log::line(format!("github: {url} refused ({code})"));
                    stale_or(HttpError::Status(code))
                }
            }
            Err(ureq::Error::Status(code, _)) => {
                log::line(format!("github: {url} failed ({code})"));
                stale_or(HttpError::Status(code))
            }
            Err(ureq::Error::Transport(t)) => {
                log::line(format!("github: {url} unreachable: {t}"));
                stale_or(HttpError::Network(t.to_string()))
            }
        }
    }

    /// Where `url` (on github.com) points, without following it: the `Location` of a redirect,
    /// `None` for a page that isn't there. Not an API request: it costs none of GitHub's limit.
    pub fn redirect_target(&self, url: &str) -> Result<Option<String>, HttpError> {
        log::line(format!("github: HEAD {url}"));
        match self.no_redirect.head(url).call() {
            Ok(r) if (300..400).contains(&r.status()) => Ok(r.header("location").map(str::to_string)),
            Ok(r) => Err(HttpError::Status(r.status())),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(ureq::Error::Status(code, _)) => Err(HttpError::Status(code)),
            Err(ureq::Error::Transport(t)) => Err(HttpError::Network(t.to_string())),
        }
    }

    /// The text at `url` (a release's `SHA256SUMS.txt`), at most 1 MB; `None` when there is none.
    pub fn get_text(&self, url: &str) -> Result<Option<String>, HttpError> {
        match self.fetch_bytes(url, 1024 * 1024) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(HttpError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Where the catalog is read from: `BLINDCRAFT_CATALOG_URL` (testing a new one), else the
/// launcher repository's `catalog` branch.
fn catalog_url() -> String {
    std::env::var("BLINDCRAFT_CATALOG_URL").ok().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| blindcraft_core::catalog::CATALOG_URL.to_string())
}

fn local_time(secs: i64) -> String {
    Local.timestamp_opt(secs, 0).single().map_or_else(|| "an unknown time".into(), |t| t.format("%Y-%m-%d %H:%M").to_string())
}

/// Where GitHub's rate-limit hold is kept between runs.
fn hold_path(cache_dir: &std::path::Path) -> PathBuf {
    cache_dir.join("github-hold")
}

fn save_hold(cache_dir: &std::path::Path, until: DateTime<Local>) {
    let _ = crate::util::write_atomic(&hold_path(cache_dir), until.to_rfc3339().as_bytes());
}

/// The saved hold, while it is still in the future.
fn load_hold(cache_dir: &std::path::Path) -> Option<DateTime<Local>> {
    let text = std::fs::read_to_string(hold_path(cache_dir)).ok()?;
    let until = DateTime::parse_from_rfc3339(text.trim()).ok()?.with_timezone(&Local);
    (until > Local::now()).then_some(until)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_catalog_answers_github_addresses() {
        let dir = temp("catalog");
        let client = Client::new(dir.clone());
        let now = Local::now().timestamp();
        {
            let mut state = client.catalog.lock().unwrap();
            // Asked just now: no request goes out in the test.
            state.tried_at = now;
            let mut replies = std::collections::BTreeMap::new();
            replies.insert("https://api.github.com/repos/o/r/releases/latest".to_string(), Some("{\"tag\":1}".to_string()));
            replies.insert("https://api.github.com/repos/o/none/releases/latest".to_string(), None);
            state.saved.catalog = Some(CatalogFile { version: 1, built_at: now - 60, replies, ..Default::default() });
        }
        let reply = client.get_api_as("https://api.github.com/repos/o/r/releases/latest", Ask::now()).unwrap();
        assert_eq!(reply.body, "{\"tag\":1}");
        assert!(!reply.stale);
        assert!(matches!(client.get_api_as("https://api.github.com/repos/o/none/releases/latest", Ask::now()), Err(HttpError::NotFound)));
        // An address the catalog doesn't have isn't asked of GitHub.
        assert!(matches!(client.get_api_as("https://api.github.com/repos/o/other", Ask::now()), Err(HttpError::Body(_))));
        // An old catalog is still used, marked as an old copy.
        client.catalog.lock().unwrap().saved.catalog.as_mut().unwrap().built_at = now - CATALOG_OLD_AFTER - 60;
        assert!(client.get_api_as("https://api.github.com/repos/o/r/releases/latest", Ask::now()).unwrap().stale);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn put(client: &Client, url: &str, body: &str, age: i64) {
        client.save(&Saved { url: url.into(), etag: None, body: body.into(), fetched_at: Local::now().timestamp() - age });
    }

    /// Port 9 (discard) on this machine: nothing listens, so a request that goes out fails
    /// at once, and nothing ever leaves the computer.
    const NOWHERE: &str = "http://127.0.0.1:9/repos/x/y/releases/latest";

    #[test]
    fn a_reply_less_than_an_hour_old_is_used_without_asking() {
        let dir = temp("fresh");
        let client = Client::new(dir.clone());
        put(&client, NOWHERE, "saved", 10 * 60);
        let reply = client.get_api_as(NOWHERE, Ask::auto(Priority::Installed)).unwrap();
        assert_eq!((reply.body.as_str(), reply.stale), ("saved", false), "not asked: no connection was tried");
        // A check the person asks for goes out once the reply is two minutes old (here it fails,
        // and the saved reply stands in, marked stale).
        let reply = client.get_api_as(NOWHERE, Ask::now()).unwrap();
        assert!(reply.stale, "asked, could not connect, saved copy used");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_old_reply_is_asked_again() {
        let dir = temp("old");
        let client = Client::new(dir.clone());
        put(&client, NOWHERE, "saved", 2 * 60 * 60);
        let reply = client.get_api_as(NOWHERE, Ask::auto(Priority::Installed)).unwrap();
        assert!(reply.stale, "two hours old: asked again (and the saved copy stood in when that failed)");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_a_catalog_github_is_asked_nothing() {
        let dir = temp("no-catalog");
        let client = Client::new(dir.clone());
        // The catalog was just tried (and not reached): no request goes out in the test.
        client.catalog.lock().unwrap().tried_at = Local::now().timestamp();
        let url = "https://api.github.com/repos/BlindCraftTeam/ScanCraft/releases/latest";
        put(&client, url, "saved", 2 * 60 * 60);
        assert!(matches!(client.get_api_as(url, Ask::now()), Err(HttpError::NoCatalog)), "not even a saved reply from asking GitHub");
        assert!(matches!(client.fetch("https://raw.githubusercontent.com/o/r/HEAD/nvda.md", 1024), Err(HttpError::NoCatalog)));
        assert!(matches!(client.get_bytes("https://github.com/someone.png", 1024), Err(HttpError::NotFound)), "pictures only from the catalog's copies");
        assert!(!dir.join("github-budget.json").exists() || client.budget.take(Priority::User, Local::now().timestamp()).is_ok(), "no GitHub request counted");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_rate_limit_hold_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("bc-hold-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let until = Local::now() + chrono::Duration::minutes(20);
        save_hold(&dir, until);
        let client = Client::new(dir.clone());
        assert_eq!(client.held_until().map(|t| t.timestamp()), Some(until.timestamp()));
        save_hold(&dir, Local::now() - chrono::Duration::minutes(1));
        assert!(Client::new(dir.clone()).held_until().is_none(), "a hold that has lifted is ignored");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
