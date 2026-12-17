//! NVDA add-ons: installing, updating and removing them in NVDA's own `addons` folder, the way
//! NVDA's add-on store does, so NVDA and its store see them as installed from the store.
//!
//! What NVDA does (`source/addonHandler` and `source/addonStore` in nvaccess/nvda):
//! - Each time it starts, it loads every folder in `<config>\addons` that has a valid
//!   `manifest.ini`.
//! - At that start it first deletes the add-ons listed under `pendingRemovesSet` in
//!   `<config>\addonsState.json`, then renames each `<name>.pendingInstall` folder to `<name>`,
//!   and deletes folders whose names end in `.delete`.
//! - `<config>\addons\<addonId>.json` is the store's record of an add-on it installed (channel,
//!   version, download). Without it the store lists the add-on as external and offers no updates.
//!
//! NVDA reads the folder only when it starts, and a running NVDA holds its add-ons' files. So
//! while NVDA runs, every change is staged for its next start, and [`restart`] starts it again.
//! While NVDA is closed, changes are made at once.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use blindcraft_core::release::Asset;
use serde_json::{Map, Value};

use crate::install::unpack;
use crate::{log, util};

/// NVDA's add-on state file, in its configuration folder.
pub const STATE_FILE: &str = "addonsState.json";
const PENDING_INSTALL_SUFFIX: &str = ".pendingInstall";
const DELETE_SUFFIX: &str = ".delete";
/// NVDA refuses a larger state file (`_MAX_STATE_FILESIZE_BYTES`).
const MAX_STATE_BYTES: u64 = 1024 * 1024;

// The lists in addonsState.json, named as NVDA names them (`AddonStateCategory`).
const PENDING_REMOVES: &str = "pendingRemovesSet";
const PENDING_INSTALLS: &str = "pendingInstallsSet";
const DISABLED: &str = "disabledAddons";
const PENDING_ENABLE: &str = "pendingEnableSet";
const PENDING_DISABLE: &str = "pendingDisableSet";
const OVERRIDE_COMPATIBILITY: &str = "overrideCompatibility";
const BLOCKED: &str = "blocked";
const PENDING_OVERRIDE_COMPATIBILITY: &str = "PENDING_OVERRIDE_COMPATIBILITY";

/// The lists NVDA clears for an add-on when it finishes removing or installing it.
const CLEARED_WHEN_DONE: [&str; 8] = [
    PENDING_REMOVES,
    PENDING_INSTALLS,
    DISABLED,
    PENDING_ENABLE,
    PENDING_DISABLE,
    OVERRIDE_COMPATIBILITY,
    BLOCKED,
    PENDING_OVERRIDE_COMPATIBILITY,
];

/// The fields NVDA's store needs in an installed add-on's record (`_createInstalledStoreModelFromData`).
const STORE_FIELDS: [&str; 11] = [
    "addonId",
    "publisher",
    "channel",
    "addonVersionName",
    "addonVersionNumber",
    "license",
    "sourceURL",
    "URL",
    "sha256",
    "minNVDAVersion",
    "lastTestedVersion",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonError(pub String);

impl std::fmt::Display for AddonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AddonError {}

fn disk(what: &str, path: &Path, e: io::Error) -> AddonError {
    log::line(format!("nvda: {what} {}: {e}", path.display()));
    AddonError(format!("{what} {} ({e}).", path.display()))
}

/// A copy of NVDA on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nvda {
    /// NVDA's user configuration folder (`%APPDATA%\nvda` for an installed NVDA).
    pub config_dir: PathBuf,
    /// `nvda.exe`, when the launcher knows where it is.
    pub program: Option<PathBuf>,
}

/// The installed NVDA, from the registry: its configuration folder is `nvda` in the roaming
/// application data folder, or in the local one when NVDA was installed with
/// `configInLocalAppData`; its program is NVDA's App Paths entry. `None` on other systems, and
/// when NVDA isn't installed (portable copies keep their configuration beside the program).
pub fn find() -> Option<Nvda> {
    if !cfg!(windows) {
        return None;
    }
    let nvda_key = reg_query(&[r"HKLM\SOFTWARE\NVDA"])?;
    let in_local = reg_values(&nvda_key)
        .into_iter()
        .any(|(name, _, value)| name.eq_ignore_ascii_case("configInLocalAppData") && value != "0x0");
    let parent = if in_local { dirs::data_local_dir() } else { dirs::config_dir() }?;
    let program = reg_query(&[r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\nvda.exe", "/ve"])
        .and_then(|out| reg_values(&out).into_iter().next())
        .map(|(_, _, value)| PathBuf::from(value.trim_matches('"')))
        .filter(|p| p.is_file());
    let nvda = Nvda { config_dir: parent.join("nvda"), program };
    log::line(format!("nvda: found, configuration {}, program {:?}", nvda.config_dir.display(), nvda.program));
    Some(nvda)
}

/// `reg query <args>` in the 64-bit registry view, then the 32-bit one: its output, when the key exists.
fn reg_query(args: &[&str]) -> Option<String> {
    ["/reg:64", "/reg:32"].iter().find_map(|view| {
        let mut all = vec!["query"];
        all.extend_from_slice(args);
        all.push(view);
        util::run("reg", &all).ok().filter(|r| r.success).map(|r| r.stdout)
    })
}

/// The values in `reg query` output: (name, type, value). The default value's name is shown in
/// the system's language (`(Default)`).
fn reg_values(output: &str) -> Vec<(String, String, String)> {
    output
        .lines()
        .filter(|line| line.starts_with(' '))
        .filter_map(|line| {
            let line = line.trim();
            let at = line.find(" REG_")?;
            let name = line[..at].trim().to_string();
            let rest = line[at..].trim_start();
            let (kind, value) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            Some((name, kind.to_string(), value.trim().to_string()))
        })
        .collect()
}

/// Where an add-on is saved when NVDA isn't installed here: the person's Downloads folder (their
/// home folder when there is none).
pub fn download_folder() -> PathBuf {
    dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."))
}

/// Whether NVDA is running now.
pub fn is_running() -> bool {
    cfg!(windows) && crate::running::windows_image_running(Path::new("nvda.exe"))
}

/// Starts NVDA again so it loads staged changes: starting `nvda.exe` while NVDA runs closes the
/// running copy and starts a new one (`nvda.pyw`).
pub fn restart(nvda: &Nvda) -> Result<(), AddonError> {
    let Some(program) = &nvda.program else {
        return Err(AddonError("The launcher can't tell where NVDA's program is. Restart NVDA from its menu (NVDA+Q, then Restart).".to_string()));
    };
    log::line(format!("nvda: restarting with {}", program.display()));
    let mut command = std::process::Command::new(program);
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AddonError(format!("NVDA could not be started again ({e}). Restart it from its menu (NVDA+Q, then Restart).")))?;
    std::thread::spawn(move || {
        let status = child.wait();
        log::line(format!("nvda: the restart's nvda.exe ended: {status:?}"));
    });
    Ok(())
}

/// The download for a store entry (one add-on from the NVDA Add-on Store's list), checked
/// against the store's SHA-256.
pub fn download_asset(entry: &Value) -> Option<Asset> {
    let safe = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect::<String>();
    let id = entry.get("addonId")?.as_str()?;
    let version = entry.get("addonVersionName")?.as_str()?;
    Some(Asset {
        name: format!("{}-{}.nvda-addon", safe(id), safe(version)),
        size: 0,
        download_url: entry.get("URL")?.as_str()?.to_string(),
        sha256: Some(entry.get("sha256")?.as_str()?.to_lowercase()),
    })
}

/// What an add-on's `manifest.ini` says about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// The add-on's name, which is its ID in the store and its folder's name.
    pub name: String,
    pub summary: String,
    pub version: String,
    pub description: String,
    pub author: String,
    /// Its home page.
    pub url: String,
    /// `2024.1.0`.
    pub minimum_nvda: String,
    pub last_tested_nvda: String,
    pub changelog: String,
}

/// Reads the top-level `key = value` lines of a `manifest.ini` (ConfigObj): quotes are taken off,
/// and triple-quoted values may run over several lines. Sections (`[translations]`) end it.
pub fn parse_manifest(text: &str) -> Manifest {
    let mut manifest = Manifest::default();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        let value = if let Some(quote) = ["\"\"\"", "\'\'\'"].into_iter().find(|q| value.starts_with(q)) {
            let inner = &value[3..];
            match inner.find(quote) {
                Some(end) => inner[..end].to_string(),
                None => {
                    // Runs on to the line with the closing quotes.
                    let mut out = inner.to_string();
                    for more in lines.by_ref() {
                        out.push('\n');
                        match more.find(quote) {
                            Some(end) => {
                                out.push_str(&more[..end]);
                                break;
                            }
                            None => out.push_str(more),
                        }
                    }
                    out
                }
            }
        } else if value.len() >= 2 && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\''))) {
            value[1..value.len() - 1].to_string()
        } else {
            value.split(" #").next().unwrap_or(value).trim().to_string()
        };
        let value = value.trim().to_string();
        match key.trim() {
            "name" => manifest.name = value,
            "summary" => manifest.summary = value,
            "version" => manifest.version = value,
            "description" => manifest.description = value,
            "author" => manifest.author = value,
            "url" => manifest.url = value,
            "minimumNVDAVersion" => manifest.minimum_nvda = value,
            "lastTestedNVDAVersion" => manifest.last_tested_nvda = value,
            "changelog" => manifest.changelog = value,
            _ => {}
        }
    }
    manifest
}

/// The `manifest.ini` inside a downloaded `.nvda-addon` file (a zip file).
pub fn bundle_manifest(bundle: &Path) -> Result<Manifest, AddonError> {
    let bad = |e: String| AddonError(format!("{} isn't a usable NVDA add-on ({e}).", bundle.display()));
    let file = fs::File::open(bundle).map_err(|e| bad(e.to_string()))?;
    archive_manifest(file).map_err(bad)
}

/// The `manifest.ini` inside the `.nvda-addon` file of `size` bytes at `url`, read in pieces
/// (see [`crate::remote_zip`]): a few hundred kilobytes, however large the file is. Made for the
/// catalog builder.
pub fn remote_manifest(client: &crate::http::Client, url: &str, size: u64) -> Result<Manifest, AddonError> {
    let bad = |e: String| AddonError(format!("{url} isn't a usable NVDA add-on ({e})."));
    // github.com sends a download on to a short-lived address; ask it once, not for each piece.
    let target = match client.redirect_target(url) {
        Ok(Some(to)) => to,
        Ok(None) => return Err(bad("not found".into())),
        Err(_) => url.to_string(),
    };
    let file = crate::remote_zip::RangeFile::new(size, |start, end| client.fetch_range(&target, start, end).map_err(|e| e.to_string()));
    archive_manifest(file).map_err(bad)
}

/// Downloads the whole `.nvda-addon` file at `url` (at most `max` bytes) into `dir`, works out
/// its SHA-256 as it arrives, and reads its `manifest.ini`; the file is removed afterwards. For
/// the catalog builder, when GitHub publishes no checksum for a file: the launcher then checks
/// the file it downloads against this one.
pub fn checksum_and_manifest(client: &crate::http::Client, url: &str, max: u64, dir: &Path) -> Result<(String, Manifest), AddonError> {
    use sha2::{Digest, Sha256};
    let bad = |e: String| AddonError(format!("{url} isn't a usable NVDA add-on ({e})."));
    fs::create_dir_all(dir).map_err(|e| disk("make", dir, e))?;
    let path = dir.join(format!("checksum-{}.nvda-addon", std::process::id()));
    let result = (|| {
        let response = client.files_agent().get(url).call().map_err(|e| e.to_string())?;
        let mut reader = response.into_reader().take(max + 1);
        let mut out = fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut total = 0u64;
        loop {
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > max {
                return Err(format!("larger than {max} bytes"));
            }
            hasher.update(&buf[..n]);
            std::io::Write::write_all(&mut out, &buf[..n]).map_err(|e| e.to_string())?;
        }
        drop(out);
        let sha = crate::util::hex(&hasher.finalize());
        let manifest = archive_manifest(fs::File::open(&path).map_err(|e| e.to_string())?)?;
        Ok((sha, manifest))
    })();
    let _ = fs::remove_file(&path);
    result.map_err(bad)
}

fn archive_manifest(file: impl Read + std::io::Seek) -> Result<Manifest, String> {
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut entry = archive.by_name("manifest.ini").map_err(|e| e.to_string())?;
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|e| e.to_string())?;
    let manifest = parse_manifest(&text);
    if manifest.name.is_empty() {
        return Err("its manifest names no add-on".to_string());
    }
    Ok(manifest)
}

fn folder_manifest(folder: &Path) -> Option<Manifest> {
    let manifest = parse_manifest(&fs::read_to_string(folder.join("manifest.ini")).ok()?);
    (!manifest.name.is_empty()).then_some(manifest)
}

/// Where an installed add-on stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Enabled,
    Disabled,
    /// Staged: NVDA installs it when it next starts.
    InstallAtRestart,
    /// Staged: NVDA replaces it with version `to` when it next starts.
    UpdateAtRestart { to: String },
    /// Staged: NVDA removes it when it next starts.
    RemoveAtRestart,
}

/// An add-on in NVDA's `addons` folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// The add-on's name from its manifest, which is its ID in the store.
    pub id: String,
    pub summary: String,
    /// The version NVDA runs now (for one staged to install, the version it will run).
    pub version: String,
    /// Its store record (`<id>.json`): the channel it was installed from (`stable`, `beta`, `dev`),
    /// or `None` when it was added another way, which NVDA's store calls external.
    pub store_channel: Option<String>,
    /// `version` as numbers: the store record's `addonVersionNumber` when the record is for this
    /// version, else read from `version` (`2026.1.2`).
    pub version_number: Option<[u64; 3]>,
    pub status: Status,
}

impl Installed {
    /// Whether the version named `name` (a release's tag, `v1.2`) is newer than this one. When
    /// either can't be read as numbers, a different name counts as newer.
    pub fn older_than(&self, name: &str) -> bool {
        if name.trim_start_matches(['v', 'V']) == self.version.trim_start_matches(['v', 'V']) {
            return false;
        }
        match (parse_version(name), self.version_number) {
            (Some(there), Some(here)) => there > here,
            _ => true,
        }
    }

    /// Whether the store entry `entry` is a newer version than this one. When either version
    /// can't be read as numbers, a different version name counts as newer, as there is no other
    /// way to tell.
    pub fn update_in(&self, entry: &Value) -> bool {
        let Some(name) = entry.get("addonVersionName").and_then(Value::as_str) else { return false };
        if name == self.version {
            return false;
        }
        match (entry.get("addonVersionNumber").and_then(version_number), self.version_number) {
            (Some(store), Some(here)) => store > here,
            _ => true,
        }
    }
}

/// `{"major": 2026, "minor": 1, "patch": 0}` as numbers.
fn version_number(value: &Value) -> Option<[u64; 3]> {
    Some([value.get("major")?.as_u64()?, value.get("minor")?.as_u64()?, value.get("patch")?.as_u64()?])
}

/// The first three numbers in a version name (`2026.1` is `[2026, 1, 0]`); `None` when it doesn't
/// start with a number.
fn parse_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().trim_start_matches(['v', 'V']).split(['.', '-', ' ', '+']);
    let first = parts.next()?.parse().ok()?;
    let mut rest = parts.map_while(|p| p.parse::<u64>().ok());
    Some([first, rest.next().unwrap_or(0), rest.next().unwrap_or(0)])
}

/// Every add-on in NVDA's `addons` folder, by ID.
pub fn installed(config_dir: &Path) -> Vec<Installed> {
    let addons = config_dir.join("addons");
    let state = State::load(config_dir).unwrap_or_default();
    let mut current: Vec<Manifest> = Vec::new();
    let mut staged: Vec<Manifest> = Vec::new();
    for entry in fs::read_dir(&addons).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(DELETE_SUFFIX) || !entry.path().is_dir() {
            continue;
        }
        let Some(manifest) = folder_manifest(&entry.path()) else { continue };
        if name.ends_with(PENDING_INSTALL_SUFFIX) {
            staged.push(manifest);
        } else {
            current.push(manifest);
        }
    }
    let mut out: Vec<Installed> = Vec::new();
    for manifest in &current {
        let update = staged.iter().find(|s| s.name.eq_ignore_ascii_case(&manifest.name));
        let status = if let Some(new) = update {
            Status::UpdateAtRestart { to: new.version.clone() }
        } else if state.has(PENDING_REMOVES, &manifest.name) {
            Status::RemoveAtRestart
        } else if (state.has(DISABLED, &manifest.name) && !state.has(PENDING_ENABLE, &manifest.name))
            || state.has(PENDING_DISABLE, &manifest.name)
        {
            Status::Disabled
        } else {
            Status::Enabled
        };
        out.push(entry_for(&addons, manifest, status));
    }
    for manifest in staged.iter().filter(|s| !current.iter().any(|c| c.name.eq_ignore_ascii_case(&s.name))) {
        out.push(entry_for(&addons, manifest, Status::InstallAtRestart));
    }
    out.sort_by_key(|a| a.id.to_lowercase());
    out
}

fn entry_for(addons: &Path, manifest: &Manifest, status: Status) -> Installed {
    let record = store_record(addons, &manifest.name);
    let field = |key: &str| record.as_ref().and_then(|r| r.get(key));
    let record_is_this_version = field("addonVersionName").and_then(Value::as_str) == Some(manifest.version.as_str());
    Installed {
        id: manifest.name.clone(),
        summary: manifest.summary.clone(),
        version: manifest.version.clone(),
        store_channel: field("channel").and_then(Value::as_str).map(str::to_string),
        version_number: field("addonVersionNumber")
            .filter(|_| record_is_this_version)
            .and_then(version_number)
            .or_else(|| parse_version(&manifest.version)),
        status,
    }
}

/// The store's record of an installed add-on (`<id>.json`), when there is one.
fn store_record(addons: &Path, id: &str) -> Option<Value> {
    let path = find_entry(addons, &format!("{id}.json"))?;
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// How long a saved store list or category list is used before the store is asked again.
pub const LIST_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(12 * 60 * 60);
/// NVDA's add-on store (`addonStore/network.py`).
pub const STORE_BASE_URL: &str = "https://addonStore.nvaccess.org";
/// The store's list is a few megabytes; more than this is refused.
const STORE_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The installed NVDA's version (`2026.3.3`), from Windows' list of installed programs.
pub fn installed_version() -> Option<String> {
    crate::detect::windows_programs_named("NVDA")
        .into_iter()
        .find_map(|e| e.version)
        .and_then(|v| parse_version(&v))
        .map(|[a, b, c]| format!("{a}.{b}.{c}"))
}

/// A list the launcher downloads, with whether it is a saved copy because the source couldn't be
/// reached, and when it was fetched.
#[derive(Clone, Debug)]
pub struct Fetched<T> {
    pub value: T,
    pub stale: bool,
    pub fetched: Option<chrono::DateTime<chrono::Local>>,
}

/// The NVDA Add-on Store's stable add-ons for NVDA `version` (`2026.3.3`), or the newest of every
/// add-on when `version` is `None` or the store has no list for it. Kept for [`LIST_MAX_AGE`],
/// unless `fresh` (the person asked to check now).
pub fn store_list(client: &crate::http::Client, version: Option<&str>, fresh: bool) -> Result<Fetched<Vec<Value>>, String> {
    let mut versions: Vec<&str> = version.into_iter().collect();
    versions.push("latest");
    let mut last_error = String::new();
    for v in versions {
        let url = format!("{STORE_BASE_URL}/en/stable/{v}.json");
        match saved_or_fetched(client, &url, &format!("store-stable-{v}.json"), STORE_MAX_BYTES, fresh) {
            Ok(fetched) => {
                let list: Vec<Value> = match serde_json::from_slice(&fetched.value) {
                    Ok(Value::Array(list)) => list,
                    _ => {
                        last_error = "The NVDA Add-on Store sent a list the launcher can't read.".into();
                        continue;
                    }
                };
                log::line(format!("nvda: {} add-ons in the store's list for {v}{}", list.len(), if fetched.stale { " (saved copy)" } else { "" }));
                return Ok(Fetched { value: list, stale: fetched.stale, fetched: fetched.fetched });
            }
            Err(e) => last_error = e,
        }
    }
    Err(last_error)
}

/// `nvda.md`, the add-ons sorted into categories: from the launcher's catalog (or its repository
/// when there's no catalog yet), else the saved copy, else the copy built into the launcher. Read
/// each time, so an add-on just added to it shows once the catalog has it.
pub fn category_text(client: &crate::http::Client) -> String {
    match saved_or_fetched(client, blindcraft_core::nvda_list::NVDA_LIST_URL, "nvda.md", 4 * 1024 * 1024, true) {
        Ok(fetched) => String::from_utf8_lossy(&fetched.value).into_owned(),
        Err(e) => {
            log::line(format!("nvda: nvda.md not read, using the built-in copy: {e}"));
            blindcraft_core::nvda_list::builtin().to_string()
        }
    }
}

/// The file at `url`: the copy saved as `name` while it is younger than [`LIST_MAX_AGE`] (and not
/// `fresh`), else fetched and saved. When it can't be fetched, the saved copy of any age, marked stale.
fn saved_or_fetched(client: &crate::http::Client, url: &str, name: &str, max: u64, fresh: bool) -> Result<Fetched<Vec<u8>>, String> {
    let saved = crate::paths::cache_dir().join("nvda").join(name);
    let modified = fs::metadata(&saved).and_then(|m| m.modified()).ok();
    let when = modified.map(chrono::DateTime::<chrono::Local>::from);
    let young = !fresh && modified.and_then(|t| t.elapsed().ok()).is_some_and(|age| age < LIST_MAX_AGE);
    if young && let Ok(bytes) = fs::read(&saved) {
        return Ok(Fetched { value: bytes, stale: false, fetched: when });
    }
    match client.fetch(url, max) {
        Ok(bytes) => {
            if let Err(e) = util::write_atomic(&saved, &bytes) {
                log::line(format!("nvda: {} not saved: {e}", saved.display()));
            }
            Ok(Fetched { value: bytes, stale: false, fetched: Some(chrono::Local::now()) })
        }
        Err(e) => {
            log::line(format!("nvda: {url} not fetched: {e:?}"));
            let message = match e {
                crate::http::HttpError::NotFound => format!("{url} isn't there."),
                crate::http::HttpError::Status(code) => format!("{url} answered with error {code}."),
                crate::http::HttpError::Network(n) | crate::http::HttpError::Body(n) => format!("{url} could not be reached ({n}). Check the internet connection."),
                other => other.to_string(),
            };
            match fs::read(&saved) {
                Ok(bytes) => Ok(Fetched { value: bytes, stale: true, fetched: when }),
                Err(_) => Err(message),
            }
        }
    }
}

/// The entry in `dir` whose name matches `name` ignoring case, as NVDA's folders on Windows do.
fn find_entry(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// When a change takes effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Done: NVDA loads it when it next starts.
    Now,
    /// Staged: NVDA makes the change when it next starts. Offer to [`restart`] it.
    AtRestart,
}

/// Installs, or updates, the add-on in `bundle` (its `.nvda-addon` file, already downloaded and
/// checked) from the store entry `entry`. While NVDA runs, the change is staged for its next start.
pub fn install(config_dir: &Path, bundle: &Path, entry: &Value, nvda_running: bool) -> Result<When, AddonError> {
    let id = entry.get("addonId").and_then(Value::as_str).unwrap_or_default();
    if let Some(missing) = STORE_FIELDS.iter().find(|f| entry.get(**f).is_none_or(Value::is_null)) {
        return Err(AddonError(format!("The store's entry for {id} has no {missing}, so it was not installed.")));
    }
    let manifest = bundle_manifest(bundle)?;
    if !manifest.name.eq_ignore_ascii_case(id) {
        return Err(AddonError(format!("The downloaded add-on calls itself {}, not {id}, so it was not installed.", manifest.name)));
    }
    install_bundle(config_dir, bundle, &manifest, Some(entry), nvda_running)
}

/// Installs, or updates, the add-on in `bundle` from the latest release of the GitHub repository
/// `repo` (`owner/repo`), for an add-on that isn't in the NVDA Add-on Store. No store record is
/// written (an earlier one is removed), so NVDA lists it as external, and `sources` (see
/// [`github_sources_file`]) remembers the repository, so the launcher can offer its updates.
/// Returns when it takes effect and the add-on's ID.
pub fn install_from_github(config_dir: &Path, bundle: &Path, repo: &str, sources: &Path, nvda_running: bool) -> Result<(When, String), AddonError> {
    let manifest = bundle_manifest(bundle)?;
    let when = install_bundle(config_dir, bundle, &manifest, None, nvda_running)?;
    let mut known = github_sources(sources);
    known.retain(|id, _| !id.eq_ignore_ascii_case(&manifest.name));
    known.insert(manifest.name.clone(), repo.to_string());
    save_github_sources(sources, &known)?;
    Ok((when, manifest.name))
}

/// Where the launcher remembers which GitHub repository each add-on it installed from GitHub came
/// from: `nvda-github.json` in its data folder.
pub fn github_sources_file() -> PathBuf {
    crate::paths::data_dir().join("nvda-github.json")
}

/// The add-ons installed from GitHub, by ID: their repositories (`owner/repo`).
pub fn github_sources(file: &Path) -> std::collections::BTreeMap<String, String> {
    fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Forgets where the add-on `id` came from (after it is removed).
pub fn forget_github_source(file: &Path, id: &str) -> Result<(), AddonError> {
    let mut known = github_sources(file);
    let before = known.len();
    known.retain(|known_id, _| !known_id.eq_ignore_ascii_case(id));
    if known.len() == before {
        return Ok(());
    }
    save_github_sources(file, &known)
}

fn save_github_sources(file: &Path, known: &std::collections::BTreeMap<String, String>) -> Result<(), AddonError> {
    let bytes = serde_json::to_vec_pretty(known).map_err(|e| AddonError(e.to_string()))?;
    util::write_atomic(file, &bytes).map_err(|e| disk("Could not write", file, e))
}

/// The latest release of the GitHub repository `repo`, its `.nvda-addon` file when it has one,
/// and whether the release is a saved copy. `None` when the repository has no release. A reply
/// up to [`LIST_MAX_AGE`] old stands, so opening the page doesn't spend GitHub's hourly limit.
pub fn github_release(
    client: &crate::http::Client,
    repo: &str,
) -> Result<Option<(blindcraft_core::release::Release, Option<Asset>, bool)>, crate::http::HttpError> {
    let app = blindcraft_core::catalog::listed_app(repo, None, None).map_err(|e| crate::http::HttpError::Body(e.to_string()))?;
    let ask = crate::http::Ask { priority: crate::http::Priority::Background, max_age: LIST_MAX_AGE.as_secs() as i64 };
    let Some((release, stale)) = crate::github::latest_release_as(client, &app, ask)? else { return Ok(None) };
    let asset = release.assets.iter().find(|a| a.name.to_lowercase().ends_with(".nvda-addon")).cloned();
    log::line(format!("nvda: {repo} {}: {}", release.tag, asset.as_ref().map_or("no .nvda-addon file".to_string(), |a| a.name.clone())));
    Ok(Some((release, asset, stale)))
}

/// `2024.1.0` (or `2024.1`) as the store writes versions: `{"major", "minor", "patch"}`.
fn store_version(text: &str) -> Value {
    let parts: Vec<u64> = text.trim().split('.').map_while(|p| p.trim().parse().ok()).collect();
    if parts.is_empty() {
        return Value::Null;
    }
    serde_json::json!({ "major": parts[0], "minor": parts.get(1).copied().unwrap_or(0), "patch": parts.get(2).copied().unwrap_or(0) })
}

/// A GitHub add-on's entry in the NVDA Add-on Store's form, so the launcher shows it as it shows
/// a store add-on: its manifest's name, description, author, version and NVDA versions, the
/// release's date and file, the repository's licence, and the manifest's changelog (else the
/// release notes). Made by the catalog builder.
pub fn github_entry_from(repo: &str, release: &blindcraft_core::release::Release, asset: &Asset, manifest: &Manifest, licence: Option<&str>) -> Value {
    let text = |s: &str| if s.trim().is_empty() { Value::Null } else { Value::String(s.trim().to_string()) };
    let version = if manifest.version.trim().is_empty() { release.tag.trim_start_matches('v').to_string() } else { manifest.version.clone() };
    let submitted = chrono::DateTime::parse_from_rfc3339(&release.published_at).map(|t| t.timestamp_millis()).ok();
    let changelog = if manifest.changelog.trim().is_empty() { release.notes.as_str() } else { manifest.changelog.as_str() };
    serde_json::json!({
        "addonId": text(&manifest.name),
        "displayName": text(&manifest.summary),
        "description": text(&manifest.description),
        "publisher": text(&manifest.author),
        "addonVersionName": version,
        "addonVersionNumber": store_version(&version),
        "minNVDAVersion": store_version(&manifest.minimum_nvda),
        "lastTestedVersion": store_version(&manifest.last_tested_nvda),
        "channel": "stable",
        "homepage": text(&manifest.url),
        "license": licence.map_or(Value::Null, text),
        "sourceURL": format!("https://github.com/{repo}"),
        "URL": asset.download_url,
        "sha256": asset.sha256,
        "changelog": text(changelog),
        "submissionTime": submitted,
    })
}

/// The catalog's Store-form entry for the GitHub add-on `repo` (see [`github_entry_from`]).
pub fn github_entry(client: &crate::http::Client, repo: &str) -> Option<Value> {
    client.catalog_extra(&format!("nvda-entry:{repo}")).and_then(|t| serde_json::from_str(&t).ok())
}

/// Puts the add-on in `bundle` into NVDA's `addons` folder (staged while NVDA runs) and writes
/// its store record, or removes an earlier one when `record` is `None`.
fn install_bundle(config_dir: &Path, bundle: &Path, manifest: &Manifest, record: Option<&Value>, nvda_running: bool) -> Result<When, AddonError> {
    let name = manifest.name.as_str();
    log::line(format!("nvda: installing {name} {} into {}{}", manifest.version, config_dir.display(), if nvda_running { " (NVDA is running: staged for its next start)" } else { "" }));
    let addons = config_dir.join("addons");
    fs::create_dir_all(&addons).map_err(|e| disk("Could not make", &addons, e))?;
    let mut state = State::load(config_dir)?;

    // Unpack beside the add-on first, so a failure leaves what's installed as it was.
    let staged = addons.join(format!("{name}{PENDING_INSTALL_SUFFIX}"));
    if let Some(old) = find_entry(&addons, &format!("{name}{PENDING_INSTALL_SUFFIX}")) {
        fs::remove_dir_all(&old).map_err(|e| disk("Could not remove the earlier staged copy", &old, e))?;
    }
    if let Err(e) = unpack::unzip(bundle, &staged) {
        let _ = fs::remove_dir_all(&staged);
        return Err(disk("Could not unpack the add-on into", &staged, e));
    }
    if folder_manifest(&staged).is_none() {
        let _ = fs::remove_dir_all(&staged);
        return Err(AddonError(format!("The add-on unpacked into {} has no usable manifest, so it was not installed.", staged.display())));
    }
    let current = find_entry(&addons, name).filter(|p| p.is_dir());

    let when = if nvda_running {
        // As NVDA's store does for an install while NVDA runs: the earlier version is removed and
        // the new one moved into place at NVDA's next start.
        if current.is_some() {
            state.add(PENDING_REMOVES, name);
        } else {
            state.discard(PENDING_REMOVES, name);
        }
        state.discard(PENDING_DISABLE, name);
        state.add(PENDING_INSTALLS, name);
        When::AtRestart
    } else {
        if let Some(current) = &current {
            move_out(current)?;
        }
        let target = addons.join(name);
        fs::rename(&staged, &target).map_err(|e| disk("Could not move the add-on into place at", &target, e))?;
        for list in CLEARED_WHEN_DONE {
            state.discard(list, name);
        }
        When::Now
    };
    state.save(config_dir)?;
    match record {
        Some(entry) => write_store_record(&addons, entry)?,
        None => {
            if let Some(old) = find_entry(&addons, &format!("{name}.json")) {
                fs::remove_file(&old).map_err(|e| disk("Could not remove the store record", &old, e))?;
            }
        }
    }
    log::line(format!("nvda: installed {name} {} ({when:?})", manifest.version));
    Ok(when)
}

/// Removes the add-on `id`. While NVDA runs, its removal is staged for NVDA's next start; a copy
/// only staged to install is removed at once.
pub fn remove(config_dir: &Path, id: &str, nvda_running: bool) -> Result<When, AddonError> {
    let addons = config_dir.join("addons");
    let staged = find_entry(&addons, &format!("{id}{PENDING_INSTALL_SUFFIX}")).filter(|p| p.is_dir());
    let current = find_entry(&addons, id).filter(|p| p.is_dir());
    if staged.is_none() && current.is_none() {
        return Err(AddonError(format!("{id} is not installed in NVDA.")));
    }
    // The name as NVDA knows it, from the manifest.
    let name = current
        .as_deref()
        .or(staged.as_deref())
        .and_then(folder_manifest)
        .map(|m| m.name)
        .unwrap_or_else(|| id.to_string());
    log::line(format!("nvda: removing {name} from {}{}", config_dir.display(), if nvda_running { " (NVDA is running: staged for its next start)" } else { "" }));
    let mut state = State::load(config_dir)?;

    if let Some(staged) = &staged {
        // NVDA hasn't loaded a staged copy, so it can go now.
        fs::remove_dir_all(staged).map_err(|e| disk("Could not remove the staged copy", staged, e))?;
        state.discard(PENDING_INSTALLS, &name);
        state.discard(PENDING_OVERRIDE_COMPATIBILITY, &name);
    }
    let when = match &current {
        None => When::Now,
        Some(_) if nvda_running => {
            state.add(PENDING_REMOVES, &name);
            state.discard(PENDING_DISABLE, &name);
            When::AtRestart
        }
        Some(current) => {
            move_out(current)?;
            for list in CLEARED_WHEN_DONE {
                state.discard(list, &name);
            }
            When::Now
        }
    };
    state.save(config_dir)?;
    if let Some(record) = find_entry(&addons, &format!("{id}.json")) {
        fs::remove_file(&record).map_err(|e| disk("Could not remove the store record", &record, e))?;
    }
    log::line(format!("nvda: removed {name} ({when:?})"));
    Ok(when)
}

/// Takes an add-on folder out of use as NVDA does: renamed to `<name>.<time>.delete`, then
/// deleted. Whatever can't be deleted now, NVDA deletes at its next start.
fn move_out(folder: &Path) -> Result<(), AddonError> {
    let stamp = chrono::Local::now().format("%Y%m%d%H%M%S%f");
    let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let doomed = folder.with_file_name(format!("{name}.{stamp}{DELETE_SUFFIX}"));
    fs::rename(folder, &doomed).map_err(|e| disk("Could not move aside", folder, e))?;
    if let Err(e) = fs::remove_dir_all(&doomed) {
        log::line(format!("nvda: {} is left for NVDA to delete at its next start: {e}", doomed.display()));
    }
    Ok(())
}

/// Writes the store's record of an installed add-on, `<addonId>.json`, as NVDA's store does
/// (`_cacheInstalledAddon`): the add-on's entry from the store's list.
fn write_store_record(addons: &Path, entry: &Value) -> Result<(), AddonError> {
    let id = entry.get("addonId").and_then(Value::as_str).unwrap_or_default();
    if let Some(old) = find_entry(addons, &format!("{id}.json")) {
        let _ = fs::remove_file(old);
    }
    let path = addons.join(format!("{id}.json"));
    let bytes = serde_json::to_vec(entry).map_err(|e| AddonError(e.to_string()))?;
    util::write_atomic(&path, &bytes).map_err(|e| disk("Could not write the store record", &path, e))
}

/// NVDA's `addonsState.json`: lists of add-on names, compared ignoring case. Anything else in the
/// file is kept as it was.
#[derive(Clone, Debug, Default)]
struct State {
    map: Map<String, Value>,
}

impl State {
    fn load(config_dir: &Path) -> Result<Self, AddonError> {
        let path = config_dir.join(STATE_FILE);
        let bytes = match fs::metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(disk("Could not read", &path, e)),
            Ok(meta) if meta.len() > MAX_STATE_BYTES => {
                return Err(AddonError(format!("{} is larger than NVDA allows, so the launcher left it alone.", path.display())));
            }
            Ok(_) => fs::read(&path).map_err(|e| disk("Could not read", &path, e))?,
        };
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(map)) => Ok(Self { map }),
            _ => Err(AddonError(format!("{} isn't readable, so the launcher left it alone.", path.display()))),
        }
    }

    fn save(&self, config_dir: &Path) -> Result<(), AddonError> {
        let path = config_dir.join(STATE_FILE);
        let bytes = serde_json::to_vec(&self.map).map_err(|e| AddonError(e.to_string()))?;
        util::write_atomic(&path, &bytes).map_err(|e| disk("Could not write", &path, e))
    }

    fn has(&self, list: &str, name: &str) -> bool {
        self.map
            .get(list)
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().any(|v| v.as_str().is_some_and(|s| same(s, name))))
    }

    fn add(&mut self, list: &str, name: &str) {
        if self.has(list, name) {
            return;
        }
        let items = self.map.entry(list.to_string()).or_insert_with(|| Value::Array(Vec::new()));
        if !items.is_array() {
            *items = Value::Array(Vec::new());
        }
        if let Value::Array(items) = items {
            items.push(Value::String(name.to_string()));
        }
    }

    fn discard(&mut self, list: &str, name: &str) {
        if let Some(Value::Array(items)) = self.map.get_mut(list) {
            items.retain(|v| !v.as_str().is_some_and(|s| same(s, name)));
        }
    }
}

/// Add-on names match ignoring case, as NVDA compares them (`CaseInsensitiveSet`).
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("bcl-nvda-{label}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn bundle(dir: &Path, name: &str, version: &str) -> PathBuf {
        let path = dir.join(format!("{name}-{version}.nvda-addon"));
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("manifest.ini", options).unwrap();
        write!(zip, "name = {name}\nsummary = \"The {name} add-on\"\nversion = {version}\ndescription = \"\"\"Line one\nline two\"\"\"\nauthor = someone\n").unwrap();
        zip.start_file("globalPlugins/plugin.py", options).unwrap();
        write!(zip, "# {version}\n").unwrap();
        zip.finish().unwrap();
        path
    }

    fn entry(id: &str, version: &str) -> Value {
        serde_json::json!({
            "addonId": id, "displayName": id, "publisher": "p", "channel": "stable",
            "addonVersionName": version, "addonVersionNumber": {"major": 1, "minor": 0, "patch": 0},
            "license": "GPL v2", "sourceURL": "https://example.invalid/src", "URL": "https://example.invalid/a.nvda-addon",
            "sha256": "AB", "minNVDAVersion": {"major": 2024, "minor": 1, "patch": 0},
            "lastTestedVersion": {"major": 2026, "minor": 1, "patch": 0}
        })
    }

    fn state(config: &Path) -> Value {
        serde_json::from_slice(&fs::read(config.join(STATE_FILE)).unwrap()).unwrap()
    }

    #[test]
    fn reads_manifests() {
        let m = parse_manifest("\u{feff}name = clock\nsummary = \"Clock and calendar\"\ndescription = \"\"\"Two\nlines with version = 9\"\"\"\nversion = 2026.1 # comment\n[translations]\n");
        assert_eq!(m.name, "clock");
        assert_eq!(m.summary, "Clock and calendar");
        assert_eq!(m.version, "2026.1");
        assert_eq!(m.description, "Two\nlines with version = 9");
    }

    #[test]
    fn reads_reg_output() {
        let out = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\NVDA\r\n    startMenuFolder    REG_SZ    NVDA\r\n    configInLocalAppData    REG_DWORD    0x1\r\n\r\n";
        let values = reg_values(out);
        assert_eq!(values[1], ("configInLocalAppData".into(), "REG_DWORD".into(), "0x1".into()));
        let default = "\r\nHKEY_LOCAL_MACHINE\\...\\nvda.exe\r\n    (Standard)    REG_SZ    C:\\Program Files\\NVDA\\nvda.exe\r\n";
        assert_eq!(reg_values(default)[0].2, r"C:\Program Files\NVDA\nvda.exe");
    }

    #[test]
    fn installs_updates_and_removes_while_nvda_is_closed() {
        let tmp = TempDir::new("closed");
        let config = tmp.0.join("nvda");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join(STATE_FILE), r#"{"disabledAddons": ["Clock", "other"], "backCompatToAPIVersion": [2026, 1, 0]}"#).unwrap();

        assert_eq!(install(&config, &bundle(&tmp.0, "clock", "1.0"), &entry("clock", "1.0"), false).unwrap(), When::Now);
        let list = installed(&config);
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].version.as_str(), list[0].store_channel.as_deref(), &list[0].status), ("1.0", Some("stable"), &Status::Enabled));
        assert_eq!(state(&config)["disabledAddons"], serde_json::json!(["other"]));
        assert_eq!(state(&config)["backCompatToAPIVersion"], serde_json::json!([2026, 1, 0]));

        assert_eq!(install(&config, &bundle(&tmp.0, "clock", "2.0"), &entry("clock", "2.0"), false).unwrap(), When::Now);
        assert_eq!(installed(&config)[0].version, "2.0");
        assert_eq!(fs::read_to_string(config.join("addons/clock/globalPlugins/plugin.py")).unwrap(), "# 2.0\n");
        assert_eq!(fs::read_dir(config.join("addons")).unwrap().count(), 2, "only clock and clock.json");

        assert_eq!(remove(&config, "CLOCK", false).unwrap(), When::Now);
        assert!(installed(&config).is_empty());
        assert_eq!(fs::read_dir(config.join("addons")).unwrap().count(), 0);
    }

    #[test]
    fn stages_changes_while_nvda_runs() {
        let tmp = TempDir::new("running");
        let config = tmp.0.join("nvda");
        install(&config, &bundle(&tmp.0, "clock", "1.0"), &entry("clock", "1.0"), false).unwrap();

        // An update: the new version waits beside the old one, which NVDA removes first.
        assert_eq!(install(&config, &bundle(&tmp.0, "clock", "2.0"), &entry("clock", "2.0"), true).unwrap(), When::AtRestart);
        assert!(config.join("addons/clock.pendingInstall/manifest.ini").is_file());
        assert_eq!(fs::read_to_string(config.join("addons/clock/globalPlugins/plugin.py")).unwrap(), "# 1.0\n");
        assert_eq!(installed(&config)[0].status, Status::UpdateAtRestart { to: "2.0".into() });
        assert_eq!(state(&config)[PENDING_REMOVES], serde_json::json!(["clock"]));
        assert_eq!(state(&config)[PENDING_INSTALLS], serde_json::json!(["clock"]));

        // A new add-on: staged only.
        install(&config, &bundle(&tmp.0, "wordNav", "1.0"), &entry("wordNav", "1.0"), true).unwrap();
        assert_eq!(installed(&config)[1].status, Status::InstallAtRestart);
        assert!(state(&config)[PENDING_REMOVES].as_array().unwrap().iter().all(|v| v != "wordNav"));

        // Removing the staged new add-on takes it away at once.
        assert_eq!(remove(&config, "wordNav", true).unwrap(), When::Now);
        assert!(!config.join("addons/wordNav.pendingInstall").exists());
        assert!(!config.join("addons/wordNav.json").exists());
        assert_eq!(state(&config)[PENDING_INSTALLS], serde_json::json!(["clock"]));

        // Removing clock drops its staged update and marks it for removal at NVDA's next start.
        assert_eq!(remove(&config, "clock", true).unwrap(), When::AtRestart);
        assert!(!config.join("addons/clock.pendingInstall").exists());
        assert!(config.join("addons/clock").is_dir());
        assert_eq!(installed(&config)[0].status, Status::RemoveAtRestart);
        assert_eq!(state(&config)[PENDING_INSTALLS], serde_json::json!([]));
    }

    #[test]
    fn refuses_a_bundle_that_is_not_the_store_entry() {
        let tmp = TempDir::new("mismatch");
        let config = tmp.0.join("nvda");
        let err = install(&config, &bundle(&tmp.0, "clock", "1.0"), &entry("calendar", "1.0"), false).unwrap_err();
        assert!(err.0.contains("calls itself clock"));
        assert!(installed(&config).is_empty());
        let mut partial = entry("clock", "1.0");
        partial.as_object_mut().unwrap().remove("sha256");
        assert!(install(&config, &bundle(&tmp.0, "clock", "1.0"), &partial, false).unwrap_err().0.contains("sha256"));
    }

    #[test]
    fn tells_an_update() {
        assert_eq!(parse_version("v2026.1"), Some([2026, 1, 0]));
        assert_eq!(parse_version("1.2.3-beta"), Some([1, 2, 3]));
        assert_eq!(parse_version("beta"), None);
        let here = |version: &str| Installed {
            id: "clock".into(),
            summary: String::new(),
            version: version.into(),
            store_channel: None,
            version_number: parse_version(version),
            status: Status::Enabled,
        };
        let mut store = entry("clock", "1.10.0");
        store["addonVersionNumber"] = serde_json::json!({"major": 1, "minor": 10, "patch": 0});
        assert!(here("1.9").update_in(&store));
        assert!(!here("1.10.0").update_in(&store));
        assert!(!here("2.0").update_in(&store));
        assert!(here("nightly").update_in(&store));

        // A store record for the installed version gives its number.
        let tmp = TempDir::new("numbers");
        let config = tmp.0.join("nvda");
        let mut record = entry("clock", "1.0");
        record["addonVersionNumber"] = serde_json::json!({"major": 1, "minor": 0, "patch": 7});
        install(&config, &bundle(&tmp.0, "clock", "1.0"), &record, false).unwrap();
        assert_eq!(installed(&config)[0].version_number, Some([1, 0, 7]));
    }

    #[test]
    fn installs_from_github_without_a_store_record() {
        let tmp = TempDir::new("github");
        let config = tmp.0.join("nvda");
        let sources = tmp.0.join("launcher/nvda-github.json");
        install(&config, &bundle(&tmp.0, "clock", "1.0"), &entry("clock", "1.0"), false).unwrap();
        assert!(config.join("addons/clock.json").is_file());

        // The same add-on from a repository takes the store's place: no record, so NVDA calls it external.
        let (when, id) = install_from_github(&config, &bundle(&tmp.0, "clock", "1.1"), "someone/clock-nvda", &sources, false).unwrap();
        assert_eq!((when, id.as_str()), (When::Now, "clock"));
        assert!(!config.join("addons/clock.json").exists());
        let list = installed(&config);
        assert_eq!((list[0].version.as_str(), list[0].store_channel.as_deref()), ("1.1", None));
        assert_eq!(github_sources(&sources).get("clock").map(String::as_str), Some("someone/clock-nvda"));

        // Staged while NVDA runs, like a store install.
        let (when, _) = install_from_github(&config, &bundle(&tmp.0, "clock", "1.2"), "someone/clock-nvda", &sources, true).unwrap();
        assert_eq!(when, When::AtRestart);
        assert_eq!(installed(&config)[0].status, Status::UpdateAtRestart { to: "1.2".into() });

        assert!(list[0].older_than("v1.2"));
        assert!(!list[0].older_than("v1.1"));
        assert!(!list[0].older_than("1.0.9"));

        remove(&config, "clock", false).unwrap();
        forget_github_source(&sources, "Clock").unwrap();
        assert!(github_sources(&sources).is_empty());
    }

    #[test]
    fn names_the_download() {
        let asset = download_asset(&entry("clock", "2026.1/x")).unwrap();
        assert_eq!(asset.name, "clock-2026.1_x.nvda-addon");
        assert_eq!(asset.sha256.as_deref(), Some("ab"));
    }
}
