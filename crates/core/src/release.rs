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
