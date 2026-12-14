//! Announcements from the BlindCraft Team (the bell): `announcements.json` in the launcher's own
//! repository. A missing file means there are none.

use serde::Deserialize;

use blindcraft_native::http::Client;

pub const URL: &str = "https://raw.githubusercontent.com/BlindCraftTeam/blindcraft-launcher/HEAD/announcements.json";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Announcement {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// `2026-12-13`.
    #[serde(default)]
    pub date: String,
    /// A page with more.
    #[serde(default)]
    pub url: Option<String>,
}

/// The current announcements, newest first. Empty when there are none or GitHub can't be asked.
pub fn fetch(client: &Client) -> Vec<Announcement> {
    match client.get_api(URL) {
        Ok(reply) => {
            let mut list: Vec<Announcement> = serde_json::from_str(&reply.body).unwrap_or_default();
            list.sort_by(|a, b| b.date.cmp(&a.date));
            list
        }
        Err(_) => Vec::new(),
    }
}

impl crate::app::LauncherApp {
    /// Announcements not read and not dismissed.
    pub(crate) fn unread_announcements(&self) -> usize {
        self.announcements
            .iter()
            .filter(|a| !self.settings.read_announcements.contains(&a.id) && !self.settings.dismissed_announcements.contains(&a.id))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_file() {
        let list: Vec<Announcement> =
            serde_json::from_str(r#"[{"id":"a","title":"TagCraft 0.2","date":"2026-12-01"},{"id":"b","title":"Hi","body":"x","url":"https://x"}]"#).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].url.as_deref(), Some("https://x"));
    }
}
