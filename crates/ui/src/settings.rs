//! The launcher's settings, kept in `settings.json` in its data folder.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// How the apps are shown: cards of three sizes, or a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    Small,
    #[default]
    Medium,
    Large,
    Table,
}

impl View {
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::Table];

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Small cards",
            Self::Medium => "Medium cards",
            Self::Large => "Large cards",
            Self::Table => "Table",
        }
    }
}

/// The order of the apps (pinned apps always come first, in their own order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    NameAsc,
    NameDesc,
    RecentlyUpdated,
    FrequentlyUsed,
    Installed,
    NotInstalled,
    Custom,
}

impl Sort {
    pub const ALL: [Self; 7] =
        [Self::NameAsc, Self::NameDesc, Self::RecentlyUpdated, Self::FrequentlyUsed, Self::Installed, Self::NotInstalled, Self::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "Name (A–Z)",
            Self::NameDesc => "Name (Z–A)",
            Self::RecentlyUpdated => "Recently updated",
            Self::FrequentlyUsed => "Frequently used",
            Self::Installed => "Installed first",
            Self::NotInstalled => "Not installed first",
            Self::Custom => "Custom order",
        }
    }
}

/// Which releases an app follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    /// Full releases only.
    #[default]
    Stable,
    /// Pre-releases too, installed over the stable copy.
    Beta,
}

impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Beta => "Beta",
        }
    }
}

/// Light, dark, or the system's choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Follow the system",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// How much room controls get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
}

/// How often the launcher checks GitHub on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckEvery {
    Hour,
    #[default]
    SixHours,
    Day,
    Week,
    /// Only when asked.
    Never,
}

impl CheckEvery {
    pub const ALL: [Self; 5] = [Self::Hour, Self::SixHours, Self::Day, Self::Week, Self::Never];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hour => "Every hour",
            Self::SixHours => "Every 6 hours",
            Self::Day => "Once a day",
            Self::Week => "Once a week",
            Self::Never => "Only when I ask",
        }
    }

    pub fn seconds(self) -> Option<i64> {
        match self {
            Self::Hour => Some(3600),
            Self::SixHours => Some(6 * 3600),
            Self::Day => Some(24 * 3600),
            Self::Week => Some(7 * 24 * 3600),
            Self::Never => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // ---- the catalog ----
    pub view: View,
    pub sort: Sort,
    /// Pinned apps, in the user's order; shown first.
    pub pinned: Vec<String>,
    /// Hidden apps; shown only with the Hidden Apps toggle.
    pub hidden: BTreeSet<String>,
    /// While true the catalog shows only the hidden apps.
    pub showing_hidden: bool,
    /// The user's own order for the Custom sort.
    pub custom_order: Vec<String>,
    /// How many times each app was opened from the launcher (for Frequently used).
    pub launches: BTreeMap<String, u32>,

    // ---- general ----
    pub keep_in_tray: bool,
    pub start_at_login: bool,

    // ---- updates ----
    pub check_every: CheckEvery,
    pub auto_install: bool,
    pub notify: bool,
    /// Downloads that run at once; 0 = no limit.
    pub simultaneous_downloads: u8,
    pub channel: Channel,
    /// Per-app channel, where it differs from `channel`.
    pub app_channels: BTreeMap<String, Channel>,
    /// Nightly builds: pre-releases installed beside the stable copy, with their own settings.
    pub nightly: bool,
    /// Apps held at one version (the tag), not updated past it.
    pub pinned_versions: BTreeMap<String, String>,
    /// Extra arguments each time an app is opened.
    pub launch_options: BTreeMap<String, String>,
    /// When the last check finished (Unix seconds).
    pub last_check: Option<i64>,

    // ---- appearance ----
    pub mode: Mode,
    pub density: Density,
    /// Text and control size, 1.0 = normal.
    pub zoom: f32,
    pub show_icons: bool,

    // ---- storage and network ----
    /// Where new installs go (Linux tar.gz/AppImage, Windows zip); `None` for the default.
    pub install_folder: Option<String>,
    /// An HTTP(S) proxy for every request; `None` for the system's.
    pub proxy: Option<String>,

    // ---- announcements ----
    pub read_announcements: BTreeSet<String>,
    pub dismissed_announcements: BTreeSet<String>,

    // ---- fonts ----
    /// Font families marked as favourites on the Fonts page.
    pub font_favourites: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            view: View::default(),
            sort: Sort::default(),
            pinned: Vec::new(),
            hidden: BTreeSet::new(),
            showing_hidden: false,
            custom_order: Vec::new(),
            launches: BTreeMap::new(),
            keep_in_tray: false,
            start_at_login: false,
            check_every: CheckEvery::default(),
            auto_install: false,
            notify: true,
            simultaneous_downloads: 2,
            channel: Channel::Stable,
            app_channels: BTreeMap::new(),
            nightly: false,
            pinned_versions: BTreeMap::new(),
            launch_options: BTreeMap::new(),
            last_check: None,
            mode: Mode::System,
            density: Density::Comfortable,
            zoom: 1.0,
            show_icons: true,
            install_folder: None,
            proxy: None,
            read_announcements: BTreeSet::new(),
            dismissed_announcements: BTreeSet::new(),
            font_favourites: BTreeSet::new(),
        }
    }
}

pub const MIN_ZOOM: f32 = 0.75;
pub const MAX_ZOOM: f32 = 3.0;

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(blindcraft_native::paths::settings_file())
            .ok()
            .and_then(|t| serde_json::from_str::<Self>(&t).ok())
            .map(|mut s| {
                s.zoom = s.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let _ = blindcraft_native::util::write_atomic(&blindcraft_native::paths::settings_file(), &text);
        }
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.pinned.iter().any(|p| p == id)
    }

    pub fn pin(&mut self, id: &str) {
        if !self.is_pinned(id) {
            self.pinned.push(id.to_string());
        }
        self.hidden.remove(id);
    }

    pub fn unpin(&mut self, id: &str) {
        self.pinned.retain(|p| p != id);
    }

    /// Moves a pinned app one place up (-1) or down (+1).
    pub fn move_pinned(&mut self, id: &str, by: i32) {
        let Some(i) = self.pinned.iter().position(|p| p == id) else { return };
        let j = i as i32 + by;
        if j >= 0 && (j as usize) < self.pinned.len() {
            self.pinned.swap(i, j as usize);
        }
    }

    /// Moves an app one place in the custom order, starting the order from `current` when the app
    /// isn't in it yet.
    pub fn move_custom(&mut self, current: &[String], id: &str, by: i32) {
        for c in current {
            if !self.custom_order.contains(c) {
                self.custom_order.push(c.clone());
            }
        }
        let Some(i) = self.custom_order.iter().position(|p| p == id) else { return };
        let j = i as i32 + by;
        if j >= 0 && (j as usize) < self.custom_order.len() {
            self.custom_order.swap(i, j as usize);
        }
    }

    pub fn hide(&mut self, id: &str) {
        self.hidden.insert(id.to_string());
        self.unpin(id);
    }

    pub fn unhide(&mut self, id: &str) {
        self.hidden.remove(id);
        if self.hidden.is_empty() {
            self.showing_hidden = false;
        }
    }

    pub fn channel_of(&self, id: &str) -> Channel {
        self.app_channels.get(id).copied().unwrap_or(self.channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_and_moves() {
        let mut s = Settings::default();
        s.pin("a");
        s.pin("b");
        s.pin("c");
        s.move_pinned("c", -1);
        assert_eq!(s.pinned, ["a", "c", "b"]);
        s.move_pinned("a", -1);
        assert_eq!(s.pinned, ["a", "c", "b"]);
        s.hide("c");
        assert_eq!(s.pinned, ["a", "b"]);
        assert!(s.hidden.contains("c"));
        s.showing_hidden = true;
        s.unhide("c");
        assert!(!s.showing_hidden);
    }

    #[test]
    fn custom_order_starts_from_what_is_shown() {
        let mut s = Settings::default();
        let shown = vec!["x".to_string(), "y".to_string(), "z".to_string()];
        s.move_custom(&shown, "z", -1);
        assert_eq!(s.custom_order, ["x", "z", "y"]);
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"zoom":1.5,"keep_in_tray":true,"notify":false}"#).unwrap();
        assert_eq!(s.zoom, 1.5);
        assert!(s.keep_in_tray);
        assert_eq!(s.view, View::Medium);
    }
}
