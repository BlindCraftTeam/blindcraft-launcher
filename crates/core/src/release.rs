//! A GitHub release and its files.

use serde::Deserialize;

use crate::catalog::ParseError;
use crate::version::Version;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The tag as written (`v0.1.0`).
    pub tag: String,
    /// The tag read as a version, when it is one.
    pub version: Option<Version>,
    /// The release's title (falls back to the tag).
    pub name: String,
    /// Release notes as published (Markdown).
    pub notes: String,
    /// The release's page on GitHub.
    pub page_url: String,
    /// When it was published, as GitHub writes it (`2026-11-28T17:40:05Z`).
    pub published_at: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

impl Release {
    /// The version to show: the parsed version, or the tag as written.
    pub fn version_text(&self) -> String {
        self.version.as_ref().map_or_else(|| self.tag.clone(), Version::to_string)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    /// File name (`TagCraft-0.1.0.flatpak`).
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Where to download it.
    pub download_url: String,
    /// The file's SHA-256 as lower-case hex, from GitHub's `digest` field, when GitHub has one.
    pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Deserialize)]
struct AssetJson {
    name: String,
    #[serde(default)]
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

/// Reads one release (`GET /repos/{owner}/{repo}/releases/latest`). A draft is refused.
pub fn parse_release(json: &str) -> Result<Release, ParseError> {
    let raw: ReleaseJson = serde_json::from_str(json).map_err(|e| ParseError(e.to_string()))?;
    if raw.draft {
        return Err(ParseError("the release is a draft".into()));
    }
    Ok(from_raw(raw))
}

/// Reads a list of releases (`GET /repos/{owner}/{repo}/releases`), drafts left out.
pub fn parse_releases(json: &str) -> Result<Vec<Release>, ParseError> {
    let raw: Vec<ReleaseJson> = serde_json::from_str(json).map_err(|e| ParseError(e.to_string()))?;
    Ok(raw.into_iter().filter(|r| !r.draft).map(from_raw).collect())
}

fn from_raw(raw: ReleaseJson) -> Release {
    let assets = raw
        .assets
        .into_iter()
        .filter(|a| a.state.as_deref().is_none_or(|s| s == "uploaded"))
        .map(|a| Asset {
            sha256: a.digest.as_deref().and_then(sha256_from_digest),
            name: a.name,
            size: a.size,
            download_url: a.browser_download_url,
        })
        .collect();
    let name = raw.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| raw.tag_name.clone());
    Release {
        version: Version::parse(&raw.tag_name),
        tag: raw.tag_name,
        name,
        notes: raw.body.unwrap_or_default(),
        page_url: raw.html_url,
        published_at: raw.published_at.unwrap_or_default(),
        prerelease: raw.prerelease,
        assets,
    }
}

/// The tag github.com's `https://github.com/{repo}/releases/latest` points at: its `Location`
/// is `https://github.com/{repo}/releases/tag/{tag}`. `None` for anywhere else (a sign-in page
/// of a captive portal, a filtering proxy's notice, the release list of a repo with no release).
pub fn tag_from_redirect(location: &str, repo: &str) -> Option<String> {
    let prefix = format!("https://github.com/{repo}/releases/tag/");
    let tag = location.strip_prefix(&prefix).or_else(|| {
        // github.com may send the owner's or repo's name in another case.
        let lower = location.to_ascii_lowercase();
        lower.starts_with(&prefix.to_ascii_lowercase()).then(|| &location[prefix.len()..])
    })?;
    let tag = tag.split(['?', '#']).next()?.trim_end_matches('/');
    let tag = percent_decode(tag);
    (!tag.is_empty() && !tag.contains('/')).then_some(tag)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The lines of a `SHA256SUMS.txt` (`<64 hex>  <file name>`, the name optionally after `*`), as
/// (file name, hex lower-cased). Lines that aren't that are left out.
pub fn parse_sha256sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (hex, name) = line.trim().split_once(char::is_whitespace)?;
            let name = name.trim().trim_start_matches('*').trim();
            let ok = hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) && !name.is_empty() && !name.contains('/');
            ok.then(|| (name.to_string(), hex.to_ascii_lowercase()))
        })
        .collect()
}

/// A release read from github.com's pages instead of the API: its tag, and the files its
/// `SHA256SUMS.txt` lists, each with its checksum (sizes aren't known this way). With no sums,
/// it has no files: the version is shown, and the download is left to its release page.
pub fn release_from_pages(repo: &str, tag: &str, sums: &[(String, String)]) -> Release {
    let encoded = tag.replace('%', "%25").replace('#', "%23").replace('?', "%3F").replace(' ', "%20");
    let assets = sums
        .iter()
        .map(|(name, hex)| Asset {
            name: name.clone(),
            size: 0,
            download_url: format!("https://github.com/{repo}/releases/download/{encoded}/{}", name.replace(' ', "%20")),
            sha256: Some(hex.clone()),
        })
        .collect();
    Release {
        version: Version::parse(tag),
        tag: tag.to_string(),
        name: tag.to_string(),
        notes: String::new(),
        page_url: format!("https://github.com/{repo}/releases/tag/{encoded}"),
        published_at: String::new(),
        prerelease: false,
        assets,
    }
}

/// `sha256:<64 hex>` → the hex, lower-cased. Anything else (another algorithm, bad length) → None.
fn sha256_from_digest(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

/// Bytes as a readable size: `24.7 MB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64;
    let mut unit = "";
    for u in UNITS {
        value /= 1000.0;
        unit = u;
        if value < 1000.0 {
            break;
        }
    }
    format!("{value:.1} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_release_redirect_names_the_tag() {
        let repo = "BlindCraftTeam/ScanCraft";
        assert_eq!(tag_from_redirect("https://github.com/BlindCraftTeam/ScanCraft/releases/tag/v0.1.0", repo).as_deref(), Some("v0.1.0"));
        assert_eq!(tag_from_redirect("https://github.com/blindcraftteam/scancraft/releases/tag/v0.2.0", repo).as_deref(), Some("v0.2.0"));
        assert_eq!(tag_from_redirect("https://github.com/nvaccess/nvda/releases/tag/release-2026.3.2", "nvaccess/nvda").as_deref(), Some("release-2026.3.2"));
        assert_eq!(tag_from_redirect("https://github.com/BlindCraftTeam/ScanCraft/releases", repo), None, "no release yet");
        assert_eq!(tag_from_redirect("https://portal.example/login", repo), None);
    }

    #[test]
    fn sums_become_files_with_checksums() {
        let hex = "ab".repeat(32);
        let text = format!("{hex}  scancraft-0.1.0-linux-x86_64.tar.gz\n{hex} *ScanCraft Setup.exe\nnot a line\n{}  short\n", "ab".repeat(10));
        let sums = parse_sha256sums(&text);
        assert_eq!(sums.len(), 2);
        let r = release_from_pages("BlindCraftTeam/ScanCraft", "v0.1.0", &sums);
        assert_eq!(r.version_text(), "0.1.0");
        assert_eq!(r.assets[0].download_url, "https://github.com/BlindCraftTeam/ScanCraft/releases/download/v0.1.0/scancraft-0.1.0-linux-x86_64.tar.gz");
        assert_eq!(r.assets[1].download_url, "https://github.com/BlindCraftTeam/ScanCraft/releases/download/v0.1.0/ScanCraft%20Setup.exe");
        assert_eq!(r.assets[0].sha256.as_deref(), Some(hex.as_str()));
        assert!(release_from_pages("a/b", "v1", &[]).assets.is_empty());
    }

    #[test]
    fn digests() {
        let hex = "40a5fd4cf05da44ebe29595fb90d6772e06460cd9505a0ac378b69ca70e7f0d7";
        assert_eq!(sha256_from_digest(&format!("sha256:{hex}")).as_deref(), Some(hex));
        assert_eq!(sha256_from_digest(&format!("sha256:{}", hex.to_uppercase())).as_deref(), Some(hex));
        assert_eq!(sha256_from_digest("sha512:abcd"), None);
        assert_eq!(sha256_from_digest("sha256:abcd"), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(999), "999 bytes");
        assert_eq!(human_size(24_669_745), "24.7 MB");
        assert_eq!(human_size(1_500_000_000), "1.5 GB");
    }
}
