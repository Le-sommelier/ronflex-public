//! First launch on a Mac: pick the shared Google Drive folder, then (if it's empty)
//! import from the previous app or start with his details pre-filled.

use std::path::PathBuf;

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use egui_phosphor::regular as icon;

use super::theme::*;
use super::App;
use crate::store::{google_drive_roots, Store};

#[derive(Default)]
pub struct State {
    pub error: Option<String>,
    folder: Option<PathBuf>,
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let mut open: Option<(PathBuf, Option<crate::store::Bundle>)> = None;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas())).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.12).max(20.0));
            ui.label(RichText::new(icon::PAINT_BRUSH).size(46.0).color(brass()));
            ui.label(RichText::new("Ronflex").font(egui::FontId::new(34.0, title_family())).color(fg()));
            ui.label(RichText::new("Devis, factures, clients, prix et déclarations — pour un artiste-auteur").color(muted()));
            ui.add_space(24.0);
        });
        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(panel())
                .stroke(Stroke::new(1.0_f32, border()))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.set_width(560.0);
                    match app.setup.folder.clone() {
                        None => {
                            ui.label(RichText::new("1. Où ranger les données ?").size(16.0).strong());
                            ui.label(
                                RichText::new("Choisis un dossier dans Google Drive : les deux Mac y liront et écriront, et tout sera synchronisé automatiquement. Sur le deuxième Mac, choisis exactement le même dossier.")
                                    .color(muted()),
                            );
                            ui.add_space(12.0);
                            let roots = google_drive_roots();
                            if roots.is_empty() {
                                ui.label(RichText::new(format!("{} Google Drive pour ordinateur n’a pas été trouvé sur ce Mac. Installe-le, ou choisis un autre dossier synchronisé.", icon::WARNING)).color(orange()));
                            }
                            for r in roots {
                                let target = r.join("Ronflex");
                                let exists = target.join("profil.json").exists();
                                let label = if exists {
                                    format!("{}  Ouvrir les données existantes\n{}", icon::CLOUD_CHECK, target.display())
                                } else {
                                    format!("{}  Créer le dossier « Ronflex » dans Google Drive\n{}", icon::CLOUD_ARROW_UP, target.display())
                                };
                                if ui.add(egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(accent()).min_size(Vec2::new(500.0, 46.0))).clicked() {
                                    app.setup.folder = Some(target);
                                }
                                ui.add_space(6.0);
                            }
                            if ghost(ui, format!("{}  Choisir un autre dossier…", icon::FOLDER_OPEN)).clicked() {
                                if let Some(d) = rfd::FileDialog::new().set_title("Dossier des données").pick_folder() {
                                    app.setup.folder = Some(d);
                                }
                            }
                        }
                        Some(folder) => {
                            if folder.join("profil.json").exists() {
                                open = Some((folder.clone(), None));
                                return;
                            }
                            ui.label(RichText::new("2. Pour bien commencer").size(16.0).strong());
                            ui.label(RichText::new(format!("Le dossier {} est vide.", folder.display())).color(muted()));
                            ui.add_space(12.0);
                            if let Some(legacy) = crate::legacy::default_legacy_path() {
                                if ui
                                    .add(egui::Button::new(RichText::new(format!("{}  Reprendre les données de « Devis & Factures »", icon::UPLOAD_SIMPLE)).color(Color32::WHITE)).fill(accent()).min_size(Vec2::new(500.0, 38.0)))
                                    .clicked()
                                {
                                    match crate::legacy::import_file(&legacy) {
                                        Ok(b) => open = Some((folder.clone(), Some(b))),
                                        Err(e) => app.setup.error = Some(e),
                                    }
                                }
                                ui.add_space(6.0);
                            }
                            if ghost(ui, format!("{}  Importer un fichier (data.json ou sauvegarde)…", icon::FILE)).clicked() {
                                if let Some(p) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                                    match crate::legacy::import_file(&p) {
                                        Ok(b) => open = Some((folder.clone(), Some(b))),
                                        Err(e) => app.setup.error = Some(e),
                                    }
                                }
                            }
                            ui.add_space(6.0);
                            if ghost(ui, format!("{}  Commencer avec un profil d’exemple", icon::SPARKLE)).clicked() {
                                open = Some((folder.clone(), Some(crate::legacy::seed())));
                            }
                            ui.add_space(6.0);
                            if ui.button("Commencer vide").clicked() {
                                open = Some((folder.clone(), Some(crate::store::Bundle { materials: crate::legacy::default_materials(), ..Default::default() })));
                            }
                            ui.add_space(10.0);
                            if ui.small_button(format!("{} Retour", icon::CARET_LEFT)).clicked() {
                                app.setup.folder = None;
                            }
                        }
                    }
                    if let Some(e) = &app.setup.error {
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("{} {e}", icon::WARNING)).color(red()));
                    }
                });
        });
    });
    if let Some((folder, bundle)) = open {
        match app.open_folder(folder) {
            Ok(()) => {
                if let (Some(b), Some(s)) = (bundle, app.store.as_mut()) {
                    let replace = s.profile.name.trim().is_empty();
                    s.merge_bundle(b, replace);
                    if !replace {
                        s.flush();
                    }
                    let store: &Store = s;
                    app.atelier.reset(store);
                }
                app.setup = State::default();
                app.toast("Tout est prêt. Astuce : ⌘K pour les actions rapides.");
            }
            Err(e) => app.setup.error = Some(e),
        }
    }
}
