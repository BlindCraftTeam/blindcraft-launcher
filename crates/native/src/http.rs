//! Talking to GitHub's API: short timeouts, saved replies checked with ETags (a reply that hasn't
//! changed doesn't count against GitHub's limit), and no requests at all while GitHub's rate limit
//! is in force.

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
}

pub struct Client {
    api: ureq::Agent,
    files: ureq::Agent,
    cache_dir: PathBuf,
    /// While set, GitHub's limit is used up: no API calls before this time.
    held_until: Mutex<Option<DateTime<Local>>>,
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
        Self { api, files, cache_dir, held_until: Mutex::new(None) }
    }

    /// GETs a file (a picture) of at most `max` bytes. Kept on disk for a week, so a picture is
    /// fetched once, not every time the launcher opens.
    pub fn get_bytes(&self, url: &str, max: u64) -> Result<Vec<u8>, HttpError> {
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
        let bytes = self.fetch_bytes(url, max)?;
        let _ = crate::util::write_atomic(&saved, &bytes);
        Ok(bytes)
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

    /// The time GitHub's limit lifts, while it is in force.
    pub fn held_until(&self) -> Option<DateTime<Local>> {
        let mut held = self.held_until.lock().ok()?;
        if held.is_some_and(|t| t <= Local::now()) {
            *held = None;
        }
        *held
    }

    /// GETs a GitHub API address. A saved reply is sent with its ETag and reused when GitHub says
    /// nothing changed. When GitHub can't be reached or the limit is used up, the saved reply is
    /// returned marked `stale`, or the error when there's none.
    pub fn get_api(&self, url: &str) -> Result<Reply, HttpError> {
        let saved = self.load_saved(url);
        let stale_or = |err: HttpError| match &saved {
            Some(s) if !matches!(err, HttpError::NotFound) => {
                log::line(format!("github: using the saved reply for {url}: {err}"));
                Ok(Reply { body: s.body.clone(), stale: true })
            }
            _ => Err(err),
        };
        if let Some(until) = self.held_until() {
            return stale_or(HttpError::RateLimited { until: Some(until) });
        }

        let mut request = self
            .api
            .get(url)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        if let Some(etag) = saved.as_ref().and_then(|s| s.etag.as_deref()) {
            request = request.set("If-None-Match", etag);
        }
        log::line(format!("github: GET {url}"));
        match request.call() {
            Ok(response) if response.status() == 304 => {
                log::line(format!("github: {url} unchanged (304)"));
                match saved {
                    Some(s) => Ok(Reply { body: s.body, stale: false }),
                    None => Err(HttpError::Body("unchanged, but no saved copy".into())),
                }
            }
            Ok(response) => {
                let etag = response.header("etag").map(str::to_string);
                let mut body = String::new();
                if let Err(e) = response.into_reader().take(MAX_API_BYTES).read_to_string(&mut body) {
                    return stale_or(HttpError::Body(e.to_string()));
                }
                log::line(format!("github: {url} ok, {} bytes", body.len()));
                self.save(&Saved { url: url.to_string(), etag, body: body.clone() });
                Ok(Reply { body, stale: false })
            }
            Err(ureq::Error::Status(404, _)) => {
                log::line(format!("github: {url} not found (404)"));
                Err(HttpError::NotFound)
            }
            Err(ureq::Error::Status(code @ (403 | 429), response)) => {
                let remaining = response.header("x-ratelimit-remaining").map(str::to_string);
                let reset = response.header("x-ratelimit-reset").and_then(|r| r.parse::<i64>().ok());
                let retry_after = response.header("retry-after").and_then(|r| r.parse::<i64>().ok());
                if code == 429 || remaining.as_deref() == Some("0") || retry_after.is_some() {
                    let until = reset
                        .and_then(|secs| Local.timestamp_opt(secs, 0).single())
                        .or_else(|| retry_after.map(|s| Local::now() + chrono::Duration::seconds(s)))
                        .unwrap_or_else(|| Local::now() + chrono::Duration::hours(1));
                    log::line(format!("github: rate limit reached, holding all checks until {}", until.format("%H:%M:%S")));
                    if let Ok(mut held) = self.held_until.lock() {
                        *held = Some(until);
                    }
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
}
