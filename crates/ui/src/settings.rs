//! The launcher's settings, kept in `settings.json` in its data folder.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// How the apps are shown: a list (as NVDA's Elements List), cards of three sizes, or a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    Small,
    #[default]
    Medium,
    Large,
    Table,
    List,
}

impl View {
    pub const ALL: [Self; 5] = [Self::List, Self::Table, Self::Small, Self::Medium, Self::Large];

    /// Whether this is one of the card sizes.
    pub fn is_cards(self) -> bool {
        matches!(self, Self::Small | Self::Medium | Self::Large)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Small cards",
            Self::Medium => "Medium cards",
            Self::Large => "Large cards",
            Self::Table => "Table",
            Self::List => "List",
        }
    }
}

/// How the Fonts and NVDA add-ons pages show their items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageView {
    #[default]
    List,
    Table,
    Cards,
}

impl PageView {
    pub const ALL: [Self; 3] = [Self::List, Self::Table, Self::Cards];

    pub fn label(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Table => "Table",
            Self::Cards => "Cards",
        }
    }

    /// The View button's icon.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Table => "table",
            Self::Cards => "layout-grid",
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

/// The font for the launcher's text: its own (Figtree) or the system's interface font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontChoice {
    #[default]
    Launcher,
    System,
}

/// How much room controls get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
}

impl Density {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Comfortable => "Comfortable",
        }
    }
}

/// How the BLINDCRAFT logo is drawn in the header: ArtCraft Launcher's six logo styles, with our
/// "B" where ArtCraft has its "A".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogoStyle {
    /// The wordmark in one ink.
    Wordmark,
    /// The whole wordmark in the accent.
    AccentWordmark,
    /// The "B" alone, in ink.
    Mark,
    /// The "B" alone, in the accent.
    AccentMark,
    /// The "B" cut out of an accent tile.
    Tile,
    /// The wordmark with the "B" in the accent. The default, and what an unknown style reads as.
    #[default]
    #[serde(other)]
    AccentB,
}

impl LogoStyle {
    pub const ALL: [Self; 6] = [Self::AccentB, Self::Wordmark, Self::AccentWordmark, Self::Mark, Self::AccentMark, Self::Tile];

    pub fn label(self) -> &'static str {
        match self {
            Self::AccentB => "Wordmark, accent B",
            Self::Wordmark => "Wordmark",
            Self::AccentWordmark => "Accent wordmark",
            Self::Mark => "B mark",
            Self::AccentMark => "Accent B mark",
            Self::Tile => "B mark on accent",
        }
    }

    /// Whether the style draws the whole word, not the "B" alone.
    pub fn has_letters(self) -> bool {
        matches!(self, Self::AccentB | Self::Wordmark | Self::AccentWordmark)
    }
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
    /// Text and control size, 1.0 = normal. The system's text size multiplies it when
    /// `follow_system_text` is on.
    pub zoom: f32,
    /// Follow the system's text size (Windows' "Make text bigger", GNOME's text scaling, KDE's
    /// font size) on top of `zoom` (Section 508 503.2).
    pub follow_system_text: bool,
    /// The launcher's font or the system's.
    pub font: FontChoice,
    pub show_icons: bool,
    /// The header's logo.
    pub logo: LogoStyle,
    /// The card size (Small, Medium or Large) the cards go back to from the table, and the size
    /// Settings › Appearance › Icon size shows while the table is on.
    pub card_size: View,
    /// Put an app's custom icon on the shortcut the launcher made for it too.
    pub update_app_shortcuts: bool,

    // ---- storage and network ----
    /// Where new installs go (Linux tar.gz/AppImage, Windows zip); `None` for the default.
    pub install_folder: Option<String>,
    /// Windows and macOS: install new apps for everyone on this computer (an administrator
    /// password is asked for) rather than for this user only.
    #[serde(default)]
    pub install_for_everyone: bool,
    /// The folder the downloads go inside (Settings › Storage › Installer cache); `None` for the
    /// launcher's own folder.
    pub download_folder: Option<String>,
    /// An HTTP(S) proxy for every request; `None` for the system's.
    pub proxy: Option<String>,

    // ---- announcements ----
    pub read_announcements: BTreeSet<String>,
    pub dismissed_announcements: BTreeSet<String>,

    // ---- fonts ----
    /// Font families marked as favourites on the Fonts page.
    pub font_favourites: BTreeSet<String>,
    /// How the Fonts page shows the fonts.
    pub fonts_view: PageView,

    // ---- NVDA add-ons ----
    /// How the NVDA add-ons page shows the add-ons.
    pub nvda_view: PageView,

    /// The list view has been made the Apps page's view once, for a file from before it (whose
    /// table was the old default). Missing in those files, so false there.
    #[serde(default)]
    pub list_view_offered: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // The list is the default view (the owner, 2026-12-16); cards stay Medium when chosen.
            view: View::List,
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
            follow_system_text: true,
            font: FontChoice::Launcher,
            show_icons: true,
            logo: LogoStyle::default(),
            card_size: View::Medium,
            update_app_shortcuts: false,
            install_folder: None,
            install_for_everyone: false,
            download_folder: None,
            proxy: None,
            read_announcements: BTreeSet::new(),
            dismissed_announcements: BTreeSet::new(),
            font_favourites: BTreeSet::new(),
            fonts_view: PageView::List,
            nvda_view: PageView::List,
            list_view_offered: true,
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
                s.offer_list_view();
                s
            })
            .unwrap_or_default()
    }

    /// A settings file from before the list view: the table, the old default, becomes the list,
    /// the new one. Cards someone chose stay.
    fn offer_list_view(&mut self) {
        if !self.list_view_offered {
            if self.view == View::Table {
                self.view = View::List;
            }
            self.list_view_offered = true;
        }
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

    /// The card size: the view, or while the list or the table is on, the size the cards go
    /// back to.
    pub fn icon_size(&self) -> View {
        if self.view.is_cards() {
            self.view
        } else if self.card_size.is_cards() {
            self.card_size
        } else {
            View::Medium
        }
    }

    /// Sets the card size. The list or the table stays on if it is; the cards use the size when
    /// they're back.
    pub fn set_icon_size(&mut self, size: View) {
        if !size.is_cards() {
            return;
        }
        self.card_size = size;
        if self.view.is_cards() {
            self.view = size;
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
    fn icon_size_follows_the_cards_and_survives_the_table() {
        let mut s = Settings { view: View::Large, card_size: View::Large, ..Settings::default() };
        s.view = View::Table;
        assert_eq!(s.icon_size(), View::Large);
        s.set_icon_size(View::Small);
        assert_eq!(s.view, View::Table, "the table stays on");
        assert_eq!(s.icon_size(), View::Small);
        s.view = View::Medium;
        s.set_icon_size(View::Large);
        assert_eq!((s.view, s.card_size), (View::Large, View::Large));
    }

    #[test]
    fn an_unknown_logo_style_reads_as_the_default() {
        let s: Settings = serde_json::from_str(r#"{"logo":"Sparkles"}"#).unwrap();
        assert_eq!(s.logo, LogoStyle::AccentB);
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"zoom":1.5,"keep_in_tray":true,"notify":false}"#).unwrap();
        assert_eq!(s.zoom, 1.5);
        assert!(s.keep_in_tray);
        // A file with no view chosen gets the default view, the list.
        assert_eq!(s.view, View::List);
        assert_eq!((s.fonts_view, s.nvda_view), (PageView::List, PageView::List));
    }

    #[test]
    fn the_old_default_table_becomes_the_list_once() {
        let mut s: Settings = serde_json::from_str(r#"{"view":"Table"}"#).unwrap();
        s.offer_list_view();
        assert_eq!(s.view, View::List, "the table was the old default");
        s.view = View::Table;
        s.offer_list_view();
        assert_eq!(s.view, View::Table, "chosen again after, it stays");
        let mut s: Settings = serde_json::from_str(r#"{"view":"Large"}"#).unwrap();
        s.offer_list_view();
        assert_eq!(s.view, View::Large, "cards someone chose stay");
        let saved = serde_json::to_string(&Settings::default()).unwrap();
        let mut s: Settings = serde_json::from_str(&saved.replace("\"view\":\"List\"", "\"view\":\"Table\"")).unwrap();
        s.offer_list_view();
        assert_eq!(s.view, View::Table, "a file saved with the list view on offer keeps its table");
    }
}
