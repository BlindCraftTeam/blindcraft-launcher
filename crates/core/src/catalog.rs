//! The BlindCraft apps.
//!
//! The live list comes from the repositories under [`GITHUB_OWNER`], plus every repository listed
//! in the launcher repository's `apps.md` ([`APPS_LIST_URL`]). [`builtin`] is the copy used when
//! GitHub can't be reached.

use serde::Deserialize;

/// The GitHub organisation every BlindCraft app lives under.
pub const GITHUB_OWNER: &str = "BlindCraftTeam";
/// The launcher's own repository name (not listed as an app).
pub const LAUNCHER_REPO_NAME: &str = "blindcraft-launcher";
/// The launcher's own `owner/repo`.
pub const LAUNCHER_REPO: &str = "BlindCraftTeam/blindcraft-launcher";
/// The launcher's display name.
pub const LAUNCHER_NAME: &str = "BlindCraft Launcher";
/// The organisation's page on GitHub.
pub const ORG_URL: &str = "https://github.com/BlindCraftTeam";
/// The list of other projects shown in the launcher: `apps.md` in the launcher's repository, one
/// GitHub address per line.
pub const APPS_LIST_URL: &str = "https://raw.githubusercontent.com/BlindCraftTeam/blindcraft-launcher/HEAD/apps.md";
/// The BlindCraft Team's announcements (the bell), in the launcher repository.
pub const ANNOUNCEMENTS_URL: &str = "https://raw.githubusercontent.com/BlindCraftTeam/blindcraft-launcher/HEAD/announcements.json";
/// Everything the launcher shows from GitHub, in one file a GitHub Actions workflow builds
/// (`.github/workflows/catalog.yml`): every launcher reads this one file instead of asking
/// GitHub's API itself.
pub const CATALOG_URL: &str = "https://raw.githubusercontent.com/BlindCraftTeam/blindcraft-launcher/catalog/catalog.json";

/// One BlindCraft app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Lower-case machine name: the repository name lower-cased (`tagcraft`).
    pub id: String,
    /// Display name (`TagCraft`).
    pub name: String,
    /// What it's for, in one line. May be empty when the repository has no description.
    pub description: String,
    /// GitHub `owner/repo` (`BlindCraftTeam/tagcraft`).
    pub repo: String,
    /// Who publishes it: "BlindCraft Team" for the team's own apps, otherwise the repository's
    /// GitHub owner (`storytold`).
    pub publisher: String,
    /// Flatpak application ids it is known to use, current first.
    pub flatpak_ids: Vec<String>,
    /// Its icon (a PNG in its repository), when known.
    pub icon_url: Option<String>,
}

impl App {
    pub fn repo_url(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }

    pub fn releases_url(&self) -> String {
        format!("https://github.com/{}/releases", self.repo)
    }

    /// The `releases/latest` API address.
    pub fn latest_release_api(&self) -> String {
        format!("https://api.github.com/repos/{}/releases/latest", self.repo)
    }

    /// Where the app's README is read from.
    pub fn readme_url(&self) -> String {
        format!("https://raw.githubusercontent.com/{}/HEAD/README.md", self.repo)
    }

    /// Does this Flatpak application id belong to this app? Known ids match exactly; any other id
    /// matches when its last part is the app's name (`io.github.Someone.TagCraft`).
    pub fn owns_flatpak_id(&self, flatpak_id: &str) -> bool {
        if self.flatpak_ids.iter().any(|known| known.eq_ignore_ascii_case(flatpak_id)) {
            return true;
        }
        flatpak_id
            .rsplit('.')
            .next()
            .is_some_and(|last| last.eq_ignore_ascii_case(&self.id))
    }
}

/// What is known about the official apps beyond their repository: display name, a description
/// for repositories that have none, and Flatpak ids.
struct Known {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    flatpak_ids: &'static [&'static str],
    /// The icon's path in the repository.
    icon: Option<&'static str>,
}

const KNOWN: &[Known] = &[
    Known {
        id: "scancraft",
        name: "ScanCraft",
        description: "Scan printed pages, recognize the text and read it aloud",
        flatpak_ids: &["io.github.blindcraftdev.ScanCraft"],
        icon: Some("flatpak/icons/128.png"),
    },
    Known {
        id: "tagcraft",
        name: "TagCraft",
        description: "PDF accessibility editor: tag tree, properties, checker and repair tools",
        flatpak_ids: &["io.github.BlindCraftTeam.TagCraft"],
        icon: Some("packaging/icons/tagcraft-128.png"),
    },
    Known {
        id: "braillecraft",
        name: "BrailleCraft",
        description: "Braille translation and embossing for Windows, Linux, Mac and the web",
        flatpak_ids: &[],
        icon: Some("packaging/icons/braillecraft.iconset/icon_128x128@2x.png"),
    },
];

/// The built-in list: the apps known when this launcher was built.
pub fn builtin() -> Vec<App> {
    let repo_names = [("scancraft", "ScanCraft"), ("tagcraft", "tagcraft"), ("braillecraft", "braillecraft")];
    repo_names
        .iter()
        .map(|(id, repo)| app_from_repo(GITHUB_OWNER, repo, None, KNOWN.iter().find(|k| k.id == *id)))
        .collect()
}

#[derive(Deserialize)]
struct RepoJson {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    fork: bool,
    #[serde(default)]
    private: bool,
}

/// Errors reading GitHub's reply.
#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GitHub's reply could not be read: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

/// The apps in a `GET /orgs/{org}/repos` reply: every public repository that isn't archived, a
/// fork, the launcher itself or a `.github` profile repository. Sorted by name.
pub fn from_org_repos(json: &str) -> Result<Vec<App>, ParseError> {
    let repos: Vec<RepoJson> = serde_json::from_str(json).map_err(|e| ParseError(e.to_string()))?;
    let mut apps: Vec<App> = repos
        .into_iter()
        .filter(|r| !r.archived && !r.fork && !r.private)
        .filter(|r| !r.name.eq_ignore_ascii_case(LAUNCHER_REPO_NAME) && !r.name.starts_with('.'))
        .map(|r| {
            let id = r.name.to_ascii_lowercase();
            app_from_repo(GITHUB_OWNER, &r.name, r.description.as_deref(), KNOWN.iter().find(|k| k.id == id))
        })
        .collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(apps)
}

/// A project listed in `apps.md`: its repository (`owner/repo`) and, when the line gives one, the
/// name to show for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRepo {
    pub repo: String,
    pub name: Option<String>,
}

/// The projects in `apps.md`, in order, each once. A project is a line that starts with its GitHub
/// address (`https://github.com/owner/repo`, with or without `https://` or `www.`, in `<…>` or
/// after a list mark), or a Markdown link to it whose text is the name to show:
/// `[ONLYOFFICE Desktop Editors](https://github.com/ONLYOFFICE/DesktopEditors)`. Other lines,
/// headings and notes with an address inside a sentence, are skipped.
pub fn parse_apps_list(text: &str) -> Vec<ListedRepo> {
    let mut out: Vec<ListedRepo> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).or_else(|| line.strip_prefix("+ ")).unwrap_or(line).trim_start();
        // `[Name](address)`: the name, and the address inside the brackets.
        let (name, line) = match line.strip_prefix('[').and_then(|rest| rest.split_once("](")) {
            Some((name, rest)) => {
                let name = name.trim();
                (Some(name).filter(|n| !n.is_empty()).map(str::to_string), rest.split(')').next().unwrap_or("").trim())
            }
            None => (None, line),
        };
        let line = line.strip_prefix('<').unwrap_or(line);
        let line = line.strip_prefix("https://").or_else(|| line.strip_prefix("http://")).unwrap_or(line);
        let line = line.strip_prefix("www.").unwrap_or(line);
        let Some(path) = line.strip_prefix("github.com/") else { continue };
        let mut parts = path.split(|c: char| c == '/' || c.is_whitespace() || matches!(c, '>' | '#' | '?'));
        let (Some(owner), Some(repo)) = (parts.next(), parts.next()) else { continue };
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !valid(owner) || !valid(repo) {
            continue;
        }
        let full = format!("{owner}/{repo}");
        if !out.iter().any(|r| r.repo.eq_ignore_ascii_case(&full)) {
            out.push(ListedRepo { repo: full, name });
        }
    }
    out
}

#[derive(Deserialize)]
struct RepoInfoJson {
    full_name: String,
    #[serde(default)]
    description: Option<String>,
}

/// An app listed in `apps.md`: from GitHub's `GET /repos/{owner}/{repo}` reply when there is one,
/// or from the address alone (`owner/repo`) when GitHub couldn't be asked.
/// `shown_name`, when given, is shown instead of the name made from the repository's name.
pub fn listed_app(repo: &str, shown_name: Option<&str>, info_json: Option<&str>) -> Result<App, ParseError> {
    let (full, description) = match info_json {
        Some(json) => {
            let info: RepoInfoJson = serde_json::from_str(json).map_err(|e| ParseError(e.to_string()))?;
            (info.full_name, info.description)
        }
        None => (repo.to_string(), None),
    };
    let (owner, repo_name) = full.split_once('/').ok_or_else(|| ParseError(format!("{full} is not owner/repo")))?;
    let known = KNOWN.iter().find(|k| owner.eq_ignore_ascii_case(GITHUB_OWNER) && k.id == repo_name.to_ascii_lowercase());
    let mut app = app_from_repo(owner, repo_name, description.as_deref(), known);
    if let Some(shown) = shown_name.map(str::trim).filter(|n| !n.is_empty()) {
        app.name = shown.to_string();
    }
    Ok(app)
}

/// Adds `extra` apps to `apps`: an app whose repository is already in the list is left out, and
/// one whose id is taken by another repository gets `owner-repo` as its id.
pub fn merge(apps: &mut Vec<App>, extra: Vec<App>) {
    for mut app in extra {
        if apps.iter().any(|a| a.repo.eq_ignore_ascii_case(&app.repo)) {
            continue;
        }
        if apps.iter().any(|a| a.id == app.id) {
            app.id = app.repo.replace('/', "-").to_ascii_lowercase();
        }
        apps.push(app);
    }
}

fn app_from_repo(owner: &str, repo_name: &str, description: Option<&str>, known: Option<&Known>) -> App {
    let id = repo_name.to_ascii_lowercase();
    let description = description
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .or_else(|| known.map(|k| k.description.to_string()))
        .unwrap_or_default();
    App {
        name: known.map_or_else(|| display_name(repo_name), |k| k.name.to_string()),
        description,
        repo: format!("{owner}/{repo_name}"),
        publisher: if owner.eq_ignore_ascii_case(GITHUB_OWNER) { "BlindCraft Team".to_string() } else { owner.to_string() },
        flatpak_ids: known.map_or_else(Vec::new, |k| k.flatpak_ids.iter().map(|s| s.to_string()).collect()),
        // A known app's own icon; otherwise its GitHub owner's picture, as GitHub shows beside it.
        icon_url: Some(known.and_then(|k| k.icon).map_or_else(
            || format!("https://github.com/{owner}.png?size=256"),
            |path| format!("https://raw.githubusercontent.com/{owner}/{repo_name}/HEAD/{path}"),
        )),
        id,
    }
}

/// A display name for a repository the launcher doesn't know yet: `notecraft` → `NoteCraft`,
/// `braille-tools` → `Braille Tools`, `ScanCraft` stays `ScanCraft`.
pub fn display_name(repo_name: &str) -> String {
    let words: Vec<String> = repo_name
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut out = String::new();
            let lower = w.to_ascii_lowercase();
            let (stem, craft) = match lower.strip_suffix("craft") {
                Some(stem) if !stem.is_empty() && w.chars().all(|c| !c.is_ascii_uppercase()) => (stem.to_string(), true),
                _ => (w.to_string(), false),
            };
            let mut chars = stem.chars();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
                out.push_str(chars.as_str());
            }
            if craft {
                out.push_str("Craft");
            }
            out
        })
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names() {
        assert_eq!(display_name("notecraft"), "NoteCraft");
        assert_eq!(display_name("ScanCraft"), "ScanCraft");
        assert_eq!(display_name("braille-tools"), "Braille Tools");
        assert_eq!(display_name("craft"), "Craft");
    }

    #[test]
    fn builtin_has_the_three_apps() {
        let apps = builtin();
        let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["ScanCraft", "TagCraft", "BrailleCraft"]);
        assert_eq!(apps[0].repo, "BlindCraftTeam/ScanCraft");
        assert_eq!(apps[1].id, "tagcraft");
        assert!(!apps[0].description.is_empty());
    }

    #[test]
    fn apps_list() {
        // The file's own explanation, with its example address, adds no project.
        let listed = parse_apps_list(include_str!("../../../apps.md"));
        assert!(!listed.iter().any(|r| r.repo == "owner/repo"));

        let text = "# Projects\nhttps://github.com/storytold/craft-launcher\n- github.com/Some-One/my_tool.git\n* <https://www.github.com/a/b/releases>\n  https://github.com/STORYTOLD/craft-launcher/\nhttps://example.com/x/y\nhttps://github.com/onlyowner\nSee https://github.com/c/d for more.\n";
        let repos: Vec<_> = parse_apps_list(text).into_iter().map(|r| r.repo).collect();
        assert_eq!(repos, ["storytold/craft-launcher", "Some-One/my_tool", "a/b"]);
    }

    #[test]
    fn apps_list_names() {
        // The named line comes first and wins; the plain repeat after it (for older launchers) is skipped.
        let text = "[ONLYOFFICE Desktop Editors](https://github.com/ONLYOFFICE/DesktopEditors)\nhttps://github.com/ONLYOFFICE/DesktopEditors\n- [ NVDA ](github.com/nvaccess/nvda)\n[](https://github.com/a/b)\nhttps://github.com/c/d\nSee [this](https://github.com/e/f) too.\n";
        let listed = parse_apps_list(text);
        let got: Vec<_> = listed.iter().map(|r| (r.repo.as_str(), r.name.as_deref())).collect();
        assert_eq!(
            got,
            [("ONLYOFFICE/DesktopEditors", Some("ONLYOFFICE Desktop Editors")), ("nvaccess/nvda", Some("NVDA")), ("a/b", None), ("c/d", None)]
        );
        let app = listed_app("ONLYOFFICE/DesktopEditors", Some("ONLYOFFICE Desktop Editors"), None).unwrap();
        assert_eq!(app.name, "ONLYOFFICE Desktop Editors");
        assert_eq!(app.id, "desktopeditors");
        assert_eq!(app.publisher, "ONLYOFFICE");
    }

    #[test]
    fn listed_apps_merge() {
        let mut apps = builtin();
        let info = r#"{"full_name":"someone/ScanCraft","description":" A scanner "}"#;
        let extra = vec![
            listed_app("someone/scancraft", None, Some(info)).unwrap(),
            listed_app("BlindCraftTeam/tagcraft", None, None).unwrap(),
            listed_app("storytold/craft-launcher", None, None).unwrap(),
        ];
        assert_eq!(extra[0].description, "A scanner");
        assert_eq!(extra[2].name, "Craft Launcher");
        merge(&mut apps, extra);
        let repos: Vec<_> = apps.iter().map(|a| (a.id.as_str(), a.repo.as_str())).collect();
        assert_eq!(
            repos,
            [
                ("scancraft", "BlindCraftTeam/ScanCraft"),
                ("tagcraft", "BlindCraftTeam/tagcraft"),
                ("braillecraft", "BlindCraftTeam/braillecraft"),
                ("someone-scancraft", "someone/ScanCraft"),
                ("craft-launcher", "storytold/craft-launcher"),
            ]
        );
        assert_eq!(apps[3].icon_url.as_deref(), Some("https://github.com/someone.png?size=256"));
        assert_eq!(
            apps[2].icon_url.as_deref(),
            Some("https://raw.githubusercontent.com/BlindCraftTeam/braillecraft/HEAD/packaging/icons/braillecraft.iconset/icon_128x128@2x.png")
        );
        assert_eq!(apps[0].publisher, "BlindCraft Team");
        assert_eq!(apps[3].publisher, "someone");
        assert_eq!(apps[4].publisher, "storytold");
    }

    #[test]
    fn flatpak_ids() {
        let tag = builtin().remove(1);
        assert!(tag.owns_flatpak_id("io.github.BlindCraftTeam.TagCraft"));
        assert!(tag.owns_flatpak_id("org.example.tagcraft"));
        assert!(!tag.owns_flatpak_id("io.github.BlindCraftTeam.ScanCraft"));
    }
}
