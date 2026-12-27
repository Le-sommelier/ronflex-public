//! "Mes infos": identity, bank, document texts, look of the PDFs, TVA, social and tax
//! rates, data folder and backups.

use base64::Engine;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;

use super::theme::*;
use super::{options_bar, Action, App};
use crate::fmt;
use crate::layout::Rgb;
use crate::model::*;
use crate::store::ThemePref;

#[derive(Default)]
pub struct State {
    tab: usize,
}

const TABS: [&str; 7] = ["Identité", "Banque", "Devis & factures", "Apparence", "TVA", "Taux & cotisations", "Données & synchro"];

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, settings: st, actions, config, .. } = app;
    let store = store.as_mut().unwrap();

    options_bar(ctx, "Mes infos", |ui| {
        for (i, t) in TABS.iter().enumerate() {
            if ui.selectable_label(st.tab == i, *t).clicked() {
                st.tab = i;
            }
        }
    });

    let mut p = store.profile.clone();
    let mut ch = false;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(20))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            match st.tab {
                0 => card(ui, |ui| {
                    ch |= text_field(ui, "Nom (en tête des documents)", &mut p.name);
                    ch |= text_field(ui, "Mention de statut (sous le nom)", &mut p.status_mention);
                    ui.label(RichText::new("Par exemple « Artiste-auteur ». Laisse vide pour ne rien afficher.").size(10.5).color(faint()));
                    ch |= text_field(ui, "Accroche", &mut p.tagline);
                    ui.columns(2, |c| {
                        ch |= text_field(&mut c[0], "SIRET", &mut p.siret);
                        ch |= text_field(&mut c[1], "N° de sécurité sociale", &mut p.secu);
                    });
                    if !p.siret.is_empty() && p.siret.chars().filter(|c| c.is_ascii_digit()).count() != 14 {
                        ui.label(RichText::new("Un SIRET a 14 chiffres.").color(orange()).size(11.0));
                    }
                    section(ui, "Coordonnées");
                    ch |= text_field(ui, "Rue", &mut p.street);
                    ui.columns(2, |c| {
                        ch |= text_field(&mut c[0], "Code postal", &mut p.postal_code);
                        ch |= text_field(&mut c[1], "Ville", &mut p.city);
                    });
                    ui.columns(2, |c| {
                        ch |= text_field(&mut c[0], "Téléphone", &mut p.phone);
                        ch |= text_field(&mut c[1], "E-mail", &mut p.email);
                    });
                }),
                1 => card(ui, |ui| {
                    ch |= text_field(ui, "Banque", &mut p.bank);
                    ch |= text_field(ui, "Titulaire", &mut p.holder);
                    ch |= text_field(ui, "IBAN", &mut p.iban);
                    if !p.iban.trim().is_empty() {
                        if fmt::iban_is_valid(&p.iban) {
                            ui.label(RichText::new(format!("{} IBAN valide", icon::CHECK_CIRCLE)).color(green()).size(11.0));
                        } else {
                            ui.label(RichText::new(format!("{} IBAN incorrect (clé de contrôle)", icon::WARNING)).color(red()).size(11.0));
                        }
                    }
                    ch |= text_field(ui, "BIC", &mut p.bic);
                }),
                2 => card(ui, |ui| {
                    section(ui, "Numérotation");
                    egui::Grid::new("num").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Premier n° de devis de l’année").color(muted()));
                        ch |= ui.add(egui::DragValue::new(&mut p.first_devis_seq).range(1..=999)).changed();
                        ui.end_row();
                        ui.label(RichText::new("Premier n° de facture de l’année").color(muted()));
                        ch |= ui.add(egui::DragValue::new(&mut p.first_facture_seq).range(1..=999)).changed();
                        ui.end_row();
                        ui.label(RichText::new("Délai de paiement").color(muted()));
                        ch |= ui.add(egui::DragValue::new(&mut p.payment_days).range(0..=90).suffix(" jours")).changed();
                        ui.end_row();
                        ui.label(RichText::new("Acompte par défaut").color(muted()));
                        ch |= percent(ui, &mut p.default_deposit_percent).changed();
                        ui.end_row();
                    });
                    ui.label(RichText::new("Les numéros ressemblent à 026021 : l’année (026) puis le numéro (021). Les factures doivent se suivre sans trou.").size(10.5).color(faint()));
                    section(ui, "Textes");
                    ch |= text_area(ui, "Introduction des devis", &mut p.devis_intro, 3);
                    ch |= text_area(ui, "Introduction des factures", &mut p.facture_intro, 3);
                    ch |= text_field(ui, "Phrase d’acompte ({pct} = pourcentage)", &mut p.deposit_note);
                    section(ui, "Mentions légales");
                    ch |= text_area(ui, "Pénalités de retard", &mut p.late_penalty_mention, 2);
                    ch |= text_area(ui, "Indemnité de recouvrement (factures)", &mut p.recovery_mention, 2);
                    ch |= text_area(ui, "Mention supplémentaire (facultatif)", &mut p.extra_mention, 2);
                    ui.label(RichText::new("Par exemple une dispense de précompte, ou le numéro d’ordre de la Maison des artistes.").size(10.5).color(faint()));
                }),
                3 => card(ui, |ui| {
                    section(ui, "Thème de l’interface (sur ce Mac)");
                    ui.horizontal(|ui| {
                        for t in ThemePref::ALL {
                            if ui.selectable_label(config.theme == t, t.label()).clicked() {
                                actions.push(Action::SetTheme(t));
                            }
                        }
                    });
                    ui.label(RichText::new("« Comme le Mac » suit le mode clair ou sombre de macOS. Les PDF ne changent pas.").size(10.5).color(faint()));
                    section(ui, "Couleur d’accent des PDF");
                    ui.horizontal(|ui| {
                        for (name, hex) in ACCENT_PRESETS {
                            let c = Rgb::hex(hex);
                            let color = Color32::from_rgb((c.0 * 255.0) as u8, (c.1 * 255.0) as u8, (c.2 * 255.0) as u8);
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 13.0, color);
                            if p.accent_hex.eq_ignore_ascii_case(hex) {
                                ui.painter().circle_stroke(r.center(), 15.0, Stroke::new(2.0_f32, ring()));
                            }
                            if resp.on_hover_text(name).clicked() {
                                p.accent_hex = hex.to_string();
                                ch = true;
                            }
                        }
                        let c = Rgb::hex(&p.accent_hex);
                        let mut rgb = [(c.0 * 255.0) as u8, (c.1 * 255.0) as u8, (c.2 * 255.0) as u8];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            p.accent_hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                            ch = true;
                        }
                    });
                    section(ui, "Signature (sur les devis)");
                    image_slot(ui, &mut p.signature_b64, true, &mut ch);
                    section(ui, "Logo (en haut à gauche, facultatif)");
                    image_slot(ui, &mut p.logo_b64, false, &mut ch);
                }),
                4 => card(ui, |ui| {
                    let v = &mut p.vat;
                    ui.horizontal(|ui| {
                        if ui.selectable_label(!v.subject_to_vat, "Franchise en base (pas de TVA)").clicked() {
                            v.subject_to_vat = false;
                            ch = true;
                        }
                        if ui.selectable_label(v.subject_to_vat, "Assujetti à la TVA").clicked() {
                            v.subject_to_vat = true;
                            ch = true;
                        }
                    });
                    ui.add_space(6.0);
                    if v.subject_to_vat {
                        egui::Grid::new("vat").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label(RichText::new("Taux œuvres originales").color(muted()));
                            ch |= percent(ui, &mut v.rate_works).changed();
                            ui.end_row();
                            ui.label(RichText::new("Taux prestations").color(muted()));
                            ch |= percent(ui, &mut v.rate_services).changed();
                            ui.end_row();
                        });
                        ui.label(RichText::new("Chaque article d’un devis a son taux ; les totaux HT / TVA / TTC apparaissent sur le PDF.").size(10.5).color(faint()));
                    } else {
                        ch |= text_field(ui, "Mention sur les documents", &mut v.franchise_mention);
                    }
                    section(ui, "Seuils de la franchise (artistes-auteurs)");
                    egui::Grid::new("thr").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("");
                        ui.label(RichText::new("Seuil").color(faint()));
                        ui.label(RichText::new("Seuil majoré").color(faint()));
                        ui.end_row();
                        ui.label(RichText::new("Œuvres et droits d’auteur").color(muted()));
                        ch |= money(ui, &mut v.works_threshold).changed();
                        ch |= money(ui, &mut v.works_threshold_max).changed();
                        ui.end_row();
                        ui.label(RichText::new("Autres activités").color(muted()));
                        ch |= money(ui, &mut v.other_threshold).changed();
                        ch |= money(ui, &mut v.other_threshold_max).changed();
                        ui.end_row();
                    });
                    ui.label(RichText::new("Valeurs 2026. Au-delà du seuil, la TVA s’applique au 1er janvier suivant ; au-delà du seuil majoré, dès le jour du dépassement.").size(10.5).color(faint()));
                }),
                5 => card(ui, |ui| {
                    let t = &mut p.tax;
                    ui.label(RichText::new(format!("Règles du régime artiste-auteur, micro-BNC — valeurs {}. À mettre à jour chaque année.", t.reference_year)).color(muted()));
                    egui::Grid::new("tax").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Année des taux").color(muted()));
                        ch |= ui.add(egui::DragValue::new(&mut t.reference_year).range(2020..=2100)).changed();
                        ui.end_row();
                        let mut row = |ui: &mut egui::Ui, l: &str, v: &mut f64, pct: bool| {
                            ui.label(RichText::new(l).color(muted()));
                            ch |= if pct { percent(ui, v).changed() } else { money(ui, v).changed() };
                            ui.end_row();
                        };
                        row(ui, "Abattement micro-BNC", &mut t.micro_bnc_allowance, true);
                        row(ui, "Abattement minimum", &mut t.micro_bnc_allowance_min, false);
                        row(ui, "Plafond micro-BNC", &mut t.micro_bnc_threshold, false);
                        row(ui, "Majoration de l’assiette", &mut t.social_base_markup, true);
                        row(ui, "PASS (plafond Sécu)", &mut t.pass, false);
                        row(ui, "Vieillesse plafonnée (net)", &mut t.vieillesse_plafonnee, true);
                        row(ui, "Vieillesse déplafonnée (net)", &mut t.vieillesse_deplafonnee, true);
                        row(ui, "CSG", &mut t.csg, true);
                        row(ui, "CRDS", &mut t.crds, true);
                        row(ui, "Formation professionnelle", &mut t.cfp, true);
                        row(ui, "RAAP", &mut t.raap_rate, true);
                        row(ui, "RAAP taux réduit", &mut t.raap_reduced_rate, true);
                        row(ui, "Plafond du taux réduit RAAP", &mut t.raap_reduced_ceiling, false);
                        row(ui, "Seuil d’affiliation RAAP", &mut t.raap_affiliation_threshold, false);
                        row(ui, "Ton taux d’impôt (prélèvement à la source)", &mut t.income_tax_rate, true);
                    });
                    ui.horizontal(|ui| {
                        ch |= toggle(ui, &mut t.raap_enabled).changed();
                        ui.label("Compter la RAAP dans le prix des pièces");
                    });
                    ui.add_space(6.0);
                    if ui.small_button("Revenir aux valeurs 2026").clicked() {
                        let simple = (t.simple_mode, t.simple_urssaf_rate, t.simple_income_tax_rate, t.income_tax_rate);
                        *t = TaxSettings::default();
                        (t.simple_mode, t.simple_urssaf_rate, t.simple_income_tax_rate, t.income_tax_rate) = simple;
                        ch = true;
                    }
                    ui.label(RichText::new("Sources : urssaf.fr (taux artistes-auteurs 2026), ircec.fr (RAAP), impots.gouv.fr (micro-BNC).").size(10.5).color(faint()));
                }),
                _ => {
                    card(ui, |ui| {
                        section(ui, "Dossier des données");
                        ui.label(RichText::new(store.dir.display().to_string()).monospace());
                        ui.label(
                            RichText::new("Pour synchroniser les deux Mac : ce dossier doit être dans Google Drive, et le même dossier doit être choisi sur l’autre Mac. Chaque modification part en quelques secondes ; l’autre Mac la récupère toute seule.")
                                .color(muted()),
                        );
                        if !store.others.is_empty() {
                            ui.label(RichText::new(format!("{} Ouvert aussi sur : {}", icon::LINK, store.others.iter().map(|o| o.device.clone()).collect::<Vec<_>>().join(", "))).color(green()));
                        }
                        ui.horizontal(|ui| {
                            if ghost(ui, format!("{} Afficher dans le Finder", icon::FOLDER_OPEN)).clicked() {
                                actions.push(Action::RevealData);
                            }
                            if ghost(ui, format!("{} Changer de dossier…", icon::ARROWS_CLOCKWISE)).clicked() {
                                actions.push(Action::ChangeFolder);
                            }
                        });
                        ui.label(RichText::new(format!("Ce Mac : {}", store.device)).size(10.5).color(faint()));
                    });
                    ui.add_space(10.0);
                    card(ui, |ui| {
                        section(ui, "Sauvegardes");
                        ui.label(RichText::new("Une copie de tout est faite chaque jour sur ce Mac (60 derniers jours), en dehors de Google Drive.").color(muted()));
                        ui.horizontal(|ui| {
                            if ghost(ui, format!("{} Exporter une sauvegarde…", icon::DOWNLOAD_SIMPLE)).clicked() {
                                actions.push(Action::ExportBackup);
                            }
                            if ghost(ui, format!("{} Restaurer…", icon::ARROW_COUNTER_CLOCKWISE)).clicked() {
                                actions.push(Action::RestoreBackup);
                            }
                        });
                        section(ui, "Ancienne application");
                        ui.label(RichText::new("Reprendre les clients, devis, factures et infos de « Devis & Factures ». Rien n’est effacé, les doublons sont fusionnés.").color(muted()));
                        ui.horizontal(|ui| {
                            if let Some(path) = crate::legacy::default_legacy_path() {
                                if ghost(ui, format!("{} Importer depuis ce Mac", icon::UPLOAD_SIMPLE)).clicked() {
                                    actions.push(Action::ImportLegacy(Some(path)));
                                }
                            }
                            if ghost(ui, format!("{} Choisir un fichier data.json…", icon::FILE)).clicked() {
                                actions.push(Action::ImportLegacy(None));
                            }
                        });
                    });
                }
            }
        });
    });
    if ch {
        store.profile = p;
        store.touch_profile();
    }
}

fn image_slot(ui: &mut egui::Ui, slot: &mut Option<String>, ink: bool, ch: &mut bool) {
    ui.horizontal(|ui| {
        if let Some(b64) = slot.as_ref() {
            if let Some(img) = crate::pdf::decode_b64(Some(b64)) {
                let (w, h) = img.dimensions();
                let s = (160.0 / w as f32).min(60.0 / h as f32);
                let tex = ui.ctx().load_texture(
                    if ink { "sig-preview" } else { "logo-preview" },
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()),
                    egui::TextureOptions::LINEAR,
                );
                egui::Frame::new().fill(Color32::WHITE).corner_radius(CornerRadius::same(4)).inner_margin(Margin::same(6)).show(ui, |ui| {
                    ui.image((tex.id(), Vec2::new(w as f32 * s, h as f32 * s)));
                });
            }
        }
        ui.vertical(|ui| {
            if ui.button(format!("{} Choisir une image…", icon::IMAGE)).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_file() {
                    if let Ok(bytes) = std::fs::read(path) {
                        let bytes = if ink { crate::pdf::ink_only(&bytes) } else { bytes };
                        *slot = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
                        *ch = true;
                    }
                }
            }
            if ink {
                ui.label(RichText::new("Le fond blanc est retiré automatiquement.").size(10.5).color(faint()));
            }
            if slot.is_some() && ui.small_button("Retirer").clicked() {
                *slot = None;
                *ch = true;
            }
        });
    });
}
