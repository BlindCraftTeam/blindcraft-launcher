//! An app's details page: its name and actions, Previous and Next app, and four tabs — Overview
//! (from its README and latest release), Gallery (the README's pictures, each with its
//! description), Release notes, and Manage (the installed copy).

use egui::accesskit::Role;
use egui::{RichText, Ui, UiBuilder};

use blindcraft_core::platform;
use blindcraft_core::release::human_size;
use blindcraft_native::github::AppRelease;

use crate::a11y;
use crate::app::{date_text, Dialog, FocusTarget, LauncherApp, Screen};
use crate::catalog::Place;
use crate::markdown;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Gallery,
    Notes,
    Manage,
}

impl Tab {
    const ALL: [Self; 4] = [Self::Overview, Self::Gallery, Self::Notes, Self::Manage];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Gallery => "Gallery",
            Self::Notes => "Release notes",
            Self::Manage => "Manage",
        }
    }
}

/// A README, once fetched.
#[derive(Clone, Debug)]
pub(crate) enum Readme {
    Loading,
    Loaded { blocks: Vec<markdown::Block>, pictures: Vec<markdown::Picture> },
    Failed(String),
}

/// A gallery picture, once fetched and decoded.
pub(crate) enum PictureState {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

impl LauncherApp {
    pub(crate) fn details_page(&mut self, ui: &mut Ui, id: &str, tab: Tab) {
        let Some(entry) = self.entry(id).cloned() else {
            self.screen = Screen::Catalog;
            return;
        };
        self.ensure_readme(ui.ctx(), &entry);
        let back = ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.dialog.is_none();
        let order = self.visible_ids();
        let here = order.iter().position(|i| i == id);
        let previous = here.and_then(|i| i.checked_sub(1)).and_then(|i| order.get(i)).cloned();
        let next = here.and_then(|i| order.get(i + 1)).cloned();

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let r = a11y::button(ui, "Back to apps", "Closes these details. Esc does the same.");
            self.take_focus(&FocusTarget::Named("details-top".into()), &r);
            if r.clicked() || back {
                self.screen = Screen::Catalog;
                self.focus = Some(FocusTarget::Details(id.to_string()));
                self.set_status("Apps.");
            }
            if let Some(prev) = &previous {
                let name = self.app_name(prev);
                if a11y::button(ui, &format!("Previous app: {name}"), "").clicked() {
                    self.open_details(prev);
                }
            }
            if let Some(next) = &next {
                let name = self.app_name(next);
                if a11y::button(ui, &format!("Next app: {name}"), "").clicked() {
                    self.open_details(next);
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            self.app_icon(ui, &entry, 72.0);
            ui.vertical(|ui| {
                a11y::heading(ui, &entry.app.name, 2);
                a11y::secondary(ui, &format!("by {}", entry.app.publisher));
            });
        });
        if !entry.app.description.is_empty() {
            a11y::text(ui, &entry.app.description);
        }
        let line = self.version_line(&entry);
        a11y::text(ui, RichText::new(line).strong());
        self.job_and_notes(ui, &entry, Place::Details);
        self.actions(ui, &entry, Place::Details);
        ui.add_space(6.0);

        let gallery_count = match self.readmes.get(id) {
            Some(Readme::Loaded { pictures, .. }) => pictures.len(),
            _ => 0,
        };
        ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabList).accessibility_label(format!("{} details", entry.app.name)), |ui| {
            ui.horizontal_wrapped(|ui| {
                for t in Tab::ALL {
                    let label = if t == Tab::Gallery && gallery_count > 0 { format!("Gallery ({gallery_count})") } else { t.label().to_string() };
                    if a11y::tab(ui, &label, t == tab).clicked() && t != tab {
                        self.screen = Screen::Details { id: id.to_string(), tab: t };
                        self.set_status(format!("{} details. {}.", entry.app.name, t.label()));
                    }
                }
            });
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.scope_builder(UiBuilder::new().accessibility_role(Role::TabPanel).accessibility_label(tab.label()), |ui| match tab {
                Tab::Overview => self.overview(ui, &entry),
                Tab::Gallery => self.gallery(ui, &entry),
                Tab::Notes => self.release_notes(ui, &entry),
                Tab::Manage => self.manage(ui, &entry),
            });
        });
    }

    fn overview(&mut self, ui: &mut Ui, entry: &AppRelease) {
        a11y::heading(ui, "About this app", 3);
        match self.readmes.get(&entry.app.id).cloned() {
            Some(Readme::Loaded { blocks, .. }) => {
                // The README's own title repeats the app's name; leave it out.
                let blocks: Vec<markdown::Block> = blocks
                    .into_iter()
                    .skip_while(|b| matches!(b, markdown::Block::Heading(_, t) if t.eq_ignore_ascii_case(&entry.app.name)))
                    .collect();
                markdown::show(ui, &blocks, 4);
            }
            Some(Readme::Failed(e)) => {
                a11y::text(ui, &entry.app.description);
                a11y::secondary(ui, &format!("More about this app could not be loaded: {e}"));
            }
            _ => {
                a11y::text(ui, "Loading the app's description from GitHub…");
            }
        }
        ui.add_space(8.0);
        a11y::heading(ui, "Latest release", 3);
        match &entry.release {
            Some(r) => {
                a11y::text(ui, &format!("Version: {}", r.version_text()));
                let date = date_text(&r.published_at);
                if !date.is_empty() {
                    a11y::text(ui, &format!("Released: {date}"));
                }
                match self.choice(entry) {
                    Some((asset, info)) => a11y::text(ui, &format!("Download for this computer: {} ({})", info.kind, human_size(asset.size))),
                    None => a11y::text(ui, "Download for this computer: none in this release"),
                };
                let mut systems: Vec<String> = Vec::new();
                for (_, info) in platform::downloads(&r.assets) {
                    let s = info.os.to_string();
                    if !systems.contains(&s) {
                        systems.push(s);
                    }
                }
                if !systems.is_empty() {
                    a11y::text(ui, &format!("Platforms: {}", systems.join(", ")));
                }
            }
            None => {
                a11y::text(ui, "No release published yet.");
            }
        }
        ui.add_space(8.0);
        a11y::heading(ui, "Links", 3);
        ui.horizontal_wrapped(|ui| {
            if a11y::link(ui, "Source code on GitHub").clicked() {
                self.open_target(&entry.app.repo_url());
            }
            if a11y::link(ui, "All releases").clicked() {
                self.open_target(&entry.app.releases_url());
            }
            if a11y::link(ui, "Report a problem").clicked() {
                self.open_target(&format!("{}/issues", entry.app.repo_url()));
            }
        });
    }

    fn gallery(&mut self, ui: &mut Ui, entry: &AppRelease) {
        let pictures = match self.readmes.get(&entry.app.id) {
            Some(Readme::Loaded { pictures, .. }) => pictures.clone(),
            Some(Readme::Failed(e)) => {
                a11y::text(ui, &format!("Pictures could not be loaded: {e}"));
                return;
            }
            _ => {
                a11y::text(ui, "Loading pictures…");
                return;
            }
        };
        if pictures.is_empty() {
            a11y::text(ui, &format!("{} has no pictures in its README yet.", entry.app.name));
            return;
        }
        let width = ui.available_width().min(720.0);
        for (i, picture) in pictures.iter().enumerate() {
            self.ensure_picture(ui.ctx(), &picture.url);
            let alt = if picture.alt.trim().is_empty() { format!("Picture {} of {}", i + 1, pictures.len()) } else { picture.alt.clone() };
            a11y::heading(ui, &format!("Picture {} of {}", i + 1, pictures.len()), 3);
            match self.pictures.get(&picture.url) {
                Some(PictureState::Ready(texture)) => {
                    let size = texture.size_vec2();
                    let scale = (width / size.x).min(1.0);
                    ui.add(egui::Image::new((texture.id(), size * scale)).alt_text(alt.clone()));
                }
                Some(PictureState::Failed) => {
                    a11y::secondary(ui, "This picture could not be loaded.");
                }
                _ => {
                    a11y::secondary(ui, "Loading…");
                }
            }
            a11y::text(ui, &alt);
            if a11y::button(ui, &format!("Enlarge picture {}", i + 1), &alt).clicked() {
                self.dialog = Some(Dialog::Picture { id: entry.app.id.clone(), index: i });
                self.dialog_opened = false;
            }
            ui.add_space(10.0);
        }
    }

    fn release_notes(&mut self, ui: &mut Ui, entry: &AppRelease) {
        let Some(r) = &entry.release else {
            a11y::text(ui, "No release published yet.");
            return;
        };
        a11y::heading(ui, &format!("What's new in {}", r.version_text()), 3);
        let date = date_text(&r.published_at);
        if !date.is_empty() {
            a11y::secondary(ui, &format!("Released {date}"));
        }
        if r.notes.trim().is_empty() {
            a11y::text(ui, "No notes were published with this release.");
        } else {
            let base = format!("https://raw.githubusercontent.com/{}/HEAD/", entry.app.repo);
            let (blocks, _) = markdown::parse(&r.notes, &base);
            markdown::show(ui, &blocks, 4);
        }
        ui.horizontal_wrapped(|ui| {
            if a11y::link(ui, "Release page on GitHub").clicked() {
                self.open_target(&r.page_url.clone());
            }
            if a11y::link(ui, "All releases").clicked() {
                self.open_target(&entry.app.releases_url());
            }
        });
    }

    fn manage(&mut self, ui: &mut Ui, entry: &AppRelease) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        a11y::heading(ui, "Installation", 3);
        match self.installed.get(&id).cloned() {
            Some(record) => {
                a11y::text(ui, &format!("Version: {}", record.version.as_deref().unwrap_or("not known")));
                a11y::text(ui, &format!("Installed with: {}", if record.by_launcher { "BlindCraft Launcher" } else { "another program" }));
                a11y::text(ui, &format!("Location: {}", record.how.describe()));
                if let Some(at) = &record.installed_at {
                    a11y::text(ui, &format!("Installed on: {at}"));
                }
                if let Some(path) = location_path(&record) {
                    ui.horizontal_wrapped(|ui| {
                        if a11y::button(ui, "Copy path", &path).clicked() {
                            ui.ctx().copy_text(path.clone());
                            self.set_status(format!("Copied {path}"));
                        }
                        if a11y::button(ui, "Show in files", &path).clicked() {
                            let folder = std::path::Path::new(&path)
                                .parent()
                                .filter(|_| std::path::Path::new(&path).is_file())
                                .map_or_else(|| path.clone(), |p| p.to_string_lossy().into_owned());
                            self.open_target(&folder);
                        }
                    });
                }
            }
            None => {
                a11y::text(ui, &format!("{name} is not installed on this computer."));
            }
        }
        a11y::text(ui, &format!("Updates: {} releases", self.settings.channel_of(&id).label()));
        if let Some(tag) = self.settings.pinned_versions.get(&id) {
            a11y::text(ui, &format!("Held at version {tag}; not updated past it."));
        }
        if let Some(r) = &entry.release {
            a11y::text(ui, &format!("Latest release: {}", r.version_text()));
        }
        ui.add_space(8.0);
        a11y::heading(ui, "Actions", 3);
        ui.horizontal_wrapped(|ui| {
            let installed = self.installed.contains_key(&id);
            if installed && self.choice(entry).is_some() && a11y::button(ui, "Download again and reinstall", "").clicked() {
                let ctx = ui.ctx().clone();
                self.install(&ctx, &id);
            }
            let pinned = self.settings.is_pinned(&id);
            if a11y::toggle_button(ui, if pinned { "Unpin from top" } else { "Pin to top" }, pinned, "").clicked() {
                self.toggle_pin(&id);
            }
            let hidden = self.settings.hidden.contains(&id);
            if a11y::button(ui, if hidden { "Unhide app" } else { "Hide app" }, "").clicked() {
                if hidden {
                    self.settings.unhide(&id);
                    self.set_status(format!("{name} is shown again."));
                } else {
                    self.settings.hide(&id);
                    self.set_status(format!("{name} is hidden."));
                }
                self.save_settings();
            }
            if installed && a11y::button(ui, &format!("Uninstall {name}…"), "Asks before removing anything.").clicked() {
                self.dialog = Some(Dialog::ConfirmUninstall(id.clone()));
                self.dialog_opened = false;
            }
        });
    }

    /// Fetches the app's README once, in the background.
    fn ensure_readme(&mut self, ctx: &egui::Context, entry: &AppRelease) {
        if self.readmes.contains_key(&entry.app.id) {
            return;
        }
        self.readmes.insert(entry.app.id.clone(), Readme::Loading);
        let (client, tx, ctx) = (self.client.clone(), self.tx.clone(), ctx.clone());
        let (id, repo) = (entry.app.id.clone(), entry.app.repo.clone());
        std::thread::spawn(move || {
            let url = format!("https://raw.githubusercontent.com/{repo}/HEAD/README.md");
            let result = client.get_api(&url).map(|r| r.body).map_err(|e| e.to_string());
            let _ = tx.send(crate::app::Msg::Readme { id, repo, result });
            ctx.request_repaint();
        });
    }

    /// Fetches and decodes one picture once, in the background.
    pub(crate) fn ensure_picture(&mut self, ctx: &egui::Context, url: &str) {
        if self.pictures.contains_key(url) {
            return;
        }
        self.pictures.insert(url.to_string(), PictureState::Loading);
        let (client, tx, ctx, url) = (self.client.clone(), self.tx.clone(), ctx.clone(), url.to_string());
        std::thread::spawn(move || {
            let image = client.get_bytes(&url, 12 * 1024 * 1024).ok().and_then(|bytes| decode(&bytes));
            let _ = tx.send(crate::app::Msg::Picture { url, image });
            ctx.request_repaint();
        });
    }
}

/// A picture file → pixels.
fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, image.as_flat_samples().as_slice()))
}

/// The file or folder an installed copy lives in, when it has one.
fn location_path(record: &blindcraft_native::records::Record) -> Option<String> {
    use blindcraft_native::records::How;
    let path = match &record.how {
        How::Flatpak { .. } => return None,
        How::AppImage { file } => file.clone(),
        How::Unpacked { folder, .. } => folder.clone(),
        How::WindowsInstaller { location, executable, .. } => location.clone().or_else(|| executable.clone())?,
        How::MacApp { bundle } => bundle.clone(),
    };
    Some(path.to_string_lossy().into_owned())
}
