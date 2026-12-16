//! The Nightly page: each app's newest pre-release, installed beside its stable copy.

use egui::Ui;

use crate::a11y;
use crate::app::{LauncherApp, NIGHTLY_SUFFIX};
use crate::catalog::Place;

impl LauncherApp {
    pub(crate) fn nightly_page(&mut self, ui: &mut Ui) {
        a11y::heading(ui, "Nightly builds", 1);
        a11y::text(ui, "Each app's newest pre-release, installed beside the stable copy with its own folder. Stable updates stay unchanged.");
        let ctx = ui.ctx().clone();
        let ids: Vec<String> = self.catalog.apps.iter().map(|a| a.app.id.clone()).collect();
        for id in &ids {
            self.ensure_releases(&ctx, id);
        }
        let loading = ids.iter().any(|id| matches!(self.releases.get(id), Some(Err(e)) if e == "Loading…"));
        let entries: Vec<_> = ids.iter().filter_map(|id| self.nightly_entry(&format!("{id}{NIGHTLY_SUFFIX}"))).collect();
        if entries.is_empty() {
            a11y::text(ui, if loading { "Looking for pre-releases on GitHub…" } else { "No BlindCraft app has a nightly build published yet." });
            return;
        }
        ui.scope_builder(
            egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::List).accessibility_label(format!("Nightly builds, {}", entries.len())),
            |ui| {
                for entry in entries {
                    ui.push_id(&entry.app.id, |ui| {
                        ui.scope_builder(
                            egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::ListItem).accessibility_label(entry.app.name.clone()),
                            |ui| {
                                a11y::heading(ui, &entry.app.name, 3);
                                let line = self.version_line(&entry);
                                a11y::text(ui, &line);
                                self.job_and_notes(ui, &entry, Place::Card);
                                self.nightly_actions(ui, &entry);
                                ui.separator();
                            },
                        );
                    });
                }
            },
        );
    }

    fn nightly_actions(&mut self, ui: &mut Ui, entry: &blindcraft_native::github::AppRelease) {
        let id = entry.app.id.clone();
        let name = entry.app.name.clone();
        if self.jobs.contains_key(&id) {
            return;
        }
        let ctx = ui.ctx().clone();
        let version = entry.release.as_ref().map(|r| r.version_text()).unwrap_or_default();
        ui.horizontal_wrapped(|ui| match self.installed.get(&id).cloned() {
            Some(record) => {
                let newer = entry.release.as_ref().is_some_and(|r| crate::app::update_available(&record, r));
                if newer && a11y::primary_button(ui, &format!("Update {name} to {version}"), "").clicked() {
                    self.install(&ctx, &id);
                }
                if a11y::button(ui, &format!("Open {name}"), "").clicked() {
                    self.open_app(&id);
                }
                let r = a11y::button(ui, &format!("Uninstall {name}…"), "");
                let back = crate::app::FocusTarget::Named(format!("nightly-uninstall:{id}"));
                self.take_focus(&back, &r);
                if r.clicked() {
                    self.dialog = Some(crate::app::Dialog::ConfirmUninstall(id.clone()));
                    self.dialog_opened = false;
                    self.dialog_return = Some(back);
                }
            }
            None => {
                if a11y::primary_button(ui, &format!("Install {name} {version}"), "Installs beside the stable copy.").clicked() {
                    self.install(&ctx, &id);
                }
            }
        });
    }
}
