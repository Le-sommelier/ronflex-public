//! Help with the yearly declarations of an artiste-auteur: URSSAF, impôts (2042-C-PRO),
//! RAAP, TVA threshold — with the figures to type in and a checklist.

use chrono::Datelike;
use eframe::egui::{self, Align, Layout, Margin, RichText};
use egui_phosphor::regular as icon;

use super::theme::*;
use super::{options_bar, Action, App, Screen};
use crate::export;
use crate::fmt;
use crate::model::*;
use crate::store::{Kind, Store};
use crate::tax;

#[derive(Default)]
pub struct State {
    year: Option<i32>,
}

impl State {
    pub fn year(&self) -> i32 {
        self.year.unwrap_or_else(|| today().year())
    }

    pub fn year_picker(&mut self, ui: &mut egui::Ui, store: &Store) {
        let mut y = self.year();
        egui::ComboBox::from_id_salt("year").width(80.0).selected_text(y.to_string()).show_ui(ui, |ui| {
            let mut years = store.years_with_activity();
            if !years.contains(&(today().year() - 1)) {
                years.push(today().year() - 1);
            }
            years.sort();
            years.reverse();
            for yy in years {
                ui.selectable_value(&mut y, yy, yy.to_string());
            }
        });
        self.year = Some(y);
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, decl: st, actions, .. } = app;
    let store = store.as_mut().unwrap();
    let year = st.year();

    let docs: Vec<&Document> = store.live_docs().collect();
    let receipts = tax::receipts(&docs, year, &store.profile.vat, &|id| store.client_name(id), store.declaration(year));
    drop(docs);
    let total: f64 = receipts.iter().map(|r| r.amount).sum();
    let est = tax::estimate(total, &store.profile.tax);
    let steps = tax::steps(year, &est, &store.profile.vat);

    options_bar(ctx, "Déclarations", |ui| {
        ui.label(RichText::new("Revenus de l’année").color(muted()));
        st.year_picker(ui, store);
        ui.label(RichText::new(format!("déclarés au printemps {}", year + 1)).color(faint()));
        ui.add_space(10.0);
        if ghost(ui, format!("{}  Livre des recettes (CSV)", icon::DOWNLOAD_SIMPLE)).clicked() {
            actions.push(Action::ExportReceipts(year));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button(format!("{} Taux utilisés", icon::GEAR)).clicked() {
                actions.push(Action::Go(Screen::Reglages));
            }
        });
    });

    let mut decl = store.declaration(year).cloned().unwrap_or_else(|| DeclarationYear { id: Store::declaration_id(year), year, ..Default::default() });
    let mut changed = false;

    egui::SidePanel::right("decl_side")
        .default_width(370.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, "Suivi de l’année");
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    section(ui, "Cotisations URSSAF déjà payées");
                    ui.label(RichText::new("Note les prélèvements de l’année (appels trimestriels, régularisation) pour voir ce qu’il reste à prévoir.").size(10.5).color(faint()));
                    changed |= payments(ui, "urssaf", &mut decl.urssaf_payments);
                    let paid: f64 = decl.urssaf_payments.iter().map(|p| p.amount).sum();
                    subtle_frame(ui, |ui| {
                        egui::Grid::new("left").num_columns(2).spacing([20.0, 3.0]).show(ui, |ui| {
                            ui.label(RichText::new("Estimé pour l’année").color(muted()));
                            ui.label(money_text(est.urssaf_total));
                            ui.end_row();
                            ui.label(RichText::new("Déjà payé").color(muted()));
                            ui.label(money_text(paid));
                            ui.end_row();
                            ui.label(RichText::new("Reste à prévoir").strong());
                            ui.label(RichText::new(fmt::euro(est.urssaf_total - paid)).strong().color(brass()));
                            ui.end_row();
                        });
                    });

                    section(ui, "Recettes encaissées hors de l’app");
                    ui.label(RichText::new("Ventes sans facture ici (marché, vente en ligne…) : elles comptent aussi dans tes recettes.").size(10.5).color(faint()));
                    changed |= payments(ui, "extra", &mut decl.extra_receipts);

                    section(ui, "Notes");
                    changed |= ui.add(egui::TextEdit::multiline(&mut decl.notes).desired_rows(4).desired_width(ui.available_width())).changed();

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!(
                            "{} Estimations à partir des taux de {} saisis dans Mes infos. Les montants officiels sont ceux calculés par l’URSSAF et les impôts : vérifie toujours sur leurs sites.",
                            icon::INFO,
                            store.profile.tax.reference_year
                        ))
                        .size(10.5)
                        .color(faint()),
                    );
                });
            });
        });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(18))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(980.0));
            let w = (ui.available_width() - 3.0 * 10.0) / 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kpi(ui, w, &format!("Recettes {year}"), &fmt::euro(total), green(), "encaissées dans l’année");
                kpi(ui, w, "Bénéfice micro-BNC", &fmt::euro(est.bnc), accent(), &format!("après abattement de {}", fmt::percent(store.profile.tax.micro_bnc_allowance)));
                kpi(ui, w, "Assiette URSSAF", &fmt::euro(est.social_base), VIOLET, &format!("BNC + {}", fmt::percent(store.profile.tax.social_base_markup)));
                kpi(ui, w, "À mettre de côté", &fmt::euro(est.to_set_aside()), brass(), "cotisations + impôt estimés");
            });
            ui.add_space(12.0);

            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(RichText::new("Cotisations URSSAF estimées").strong());
                    ui.add_space(4.0);
                    egui::Grid::new("contrib").num_columns(4).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                        for h in ["", "Base", "Taux", "Montant"] {
                            ui.label(RichText::new(h).size(10.5).color(faint()));
                        }
                        ui.end_row();
                        for c in &est.contributions {
                            ui.label(RichText::new(c.label).color(muted()));
                            ui.label(RichText::new(fmt::euro(c.base.round())).monospace());
                            ui.label(RichText::new(fmt::percent(c.rate)).monospace());
                            ui.label(money_text(c.amount));
                            ui.end_row();
                        }
                        ui.label(RichText::new("Total").strong());
                        ui.label("");
                        ui.label("");
                        ui.label(RichText::new(fmt::euro(est.urssaf_total)).strong());
                        ui.end_row();
                    });
                });
                card(&mut cols[1], |ui| {
                    ui.label(RichText::new("Autres montants").strong());
                    ui.add_space(4.0);
                    egui::Grid::new("others").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Retraite complémentaire RAAP").color(muted()));
                        ui.label(if est.raap_due { money_text(est.raap) } else { RichText::new("non due (sous le seuil)").color(faint()) });
                        ui.end_row();
                        ui.label(RichText::new(format!("Impôt sur le revenu (taux {})", fmt::percent(store.profile.tax.income_tax_rate))).color(muted()));
                        ui.label(money_text(est.income_tax));
                        ui.end_row();
                        ui.label(RichText::new("Franchise de TVA").color(muted()));
                        let (t, c) = match tax::vat_state(total, &store.profile.vat) {
                            tax::VatState::Franchise => ("dans la franchise", green()),
                            tax::VatState::AboveBase => ("seuil dépassé", orange()),
                            tax::VatState::AboveMax => ("seuil majoré dépassé", red()),
                            tax::VatState::Subject => ("assujetti", muted()),
                        };
                        ui.label(RichText::new(t).color(c));
                        ui.end_row();
                        ui.label(RichText::new("Plafond micro-BNC").color(muted()));
                        ui.label(if est.over_micro_threshold { RichText::new("dépassé").color(red()) } else { RichText::new("ok").color(green()) });
                        ui.end_row();
                    });
                });
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}  Pas à pas — revenus {year}", icon::LIST_CHECKS)).strong());
                    let done = steps.iter().filter(|s| decl.done.iter().any(|d| d == s.key)).count();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill(ui, &format!("{done} / {}", steps.len()), if done == steps.len() { green() } else { muted() });
                    });
                });
                ui.add_space(6.0);
                for s in &steps {
                    let mut done = decl.done.iter().any(|d| d == s.key);
                    egui::Frame::new().fill(panel_alt()).corner_radius(egui::CornerRadius::same(6)).inner_margin(Margin::same(12)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut done, "").changed() {
                                decl.done.retain(|d| d != s.key);
                                if done {
                                    decl.done.push(s.key.to_string());
                                }
                                changed = true;
                            }
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    let title = RichText::new(&s.title).strong();
                                    ui.label(if done { title.strikethrough().color(muted()) } else { title });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| pill(ui, &s.when, accent()));
                                });
                                ui.label(RichText::new(&s.body).color(muted()));
                                ui.horizontal(|ui| {
                                    if let Some((label_text, v)) = &s.figure {
                                        egui::Frame::new().fill(field()).corner_radius(egui::CornerRadius::same(4)).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
                                            ui.label(RichText::new(label_text).size(11.0).color(muted()));
                                            ui.label(RichText::new(fmt::number(v.round())).monospace().strong().color(brass()));
                                        });
                                        if ui.small_button(format!("{} Copier", icon::COPY)).on_hover_text("Copie le montant arrondi à l’euro").clicked() {
                                            ui.ctx().copy_text(format!("{}", v.round() as i64));
                                            actions.push(Action::Toast("Montant copié".into(), false));
                                        }
                                    }
                                    if let Some(url) = s.link {
                                        if ui.small_button(format!("{} Ouvrir le site", icon::ARROW_SQUARE_OUT)).clicked() {
                                            export::open_url(url);
                                        }
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Livre des recettes {year}")).strong());
                    ui.label(RichText::new("à conserver : date, client, nature et montant de chaque encaissement").color(faint()));
                });
                ui.add_space(4.0);
                if receipts.is_empty() {
                    ui.label(RichText::new("Aucun encaissement cette année. Une facture compte quand elle est marquée payée.").color(faint()));
                }
                egui::Grid::new("receipts").num_columns(5).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                    for h in ["Date", "N°", "Client", "Nature", "Montant"] {
                        ui.label(RichText::new(h).size(10.5).color(faint()));
                    }
                    ui.end_row();
                    for r in &receipts {
                        ui.label(fmt::date(r.date));
                        if let Some(id) = r.doc_id {
                            if ui.link(&r.number).clicked() {
                                actions.push(Action::OpenDoc(id));
                            }
                        } else {
                            ui.label(&r.number);
                        }
                        ui.label(&r.client);
                        let mut l = r.label.clone();
                        if l.chars().count() > 50 {
                            l = l.chars().take(49).collect::<String>() + "…";
                        }
                        ui.label(RichText::new(l).color(muted()));
                        ui.label(money_text(r.amount));
                        ui.end_row();
                    }
                });
            });
        });
    });

    if changed {
        let id = decl.id;
        match store.declarations.iter_mut().find(|d| d.id == id) {
            Some(d) => *d = decl,
            None => store.declarations.push(decl),
        }
        store.touch(Kind::Declaration, id);
    }
}

fn payments(ui: &mut egui::Ui, salt: &str, list: &mut Vec<Payment>) -> bool {
    let mut ch = false;
    let mut remove = None;
    egui::Grid::new(("pay", salt)).num_columns(4).spacing([6.0, 4.0]).show(ui, |ui| {
        for (i, p) in list.iter_mut().enumerate() {
            ch |= date(ui, (salt, p.id), &mut p.date);
            ch |= ui.add(egui::TextEdit::singleline(&mut p.label).hint_text("libellé").desired_width(110.0)).changed();
            ch |= money(ui, &mut p.amount).changed();
            if ui.add(egui::Button::new(RichText::new(icon::X).color(faint())).frame(false)).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        list.remove(i);
        ch = true;
    }
    if ui.small_button(format!("{} Ajouter", icon::PLUS)).clicked() {
        list.push(Payment::default());
        ch = true;
    }
    ch
}
