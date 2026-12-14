//! Dialogs: Uninstall, Release notes, an enlarged picture, Announcements, Reset.
//!
//! Each opens with focus on its safest button, is named by its heading, closes with Esc, and
//! gives focus back to the control that opened it.

use egui::Ui;

use crate::a11y;
use crate::app::{Dialog, FocusTarget, LauncherApp};
use crate::details::{PictureState, Readme};
use crate::markdown;

impl LauncherApp {
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.clone() else { return };
        let first = !self.dialog_opened;
        self.dialog_opened = true;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("blindcraft-dialog")).show(ctx, |ui| {
            ui.set_max_width((ctx.content_rect().width() - 40.0).clamp(280.0, 720.0));
            match &dialog {
                Dialog::ConfirmUninstall(id) => close = self.uninstall_dialog(ui, id, first),
                Dialog::ReleaseNotes(id) => close = self.notes_dialog(ui, id, first),
                Dialog::Picture { id, index } => close = self.picture_dialog(ui, id, *index, first),
                Dialog::Announcements => close = self.announcements_dialog(ui, first),
                Dialog::ConfirmReset => close = self.reset_dialog(ui, first),
                Dialog::Versions(id) => close = self.versions_dialog(ui, id, first),
                Dialog::LaunchOptions(id) => close = self.launch_options_dialog(ui, id, first),
            }
        });
        if modal.should_close() {
            close = true;
            if let Dialog::ConfirmUninstall(id) = &dialog {
                self.set_status(format!("{} was kept.", self.app_name(id)));
            }
        }
        if close && self.dialog.as_ref() == Some(&dialog) {
            self.dialog = None;
            if self.focus.is_none() {
                self.focus = Some(match &dialog {
                    Dialog::ConfirmUninstall(id) | Dialog::ReleaseNotes(id) | Dialog::Versions(id) | Dialog::LaunchOptions(id) => {
                        FocusTarget::Menu(id.clone())
                    }
                    Dialog::Picture { .. } => FocusTarget::Named("details-top".into()),
                    Dialog::Announcements => FocusTarget::Named("Announcements".into()),
                    Dialog::ConfirmReset => FocusTarget::Named("Settings".into()),
                });
            }
        }
    }

    fn uninstall_dialog(&mut self, ui: &mut Ui, id: &str, first: bool) -> bool {
        let name = self.app_name(id);
        let version = self.installed.get(id).and_then(|r| r.version.clone());
        let how = self.installed.get(id).map(|r| r.how.clone());
        let title = format!("Uninstall {name}?");
        a11y::name_container(ui, &title);
        a11y::heading(ui, &title, 2);
        let what = version.map_or_else(|| name.clone(), |v| format!("{name} {v}"));
        let detail = match how {
            Some(blindcraft_native::records::How::Flatpak { .. }) => "Flatpak will remove it.",
            Some(blindcraft_native::records::How::WindowsInstaller { .. }) => "Windows will remove it like any installed program.",
            Some(blindcraft_native::records::How::MacApp { .. }) => "The app will be removed from the Applications folder.",
            _ => "Its files and menu entry will be removed.",
        };
        a11y::text(ui, &format!("{what} will be removed from this computer. {detail} Your documents and settings stay."));
        ui.add_space(6.0);
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            let keep = a11y::button(ui, &format!("Keep {name}"), "Closes this question without removing anything.");
            if first {
                keep.request_focus();
            }
            if keep.clicked() {
                self.set_status(format!("{name} was kept."));
                done = true;
            }
            if a11y::button(ui, &format!("Uninstall {name} now"), "Removes it from this computer.").clicked() {
                let ctx = ui.ctx().clone();
                self.focus = Some(FocusTarget::Primary(id.to_string()));
                self.uninstall(&ctx, id);
                done = true;
            }
        });
        done
    }

    fn notes_dialog(&mut self, ui: &mut Ui, id: &str, first: bool) -> bool {
        let Some(entry) = self.entry(id).cloned() else { return true };
        let Some(release) = entry.release.clone() else { return true };
        let title = format!("{} {} release notes", entry.app.name, release.version_text());
        a11y::name_container(ui, &title);
        a11y::heading(ui, &title, 2);
        let date = crate::app::date_text(&release.published_at);
        if !date.is_empty() {
            a11y::secondary(ui, &format!("Released {date}"));
        }
        let mut done = false;
        let close = a11y::button(ui, "Close", "");
        if first {
            close.request_focus();
        }
        done |= close.clicked();
        egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6).show(ui, |ui| {
            if release.notes.trim().is_empty() {
                a11y::text(ui, "No notes were published with this release.");
            } else {
                let (blocks, _) = markdown::parse(&release.notes, &format!("https://raw.githubusercontent.com/{}/HEAD/", entry.app.repo));
                markdown::show(ui, &blocks, 3);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if a11y::link(ui, "Open on GitHub").clicked() {
                self.open_target(&release.page_url.clone());
            }
        });
        done
    }

    fn picture_dialog(&mut self, ui: &mut Ui, id: &str, index: usize, first: bool) -> bool {
        let pictures = match self.readmes.get(id) {
            Some(Readme::Loaded { pictures, .. }) => pictures.clone(),
            _ => return true,
        };
        let Some(picture) = pictures.get(index).cloned() else { return true };
        let alt = if picture.alt.trim().is_empty() { format!("Picture {} of {}", index + 1, pictures.len()) } else { picture.alt.clone() };
        let title = format!("Picture {} of {}", index + 1, pictures.len());
        a11y::name_container(ui, &title);
        a11y::heading(ui, &title, 2);
        a11y::text(ui, &alt);
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            let close = a11y::button(ui, "Close", "Esc does the same.");
            if first {
                close.request_focus();
            }
            done |= close.clicked();
            if index > 0 && (a11y::button(ui, "Previous picture", "").clicked() || ui.input(|i| i.key_pressed(egui::Key::ArrowLeft))) {
                self.dialog = Some(Dialog::Picture { id: id.to_string(), index: index - 1 });
                self.dialog_opened = false;
            }
            if index + 1 < pictures.len() && (a11y::button(ui, "Next picture", "").clicked() || ui.input(|i| i.key_pressed(egui::Key::ArrowRight))) {
                self.dialog = Some(Dialog::Picture { id: id.to_string(), index: index + 1 });
                self.dialog_opened = false;
            }
        });
        self.ensure_picture(ui.ctx(), &picture.url);
        if let Some(PictureState::Ready(texture)) = self.pictures.get(&picture.url) {
            let max = ui.ctx().content_rect().size() * egui::vec2(0.85, 0.65);
            let size = texture.size_vec2();
            let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
            ui.add(egui::Image::new((texture.id(), size * scale)).alt_text(alt));
        }
        done
    }

    fn announcements_dialog(&mut self, ui: &mut Ui, first: bool) -> bool {
        a11y::name_container(ui, "Announcements");
        a11y::heading(ui, "Announcements", 2);
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            let close = a11y::button(ui, "Close", "Esc does the same.");
            if first {
                close.request_focus();
            }
            done |= close.clicked();
            if self.unread_announcements() > 0 && a11y::button(ui, "Mark all read", "").clicked() {
                for a in &self.announcements {
                    self.settings.read_announcements.insert(a.id.clone());
                }
                self.save_settings();
                self.set_status("All announcements marked read.");
            }
        });
        let list: Vec<_> = self.announcements.iter().filter(|a| !self.settings.dismissed_announcements.contains(&a.id)).cloned().collect();
        if list.is_empty() {
            a11y::text(ui, "No announcements.");
            return done;
        }
        egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6).show(ui, |ui| {
            for a in list {
                let unread = !self.settings.read_announcements.contains(&a.id);
                a11y::heading(ui, &if unread { format!("{} (unread)", a.title) } else { a.title.clone() }, 3);
                if !a.date.is_empty() {
                    a11y::secondary(ui, &a.date);
                }
                if !a.body.is_empty() {
                    a11y::text(ui, &a.body);
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(url) = &a.url
                        && a11y::button(ui, &format!("View announcement: {}", a.title), "").clicked()
                    {
                        self.settings.read_announcements.insert(a.id.clone());
                        self.save_settings();
                        self.open_target(url);
                    }
                    if unread && a11y::button(ui, &format!("Mark read: {}", a.title), "").clicked() {
                        self.settings.read_announcements.insert(a.id.clone());
                        self.save_settings();
                    }
                    if a11y::button(ui, &format!("Dismiss: {}", a.title), "").clicked() {
                        self.settings.dismissed_announcements.insert(a.id.clone());
                        self.save_settings();
                        self.set_status(format!("{} dismissed.", a.title));
                    }
                });
                ui.separator();
            }
        });
        done
    }

    fn reset_dialog(&mut self, ui: &mut Ui, first: bool) -> bool {
        a11y::name_container(ui, "Reset the launcher?");
        a11y::heading(ui, "Reset the launcher?", 2);
        a11y::text(ui, "This clears the launcher's settings and saved replies from GitHub. Installed apps and your files stay. This cannot be undone.");
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            let cancel = a11y::button(ui, "Cancel", "");
            if first {
                cancel.request_focus();
            }
            done |= cancel.clicked();
            if a11y::button(ui, "Reset the launcher now", "").clicked() {
                match blindcraft_native::system::reset() {
                    Ok(()) => {
                        self.settings = crate::settings::Settings::default();
                        crate::theme::install(ui.ctx(), &self.settings);
                        ui.ctx().set_zoom_factor(1.0);
                        self.set_status("The launcher was reset.");
                    }
                    Err(e) => self.set_status(format!("The launcher could not be reset: {e}")),
                }
                done = true;
            }
        });
        done
    }

    fn versions_dialog(&mut self, ui: &mut Ui, id: &str, first: bool) -> bool {
        let name = self.app_name(id);
        let title = format!("Choose a version of {name}");
        a11y::name_container(ui, &title);
        a11y::heading(ui, &title, 2);
        a11y::text(ui, "Installing an older version holds the app at it: it isn't updated until you choose Follow the latest release. Files saved by a newer version may not open in an older one.");
        let mut done = false;
        let close = a11y::button(ui, "Close", "Esc does the same.");
        if first {
            close.request_focus();
        }
        done |= close.clicked();
        let installed = self.installed.get(id).and_then(|r| r.version.clone());
        let held = self.settings.pinned_versions.get(id).cloned();
        if held.is_some() && a11y::button(ui, "Follow the latest release", "Lets the app update again.").clicked() {
            self.settings.pinned_versions.remove(id);
            self.save_settings();
            self.set_status(format!("{name} follows the latest release again."));
            done = true;
        }
        let list = match self.releases.get(id) {
            Some(Ok(list)) => list.clone(),
            Some(Err(e)) if e == "Loading…" => {
                a11y::text(ui, "Loading the list of versions from GitHub…");
                return done;
            }
            Some(Err(e)) => {
                a11y::error(ui, &format!("The list of versions could not be loaded: {e}"));
                return done;
            }
            None => {
                let ctx = ui.ctx().clone();
                self.ensure_releases(&ctx, id);
                return done;
            }
        };
        let latest = list.iter().filter(|r| !r.prerelease).filter_map(|r| r.version.clone()).max();
        let app = self.entry(id).map(|e| e.app.clone());
        egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.55).show(ui, |ui| {
            ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::List).accessibility_label(format!("Versions of {name}, {}", list.len())), |ui| {
                for release in &list {
                    let version = release.version_text();
                    let mut words = vec![version.clone()];
                    if release.version.is_some() && release.version == latest {
                        words.push("latest release".into());
                    }
                    if release.prerelease {
                        words.push("pre-release".into());
                    }
                    if installed.as_deref().and_then(blindcraft_core::Version::parse) == release.version && release.version.is_some() {
                        words.push("installed".into());
                    }
                    if held.as_deref() == Some(release.tag.as_str()) {
                        words.push("held".into());
                    }
                    let date = crate::app::date_text(&release.published_at);
                    let label = format!("{}{}", words.join(", "), if date.is_empty() { String::new() } else { format!(" · released {date}") });
                    ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::ListItem).accessibility_label(label.clone()), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            a11y::text(ui, &label);
                            let is_installed = words.iter().any(|w| w == "installed");
                            if !is_installed
                                && let Some(app) = &app
                                && a11y::button(ui, &format!("Install version {version}"), "").clicked()
                            {
                                let is_latest = release.version.is_some() && release.version == latest;
                                if is_latest {
                                    self.settings.pinned_versions.remove(id);
                                } else {
                                    self.settings.pinned_versions.insert(id.to_string(), release.tag.clone());
                                }
                                self.save_settings();
                                let ctx = ui.ctx().clone();
                                self.install_release(&ctx, app, release.clone());
                                done = true;
                            }
                        });
                    });
                }
            });
        });
        done
    }

    fn launch_options_dialog(&mut self, ui: &mut Ui, id: &str, first: bool) -> bool {
        let name = self.app_name(id);
        let title = format!("{name} launch options");
        a11y::name_container(ui, &title);
        a11y::heading(ui, &title, 2);
        a11y::text(ui, "Options added each time the launcher opens the app. Separate them with spaces; quote a value that has spaces in it.");
        let field = ui.add(egui::TextEdit::singleline(&mut self.field_launch).hint_text("--option value").desired_width(f32::INFINITY));
        a11y::name(ui, &field, "Launch options");
        a11y::focus_ring(ui, &field);
        if first {
            field.request_focus();
        }
        let problem = blindcraft_native::launch::split_args(&self.field_launch).err();
        if let Some(p) = &problem {
            a11y::error(ui, p);
        }
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            let save = ui.add_enabled_ui(problem.is_none(), |ui| a11y::button(ui, "Save", "")).inner;
            if save.clicked() || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && problem.is_none()) {
                let text = self.field_launch.trim().to_string();
                if text.is_empty() {
                    self.settings.launch_options.remove(id);
                } else {
                    self.settings.launch_options.insert(id.to_string(), text.clone());
                }
                self.save_settings();
                self.set_status(if text.is_empty() { format!("{name} opens with no extra options.") } else { format!("{name} opens with: {text}") });
                done = true;
            }
            if a11y::button(ui, "Cancel", "").clicked() {
                done = true;
            }
        });
        done
    }
}
