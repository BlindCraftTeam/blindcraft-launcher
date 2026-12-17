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
        // ArtCraft's dialog: a square panel on the popover surface with a strong hairline and a
        // shadow, 24 px inside, over a tinted dim.
        let tokens = crate::theme::Tokens::get(ctx);
        let frame = egui::Frame::new()
            .fill(tokens.popover)
            .stroke(egui::Stroke::new(1.0, tokens.line_strong))
            .shadow(crate::theme::shadow(&tokens))
            .inner_margin(egui::Margin::same(crate::theme::PAD as i8));
        let modal = egui::Modal::new(egui::Id::unique("blindcraft-dialog")).frame(frame).backdrop_color(crate::theme::scrim(&tokens)).show(ctx, |ui| {
            ui.set_max_width((ctx.content_rect().width() - 40.0).clamp(280.0, 720.0));
            ui.spacing_mut().item_spacing.y = 10.0;
            match &dialog {
                Dialog::ConfirmUninstall(id) => close = self.uninstall_dialog(ui, id, first),
                Dialog::ReleaseNotes(id) => close = self.notes_dialog(ui, id, first),
                Dialog::Picture { id, index } => close = self.picture_dialog(ui, id, *index, first),
                Dialog::Announcements => close = self.announcements_dialog(ui, first),
                Dialog::Versions(id) => close = self.versions_dialog(ui, id, first),
                Dialog::LaunchOptions(id) => close = self.launch_options_dialog(ui, id, first),
                Dialog::NvdaRemove(key) => close = self.nvda_remove_dialog(ui, key, first),
                Dialog::FontDetails(key) => close = self.font_details_dialog(ui, key, first),
            }
        });
        if modal.should_close() {
            close = true;
            if let Dialog::ConfirmUninstall(id) = &dialog {
                self.set_status(format!("{} was kept.", self.app_name(id)));
            }
            if let Dialog::NvdaRemove(key) = &dialog {
                self.set_status(format!("{} was kept.", self.nvda.name_of(key)));
            }
        }
        if close && self.dialog.as_ref() == Some(&dialog) {
            self.dialog = None;
            // Back to the control that opened the dialog, when it said so (2.4.3).
            if let Some(back) = self.dialog_return.take()
                && self.focus.is_none()
            {
                self.focus = Some(back);
            }
            if self.focus.is_none() {
                self.focus = Some(match &dialog {
                    Dialog::ConfirmUninstall(id) | Dialog::ReleaseNotes(id) | Dialog::Versions(id) | Dialog::LaunchOptions(id) => {
                        FocusTarget::Menu(id.clone())
                    }
                    Dialog::Picture { .. } => FocusTarget::Named("details-top".into()),
                    Dialog::Announcements => FocusTarget::Named("Announcements".into()),
                    Dialog::NvdaRemove(key) => FocusTarget::Named(format!("nvda:{key}")),
                    // Back to the font in the list.
                    Dialog::FontDetails(key) => FocusTarget::Named(format!("fonttitle:{}", key.split_once('/').map_or(key.as_str(), |(_, f)| f))),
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
            Some(blindcraft_native::records::How::SystemPackage { .. }) => "Your system's package tool will remove it. It asks for your password.",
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
        let area = egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6);
        let opened = crate::widgets::keyboard_scroll(ui, area, "Release notes", |ui| {
            if release.notes.trim().is_empty() {
                a11y::text(ui, "No notes were published with this release.");
                None
            } else {
                let (blocks, _) = markdown::parse(&release.notes, &format!("https://raw.githubusercontent.com/{}/HEAD/", entry.app.repo));
                let mut doc = markdown::Doc::new(ui);
                doc.blocks(&blocks, true);
                doc.show(ui, "release-notes", "Release notes")
            }
        });
        if let Some(url) = opened {
            self.open_target(&url);
        }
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
            if index > 0 && a11y::button(ui, "Previous picture", "").clicked() {
                self.dialog = Some(Dialog::Picture { id: id.to_string(), index: index - 1 });
                self.dialog_opened = false;
            }
            if index + 1 < pictures.len() && a11y::button(ui, "Next picture", "").clicked() {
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
            self.take_focus(&FocusTarget::Named("announcements-close".into()), &close);
            done |= close.clicked();
            if self.unread_announcements() > 0 && a11y::button(ui, "Mark all read", "").clicked() {
                for a in &self.announcements {
                    self.settings.read_announcements.insert(a.id.clone());
                }
                self.save_settings();
                self.set_status("All announcements marked read.");
                // The button goes away: focus goes to Close beside it (2.4.3).
                self.focus = Some(FocusTarget::Named("announcements-close".into()));
            }
        });
        let list: Vec<_> = self.announcements.iter().filter(|a| !self.settings.dismissed_announcements.contains(&a.id)).cloned().collect();
        if list.is_empty() {
            a11y::text(ui, "No announcements.");
            return done;
        }
        let area = egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6);
        crate::widgets::keyboard_scroll(ui, area, "Announcements", |ui| {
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
                        self.set_status(format!("{} marked read.", a.title));
                        // The button goes away: focus goes to Dismiss beside it (2.4.3).
                        self.focus = Some(FocusTarget::Named(format!("announcement-dismiss:{}", a.id)));
                    }
                    let dismiss = a11y::button(ui, &format!("Dismiss: {}", a.title), "");
                    self.take_focus(&FocusTarget::Named(format!("announcement-dismiss:{}", a.id)), &dismiss);
                    if dismiss.clicked() {
                        self.settings.dismissed_announcements.insert(a.id.clone());
                        self.save_settings();
                        self.set_status(format!("{} dismissed.", a.title));
                        // The announcement goes away: focus goes to Close (2.4.3).
                        self.focus = Some(FocusTarget::Named("announcements-close".into()));
                    }
                });
                ui.separator();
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
        // The instructions are read with the field (3.3.2).
        a11y::describe(ui, &field, "Options added each time the launcher opens the app. Separate them with spaces; quote a value that has spaces in it.");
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
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if entered && let Some(p) = &problem {
                // Enter on a value that can't be used says why, instead of doing nothing (3.3.1).
                self.set_status(format!("Not saved: {p}"));
                field.request_focus();
            }
            if save.clicked() || (entered && problem.is_none()) {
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
