//! `nvda.md` in the launcher repository ([`NVDA_LIST_URL`]): the add-ons in the NVDA Add-on Store
//! sorted into categories for the launcher's NVDA page. [`builtin`] is the copy used when the file
//! can't be read.
//!
//! Each category is a `## ` heading, then a line that says what is in it. Under it, each add-on
//! from the store is a line `` - `addonId` Name ``, and each add-on that isn't in the store is a
//! line with its GitHub repository, as in `apps.md`: `https://github.com/owner/repo`, or
//! `[Name](https://github.com/owner/repo)` to show it under that name. Other lines are skipped.

use crate::catalog::{self, ListedRepo};

/// The category list, read when the NVDA page opens.
pub const NVDA_LIST_URL: &str = "https://raw.githubusercontent.com/BlindCraftTeam/blindcraft-launcher/HEAD/nvda.md";

/// The copy of `nvda.md` built into the launcher.
pub fn builtin() -> &'static str {
    include_str!("../../../nvda.md")
}

/// One category of add-ons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    /// The line under the heading that says what is in it.
    pub description: String,
    /// The store add-ons' IDs (`addonId` in the store), in the file's order.
    pub ids: Vec<String>,
    /// The add-ons from GitHub repositories, in the file's order.
    pub repos: Vec<ListedRepo>,
}

/// The categories in `nvda.md`, in order. Lines before the first heading are skipped.
pub fn parse(text: &str) -> Vec<Category> {
    let mut out: Vec<Category> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("## ") {
            out.push(Category { name: name.trim().to_string(), ..Category::default() });
            continue;
        }
        let Some(category) = out.last_mut() else { continue };
        if let Some(rest) = line.strip_prefix("- `").or_else(|| line.strip_prefix("* `")) {
            if let Some((id, _)) = rest.split_once('`')
                && !id.trim().is_empty()
            {
                category.ids.push(id.trim().to_string());
            }
        } else if let Some(repo) = catalog::parse_apps_list(line).pop() {
            if !category.repos.iter().any(|r| r.repo.eq_ignore_ascii_case(&repo.repo)) {
                category.repos.push(repo);
            }
        } else if !line.is_empty() && !line.starts_with('#') && category.description.is_empty() && category.ids.is_empty() && category.repos.is_empty() {
            category.description = line.to_string();
        }
    }
    out
}

/// The name of the category that lists the GitHub repository `repo` (`owner/repo`).
pub fn category_of_repo<'a>(categories: &'a [Category], repo: &str) -> Option<&'a str> {
    categories.iter().find(|c| c.repos.iter().any(|r| r.repo.eq_ignore_ascii_case(repo))).map(|c| c.name.as_str())
}

/// The name of the category that lists `id` (compared ignoring case, as NVDA compares add-on IDs).
pub fn category_of<'a>(categories: &'a [Category], id: &str) -> Option<&'a str> {
    categories.iter().find(|c| c.ids.iter().any(|i| i.eq_ignore_ascii_case(id))).map(|c| c.name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_categories() {
        let text = "# Title\n\n- `ignored` Before any heading\n\n## Braille\n\nBraille displays.\n\n- `dotPad` Dot Pad\n- `BrailleExtender` Braille Extender\nA note after the list.\n\n## Games\n\n* `chessStudy` Chess Study\n- `` Empty\n- [Audio Game Hub](https://github.com/someone/agh-nvda)\nhttps://github.com/other/addon\n- https://github.com/other/addon\nSee https://github.com/a/b in a sentence.\n";
        let cats = parse(text);
        assert_eq!(cats.len(), 2);
        assert_eq!(cats[0], Category { name: "Braille".into(), description: "Braille displays.".into(), ids: vec!["dotPad".into(), "BrailleExtender".into()], repos: vec![] });
        assert_eq!(cats[1].ids, ["chessStudy"]);
        assert_eq!(
            cats[1].repos,
            [ListedRepo { repo: "someone/agh-nvda".into(), name: Some("Audio Game Hub".into()) }, ListedRepo { repo: "other/addon".into(), name: None }]
        );
        assert_eq!(category_of_repo(&cats, "Other/Addon"), Some("Games"));
        assert_eq!(category_of(&cats, "dotpad"), Some("Braille"));
        assert_eq!(category_of(&cats, "ignored"), None);
    }

    #[test]
    fn builtin_list_sorts_every_add_on_once() {
        let cats = parse(builtin());
        assert!(cats.len() >= 20);
        let mut ids: Vec<String> = cats.iter().flat_map(|c| c.ids.iter().map(|i| i.to_lowercase())).collect();
        let total = ids.len();
        assert!(total >= 500, "{total} add-ons");
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), total, "an add-on is in two categories");
        assert!(cats.iter().all(|c| !c.description.is_empty()));
    }
}
