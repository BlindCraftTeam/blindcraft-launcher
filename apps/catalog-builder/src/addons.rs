//! The GitHub add-ons that `nvda.md` lists: each one's latest release, in the form of GitHub's
//! `releases/latest` reply (what the launcher asks for), and its entry in the NVDA Add-on Store's
//! form (`nvda-entry:owner/repo`).
//!
//! Hundreds of add-ons are listed, so GitHub is asked gently:
//!
//! - Their latest releases come from GitHub's GraphQL API, [`PER_QUERY`] repositories a request,
//!   not two requests each.
//! - An add-on whose file is the same as in the last catalog keeps its entry from it; nothing
//!   is downloaded.
//! - A new file's `manifest.ini` is read from its end and its middle (range requests), not by
//!   downloading the whole file, which can be hundreds of megabytes.
//! - Only a file GitHub publishes no SHA-256 for (files uploaded before GitHub kept them) is
//!   downloaded whole, once for each release, to work out its SHA-256. The launcher checks the
//!   file it downloads against that.
//! - Some authors keep their add-on file in the repository instead of making a release. For a
//!   repository with no release that has an add-on file, the newest `.nvda-addon` file in the
//!   repository is used (see [`from_repo`]). A repository is looked through again only when it
//!   has changed since the last catalog.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use blindcraft_core::{catalog, release};
use blindcraft_native::http::{CatalogFile, Client};
use blindcraft_native::{log, nvda};
use serde_json::{Value, json};

/// Repositories asked about in one GraphQL request.
const PER_QUERY: usize = 50;
/// The largest add-on file downloaded whole to work out its SHA-256.
const MAX_CHECKSUM_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// A pause between add-ons whose files are read, so github.com isn't asked hundreds of times at once.
const PAUSE: Duration = Duration::from_millis(200);
/// A repository with more `.nvda-addon` files than this is a collection of many add-ons, and
/// isn't looked through.
const MAX_REPO_FILES: usize = 20;

/// What GitHub says about one repository: its licence, and its latest release in the form of a
/// `releases/latest` reply (`None` when it has no release).
struct Found {
    licence: Option<String>,
    release: Option<Value>,
    /// The latest commit on its default branch.
    head: Option<String>,
}

/// Counts for the log.
#[derive(Default)]
struct Tally {
    kept: usize,
    read: usize,
    checksummed: usize,
    from_repo: usize,
    repo_kept: usize,
    no_release: usize,
    no_file: usize,
    failed: usize,
    not_found: usize,
}

/// Records each repository's latest release and entry. `old` is the last catalog, when it could
/// be read. An error means GitHub couldn't be asked, so no catalog should be written.
pub fn record(client: &Client, repos: &[String], old: Option<&CatalogFile>, work: &Path) -> Result<(), String> {
    let found = ask_github(client, repos)?;
    let mut tally = Tally::default();
    for repo in repos {
        let Ok(app) = catalog::listed_app(repo, None, None) else { continue };
        let url = app.latest_release_api();
        let Some(found) = found.get(repo) else {
            log::line(format!("builder: {repo}: no such repository on GitHub"));
            client.record_reply(&url, None);
            tally.not_found += 1;
            continue;
        };
        let Some(mut reply) = found.release.clone() else {
            if from_repo(client, repo, &url, found, old, work, &mut tally) {
                continue;
            }
            log::line(format!("builder: {repo}: no release"));
            client.record_reply(&url, None);
            tally.no_release += 1;
            continue;
        };
        let parsed = match release::parse_release(&reply.to_string()) {
            Ok(r) => r,
            Err(e) => return Err(format!("{repo}: GitHub's reply couldn't be read: {e}")),
        };
        // The launcher installs the first .nvda-addon file, so this reads the same one.
        let Some(mut asset) = parsed.assets.iter().find(|a| a.name.to_lowercase().ends_with(".nvda-addon")).cloned() else {
            if from_repo(client, repo, &url, found, old, work, &mut tally) {
                continue;
            }
            log::line(format!("builder: {repo} {}: no .nvda-addon file", parsed.tag));
            client.record_reply(&url, Some(reply.to_string()));
            tally.no_file += 1;
            continue;
        };

        if let Some((entry, sha)) = old.and_then(|old| unchanged_entry(old, repo, &url, &asset)) {
            set_digest(&mut reply, &asset.download_url, &sha);
            client.record_reply(&url, Some(reply.to_string()));
            client.record_extra(&format!("nvda-entry:{repo}"), entry);
            tally.kept += 1;
            continue;
        }

        std::thread::sleep(PAUSE);
        let read = match &asset.sha256 {
            Some(sha) => nvda::remote_manifest(client, &asset.download_url, asset.size).map(|m| (sha.clone(), m, false)),
            None => nvda::checksum_and_manifest(client, &asset.download_url, MAX_CHECKSUM_BYTES, work).map(|(sha, m)| (sha, m, true)),
        };
        let (sha, manifest, checksummed) = match read {
            Ok(r) => r,
            Err(e) => {
                log::line(format!("builder: {repo} {}: {e}", parsed.tag));
                client.record_reply(&url, Some(reply.to_string()));
                tally.failed += 1;
                continue;
            }
        };
        set_digest(&mut reply, &asset.download_url, &sha);
        client.record_reply(&url, Some(reply.to_string()));
        asset.sha256 = Some(sha);
        let entry = nvda::github_entry_from(repo, &parsed, &asset, &manifest, found.licence.as_deref());
        log::line(format!(
            "builder: {repo}: {} {} by {}{}",
            manifest.summary,
            manifest.version,
            manifest.author,
            if checksummed { ", SHA-256 worked out from the whole file" } else { "" }
        ));
        client.record_extra(&format!("nvda-entry:{repo}"), entry.to_string());
        if checksummed {
            tally.checksummed += 1;
        } else {
            tally.read += 1;
        }
    }
    log::line(format!(
        "builder: GitHub add-ons: {} as in the last catalog, {} read, {} downloaded for a SHA-256, {} from a file in the repository ({} of them as in the last catalog), {} without a release, {} without an add-on file, {} not usable, {} not on GitHub",
        tally.kept,
        tally.read,
        tally.checksummed,
        tally.from_repo + tally.repo_kept,
        tally.repo_kept,
        tally.no_release,
        tally.no_file,
        tally.failed,
        tally.not_found
    ));
    Ok(())
}

/// The last catalog's entry for `repo` and its SHA-256, when its release file is the same one:
/// the same address, and the same SHA-256 (when GitHub publishes one) or else the same size.
fn unchanged_entry(old: &CatalogFile, repo: &str, url: &str, asset: &release::Asset) -> Option<(String, String)> {
    let text = old.extras.get(&format!("nvda-entry:{repo}"))?;
    let entry: Value = serde_json::from_str(text).ok()?;
    if entry.get("URL")?.as_str()? != asset.download_url {
        return None;
    }
    let sha = entry.get("sha256")?.as_str()?.to_lowercase();
    match &asset.sha256 {
        Some(now) if *now != sha => return None,
        Some(_) => {}
        None => {
            let body = old.replies.get(url)?.as_ref()?;
            let before = release::parse_release(body).ok()?;
            let size = before.assets.iter().find(|a| a.download_url == asset.download_url)?.size;
            if size != asset.size {
                return None;
            }
        }
    }
    Some((text.clone(), sha))
}

/// Writes `sha` into the reply as the `digest` of the file at `download_url`, as GitHub writes it.
fn set_digest(reply: &mut Value, download_url: &str, sha: &str) {
    if let Some(assets) = reply.get_mut("assets").and_then(Value::as_array_mut) {
        for a in assets {
            if a.get("browser_download_url").and_then(Value::as_str) == Some(download_url) {
                a["digest"] = Value::String(format!("sha256:{sha}"));
            }
        }
    }
}

/// Each repository GitHub has, with its licence and latest release.
fn ask_github(client: &Client, repos: &[String]) -> Result<BTreeMap<String, Found>, String> {
    const FIELDS: &str = "licenseInfo{name} defaultBranchRef{target{oid}} latestRelease{tagName name description url publishedAt isPrerelease releaseAssets(first:50){nodes{name size downloadUrl digest}}}";
    let mut out = BTreeMap::new();
    for (n, chunk) in repos.chunks(PER_QUERY).enumerate() {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let parts: Vec<String> = chunk
            .iter()
            .enumerate()
            .filter_map(|(i, repo)| {
                let (owner, name) = repo.split_once('/')?;
                Some(format!("r{i}:repository(owner:{},name:{}){{{FIELDS}}}", json!(owner), json!(name)))
            })
            .collect();
        let query = format!("query{{{}}}", parts.join(" "));
        let text = with_retries(|| client.graphql(&query)).map_err(|e| format!("GitHub's GraphQL API: {e}"))?;
        let reply: Value = serde_json::from_str(&text).map_err(|e| format!("GitHub's GraphQL API sent something unreadable: {e}"))?;
        // A repository that isn't there is "NOT_FOUND"; anything else means the answer can't be trusted.
        if let Some(errors) = reply.get("errors").and_then(Value::as_array) {
            for e in errors {
                if e.get("type").and_then(Value::as_str) != Some("NOT_FOUND") {
                    return Err(format!("GitHub's GraphQL API: {}", e.get("message").and_then(Value::as_str).unwrap_or("an error")));
                }
            }
        }
        for (i, repo) in chunk.iter().enumerate() {
            let node = &reply["data"][format!("r{i}")];
            if node.is_null() {
                continue;
            }
            let licence = node["licenseInfo"]["name"].as_str().filter(|l| *l != "Other").map(str::to_string);
            let release = node.get("latestRelease").filter(|r| !r.is_null()).map(release_reply);
            let head = node["defaultBranchRef"]["target"]["oid"].as_str().map(str::to_string);
            out.insert(repo.clone(), Found { licence, release, head });
        }
        log::line(format!("builder: asked GitHub about {} of {} add-on repositories", (n * PER_QUERY + chunk.len()).min(repos.len()), repos.len()));
    }
    Ok(out)
}

/// A GraphQL `latestRelease` in the form of GitHub's `releases/latest` reply, with the fields the
/// launcher reads.
fn release_reply(r: &Value) -> Value {
    let assets: Vec<Value> = r["releaseAssets"]["nodes"]
        .as_array()
        .map(|nodes| {
            nodes
                .iter()
                .map(|a| {
                    json!({
                        "name": a["name"],
                        "size": a["size"],
                        "browser_download_url": a["downloadUrl"],
                        "digest": a["digest"],
                        "state": "uploaded",
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "tag_name": r["tagName"],
        "name": r["name"],
        "body": r["description"],
        "html_url": r["url"],
        "published_at": r["publishedAt"],
        "prerelease": r["isPrerelease"],
        "draft": false,
        "assets": assets,
    })
}

/// For a repository with no release that has an add-on file: records the newest `.nvda-addon`
/// file in the repository itself as its latest release, and returns whether it did. What was
/// found is kept under `nvda-repo:owner/repo` with the commit it was found in, so an unchanged
/// repository isn't looked through again.
fn from_repo(client: &Client, repo: &str, url: &str, found: &Found, old: Option<&CatalogFile>, work: &Path, tally: &mut Tally) -> bool {
    let Some(head) = found.head.as_deref() else { return false };
    let key = format!("nvda-repo:{repo}");
    let entry_key = format!("nvda-entry:{repo}");
    if let Some(old) = old
        && let Some(was) = old.extras.get(&key)
        && let Ok(was_value) = serde_json::from_str::<Value>(was)
        && was_value["commit"].as_str() == Some(head)
    {
        if was_value["file"].is_null() {
            client.record_extra(&key, was.clone());
            return false;
        }
        if let (Some(Some(reply)), Some(entry)) = (old.replies.get(url), old.extras.get(&entry_key)) {
            client.record_extra(&key, was.clone());
            client.record_reply(url, Some(reply.clone()));
            client.record_extra(&entry_key, entry.clone());
            tally.repo_kept += 1;
            return true;
        }
    }
    std::thread::sleep(PAUSE);
    let picked = match newest_repo_file(client, repo, head, work) {
        Ok(p) => p,
        Err(why) => {
            log::line(format!("builder: {repo}: no release, and {why}"));
            client.record_extra(&key, json!({"commit": head, "file": null, "why": why}).to_string());
            return false;
        }
    };
    let version = if picked.manifest.version.trim().is_empty() { head[..7.min(head.len())].to_string() } else { picked.manifest.version.trim().to_string() };
    let file_name = picked.path.rsplit('/').next().unwrap_or(&picked.path).to_string();
    let reply = json!({
        "tag_name": version,
        "name": format!("{} {version}", picked.manifest.summary.trim()).trim(),
        "body": "",
        "html_url": format!("https://github.com/{repo}/blob/{head}/{}", encode_path(&picked.path)),
        "published_at": last_changed(client, repo, head, &picked.path).unwrap_or_default(),
        "prerelease": false,
        "draft": false,
        "assets": [{
            "name": file_name,
            "size": picked.size,
            "browser_download_url": picked.url,
            "digest": format!("sha256:{}", picked.sha),
            "state": "uploaded",
        }],
    });
    let parsed = match release::parse_release(&reply.to_string()) {
        Ok(r) => r,
        Err(e) => {
            log::line(format!("builder: {repo}: the reply made for {} couldn't be read: {e}", picked.path));
            return false;
        }
    };
    let Some(asset) = parsed.assets.first().cloned() else { return false };
    let entry = nvda::github_entry_from(repo, &parsed, &asset, &picked.manifest, found.licence.as_deref());
    log::line(format!(
        "builder: {repo}: {} {} by {}, from the file {} in the repository",
        picked.manifest.summary, picked.manifest.version, picked.manifest.author, picked.path
    ));
    client.record_reply(url, Some(reply.to_string()));
    client.record_extra(&entry_key, entry.to_string());
    client.record_extra(&key, json!({"commit": head, "file": picked.path}).to_string());
    tally.from_repo += 1;
    true
}

/// One `.nvda-addon` file in a repository, read.
struct RepoFile {
    path: String,
    size: u64,
    url: String,
    sha: String,
    manifest: nvda::Manifest,
}

/// The `.nvda-addon` file with the highest version among those in the repository at commit
/// `head`, or why there is none to use.
fn newest_repo_file(client: &Client, repo: &str, head: &str, work: &Path) -> Result<RepoFile, String> {
    let tree_url = format!("https://api.github.com/repos/{repo}/git/trees/{head}?recursive=1");
    let text = with_retries(|| client.api_get(&tree_url))
        .map_err(|e| format!("its files couldn't be listed: {e}"))?;
    let tree: Value = serde_json::from_str(&text).map_err(|e| format!("its list of files couldn't be read: {e}"))?;
    let files: Vec<(String, u64)> = tree["tree"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|i| i["type"].as_str() == Some("blob"))
                .filter_map(|i| Some((i["path"].as_str()?.to_string(), i["size"].as_u64()?)))
                .filter(|(path, _)| path.to_lowercase().ends_with(".nvda-addon"))
                .collect()
        })
        .unwrap_or_default();
    if files.is_empty() {
        return Err("no .nvda-addon file in the repository".into());
    }
    if files.len() > MAX_REPO_FILES {
        return Err(format!("{} .nvda-addon files in the repository, too many to choose from", files.len()));
    }
    let mut read = Vec::new();
    for (path, size) in files {
        if size > MAX_CHECKSUM_BYTES {
            log::line(format!("builder: {repo}: {path} is larger than {MAX_CHECKSUM_BYTES} bytes"));
            continue;
        }
        std::thread::sleep(PAUSE);
        let url = format!("https://raw.githubusercontent.com/{repo}/{head}/{}", encode_path(&path));
        match nvda::checksum_and_manifest(client, &url, MAX_CHECKSUM_BYTES, work) {
            Ok((sha, manifest)) => read.push(RepoFile { path, size, url, sha, manifest }),
            Err(e) => log::line(format!("builder: {repo}: {path}: {}", e.0)),
        }
    }
    let names: std::collections::BTreeSet<String> = read.iter().map(|f| f.manifest.name.to_lowercase()).collect();
    if names.len() > 1 {
        return Err(format!("its .nvda-addon files are different add-ons ({})", names.into_iter().collect::<Vec<_>>().join(", ")));
    }
    read.into_iter()
        .max_by(|a, b| version_key(&a.manifest.version).cmp(&version_key(&b.manifest.version)))
        .ok_or_else(|| "none of its .nvda-addon files is a usable add-on".to_string())
}

/// When the file at `path` last changed, as of commit `head` (GitHub's date form).
fn last_changed(client: &Client, repo: &str, head: &str, path: &str) -> Option<String> {
    let (owner, name) = repo.split_once('/')?;
    let query = format!(
        "query{{repository(owner:{},name:{}){{object(oid:{}){{... on Commit{{history(first:1,path:{}){{nodes{{committedDate}}}}}}}}}}}}",
        json!(owner),
        json!(name),
        json!(head),
        json!(path)
    );
    let text = with_retries(|| client.graphql(&query)).ok()?;
    let reply: Value = serde_json::from_str(&text).ok()?;
    reply["data"]["repository"]["object"]["history"]["nodes"][0]["committedDate"].as_str().map(str::to_string)
}

/// Asks GitHub up to three times, 5 and then 20 seconds apart, when the connection fails or
/// GitHub answers with a server error, so one dropped connection doesn't stop the whole build.
fn with_retries(mut ask: impl FnMut() -> Result<String, blindcraft_native::http::HttpError>) -> Result<String, blindcraft_native::http::HttpError> {
    use blindcraft_native::http::HttpError;
    let mut result = ask();
    for wait in [5, 20] {
        match &result {
            Err(e @ (HttpError::Network(_) | HttpError::Status(500..=599))) => {
                log::line(format!("builder: GitHub: {e}; asking again in {wait} seconds"));
                std::thread::sleep(Duration::from_secs(wait));
                result = ask();
            }
            _ => break,
        }
    }
    result
}

/// A version's numbers in order, for comparing: `1.0-20200212.1-dev` is `[1, 0, 20200212, 1]`.
fn version_key(version: &str) -> Vec<u64> {
    version.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(u64::MAX)).collect()
}

/// A repository path with each part percent-encoded for a URL (`Source/Hear2Read voices.nvda-addon`
/// becomes `Source/Hear2Read%20voices.nvda-addon`).
fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|part| {
            part.bytes()
                .map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_file_versions_and_paths() {
        assert!(version_key("0.4.0") > version_key("0.3.2"));
        assert!(version_key("1.0-20200212.1-dev") > version_key("1.0-20200212-dev"));
        assert!(version_key("26.12.2") > version_key("26.12.1"));
        assert!(version_key("V0.2") > version_key("V0.1"));
        assert_eq!(encode_path("Source/Hear2Read voices.nvda-addon"), "Source/Hear2Read%20voices.nvda-addon");
        assert_eq!(encode_path("googleTranslateEnhanced V0.1.nvda-addon"), "googleTranslateEnhanced%20V0.1.nvda-addon");
        assert_eq!(encode_path("a/é.nvda-addon"), "a/%C3%A9.nvda-addon");
    }

    const AB: &str = "abababababababababababababababababababababababababababababababab";
    const CD: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
    const EF: &str = "efefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef";

    fn graphql_release() -> Value {
        json!({
            "tagName": "v1.2", "name": "Clock 1.2", "description": "Notes", "url": "https://github.com/o/clock/releases/tag/v1.2",
            "publishedAt": "2026-12-01T10:00:00Z", "isPrerelease": false,
            "releaseAssets": {"nodes": [
                {"name": "clock-1.2.nvda-addon", "size": 1234, "downloadUrl": "https://github.com/o/clock/releases/download/v1.2/clock-1.2.nvda-addon", "digest": null},
                {"name": "notes.txt", "size": 5, "downloadUrl": "https://github.com/o/clock/releases/download/v1.2/notes.txt", "digest": format!("sha256:{AB}")}
            ]}
        })
    }

    #[test]
    fn a_graphql_release_reads_as_the_launcher_reads_a_rest_one() {
        let mut reply = release_reply(&graphql_release());
        set_digest(&mut reply, "https://github.com/o/clock/releases/download/v1.2/clock-1.2.nvda-addon", CD);
        let r = release::parse_release(&reply.to_string()).unwrap();
        assert_eq!(r.tag, "v1.2");
        assert_eq!(r.notes, "Notes");
        assert_eq!(r.published_at, "2026-12-01T10:00:00Z");
        assert_eq!(r.assets.len(), 2);
        assert_eq!(r.assets[0].sha256.as_deref(), Some(CD));
        assert_eq!(r.assets[0].size, 1234);
        assert_eq!(r.assets[1].sha256.as_deref(), Some(AB));
    }

    #[test]
    fn keeps_the_last_entry_only_for_the_same_file() {
        let url = "https://api.github.com/repos/o/clock/releases/latest";
        let file = "https://github.com/o/clock/releases/download/v1.2/clock-1.2.nvda-addon";
        let mut reply = release_reply(&graphql_release());
        set_digest(&mut reply, file, CD);
        let mut old = CatalogFile::default();
        old.replies.insert(url.into(), Some(reply.to_string()));
        old.extras.insert("nvda-entry:o/clock".into(), json!({"URL": file, "sha256": CD}).to_string());
        let asset = |size, sha: Option<&str>, at: &str| release::Asset { name: "clock.nvda-addon".into(), size, download_url: at.into(), sha256: sha.map(str::to_string) };

        // No SHA-256 from GitHub: the same address and size keep the worked-out one.
        assert_eq!(unchanged_entry(&old, "o/clock", url, &asset(1234, None, file)).map(|(_, s)| s).as_deref(), Some(CD));
        assert!(unchanged_entry(&old, "o/clock", url, &asset(999, None, file)).is_none());
        // GitHub's SHA-256 decides when there is one.
        assert!(unchanged_entry(&old, "o/clock", url, &asset(1234, Some(CD), file)).is_some());
        assert!(unchanged_entry(&old, "o/clock", url, &asset(1234, Some(EF), file)).is_none());
        // A new release's file is read again.
        assert!(unchanged_entry(&old, "o/clock", url, &asset(1234, Some(CD), "https://github.com/o/clock/releases/download/v1.3/clock-1.3.nvda-addon")).is_none());
        assert!(unchanged_entry(&old, "o/other", url, &asset(1234, Some(CD), file)).is_none());
    }
}
