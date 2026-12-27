//! Clients (CRM): list, contact card, history of devis and factures.

use eframe::egui::{self, Align, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;
use uuid::Uuid;

use super::theme::*;
use super::{matches, options_bar, Action, App};
use crate::fmt;
use crate::model::*;
use crate::store::Kind;

#[derive(Default)]
pub struct State {
    pub selected: Option<Uuid>,
    pub focus_name: bool,
    search: String,
    category: Option<String>,
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, clients: st, actions, .. } = app;
    let store = store.as_mut().unwrap();
    let vat = store.profile.vat.clone();

    let mut cats: Vec<String> = store.live_clients().map(|c| c.category.trim().to_string()).filter(|c| !c.is_empty()).collect();
    cats.sort();
    cats.dedup();

    let mut list: Vec<Client> = store
        .live_clients()
        .filter(|c| st.category.as_ref().map(|k| &c.category == k).unwrap_or(true))
        .filter(|c| st.search.is_empty() || matches(&format!("{} {} {} {}", c.name, c.contact, c.city, c.email), &st.search))
        .cloned()
        .collect();
    list.sort_by_key(|c| c.display_name().to_lowercase());
    if st.selected.map(|id| store.client(Some(id)).is_none()).unwrap_or(true) {
        st.selected = list.first().map(|c| c.id);
    }

    options_bar(ctx, "Clients", |ui| {
        if primary(ui, format!("{}  Nouveau client", icon::USER_PLUS)).clicked() {
            actions.push(Action::NewClient);
        }
        if let Some(id) = st.selected {
            ui.add_space(6.0);
            if ghost(ui, format!("{}  Nouveau devis pour ce client", icon::FILE_PLUS)).clicked() {
                actions.push(Action::NewDocument(DocKind::Devis, Some(id)));
            }
            if ghost(ui, format!("{}  Nouvelle facture", icon::RECEIPT)).clicked() {
                actions.push(Action::NewDocument(DocKind::Facture, Some(id)));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, icon::TRASH, "Supprimer le client").clicked() {
                    let name = store.client_name(Some(id));
                    actions.push(Action::AskDelete(Kind::Client, id, format!("le client « {name} »")));
                }
            });
        }
    });

    egui::SidePanel::left("client_list")
        .default_width(290.0)
        .width_range(220.0..=420.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, &format!("Clients · {}", list.len()));
            egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::MAGNIFYING_GLASS).color(faint()));
                    ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Nom, ville, e-mail…").desired_width(ui.available_width()));
                });
                if !cats.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.selectable_label(st.category.is_none(), RichText::new("Tous").size(11.0)).clicked() {
                            st.category = None;
                        }
                        for c in &cats {
                            if ui.selectable_label(st.category.as_ref() == Some(c), RichText::new(c).size(11.0)).clicked() {
                                st.category = Some(c.clone());
                            }
                        }
                    });
                }
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for c in &list {
                    let selected = st.selected == Some(c.id);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(rect, CornerRadius::ZERO, accent_dim());
                        p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), CornerRadius::ZERO, accent());
                    } else if resp.hovered() {
                        p.rect_filled(rect, CornerRadius::ZERO, hover());
                    }
                    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0_f32, border_soft()));
                    // Monogram.
                    let m = egui::pos2(rect.left() + 26.0, rect.center().y);
                    p.circle_filled(m, 14.0, monogram());
                    let initial: String = c.display_name().chars().next().map(|x| x.to_uppercase().collect()).unwrap_or_default();
                    p.text(m, egui::Align2::CENTER_CENTER, initial, FontId::proportional(12.0), brass());
                    p.text(egui::pos2(rect.left() + 48.0, rect.top() + 8.0), egui::Align2::LEFT_TOP, c.display_name(), FontId::proportional(12.5), fg());
                    let sub = [c.category.as_str(), c.city.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                    p.text(egui::pos2(rect.left() + 48.0, rect.top() + 26.0), egui::Align2::LEFT_TOP, sub, FontId::proportional(10.5), muted());
                    if resp.clicked() {
                        st.selected = Some(c.id);
                    }
                }
                if list.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("Aucun client").color(faint())));
                }
            });
        });

    let Some(id) = st.selected else {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas())).show(ctx, |ui| {
            ui.centered_and_justified(|ui| ui.label(RichText::new(format!("{}\n\nAjoute ton premier client", icon::USERS)).size(15.0).color(faint())));
        });
        return;
    };
    let mut c = store.client(Some(id)).cloned().unwrap();
    let mut changed = false;

    // History on the right.
    egui::SidePanel::right("client_history")
        .default_width(360.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, "Historique");
            let mut docs: Vec<&Document> = store.live_docs().filter(|d| d.client_id == Some(id)).collect();
            docs.sort_by(|a, b| b.date.cmp(&a.date).then(b.seq.cmp(&a.seq)));
            let invoiced: f64 = docs.iter().filter(|d| d.kind == DocKind::Facture).map(|d| d.totals(&vat).ttc).sum();
            let paid: f64 = docs.iter().filter(|d| d.kind == DocKind::Facture && d.is_paid).map(|d| d.totals(&vat).ttc).sum();
            egui::Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        label(ui, "Facturé");
                        ui.label(RichText::new(fmt::euro(invoiced)).size(18.0).strong());
                    });
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        label(ui, "Payé");
                        ui.label(RichText::new(fmt::euro(paid)).size(18.0).strong().color(green()));
                    });
                });
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for d in docs {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::ZERO, panel_alt());
                    }
                    let p = ui.painter();
                    let ic = if d.kind == DocKind::Devis { icon::FILE_TEXT } else { icon::RECEIPT };
                    p.text(rect.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, ic, FontId::proportional(15.0), muted());
                    p.text(rect.left_top() + Vec2::new(36.0, 5.0), egui::Align2::LEFT_TOP, d.title(), FontId::proportional(12.0), fg());
                    let (sl, sc) = super::documents::status_of(d);
                    p.text(rect.left_top() + Vec2::new(36.0, 21.0), egui::Align2::LEFT_TOP, format!("{} · {}", fmt::date(d.date), sl), FontId::proportional(10.5), sc);
                    p.text(rect.right_center() - Vec2::new(12.0, 0.0), egui::Align2::RIGHT_CENTER, fmt::euro(d.totals(&vat).ttc), FontId::monospace(12.0), fg());
                    if resp.clicked() {
                        actions.push(Action::OpenDoc(d.id));
                    }
                }
            });
        });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(20))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(640.0));
            card(ui, |ui| {
                label(ui, "Nom / raison sociale");
                let r = ui.add(egui::TextEdit::singleline(&mut c.name).font(FontId::new(18.0, title_family())).desired_width(ui.available_width()).hint_text("Nom du client"));
                if st.focus_name {
                    r.request_focus();
                    st.focus_name = false;
                }
                changed |= r.changed();
                ui.add_space(4.0);
                ui.columns(2, |cols| {
                    changed |= text_field(&mut cols[0], "Contact (à l’attention de)", &mut c.contact);
                    cols[1].push_id("cat", |ui| {
                        label(ui, "Catégorie");
                        ui.horizontal(|ui| {
                            changed |= ui.add(egui::TextEdit::singleline(&mut c.category).hint_text("Galerie, particulier…").desired_width(ui.available_width() - 30.0)).changed();
                            ui.menu_button(icon::CARET_DOWN, |ui| {
                                for k in ["Galerie", "Particulier", "Entreprise", "Institution", "Collectionneur"].iter().map(|s| s.to_string()).chain(cats.iter().cloned()) {
                                    if ui.button(&k).clicked() {
                                        c.category = k;
                                        changed = true;
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    });
                });
            });
            ui.add_space(10.0);
            card(ui, |ui| {
                section(ui, "Adresse");
                changed |= text_field(ui, "Rue", &mut c.street);
                ui.columns(2, |cols| {
                    changed |= text_field(&mut cols[0], "Code postal", &mut c.postal_code);
                    changed |= text_field(&mut cols[1], "Ville", &mut c.city);
                });
                section(ui, "Coordonnées");
                ui.columns(2, |cols| {
                    changed |= text_field(&mut cols[0], "E-mail", &mut c.email);
                    changed |= text_field(&mut cols[1], "Téléphone", &mut c.phone);
                });
                changed |= text_field(ui, "SIRET (clients professionnels)", &mut c.siret);
            });
            ui.add_space(10.0);
            card(ui, |ui| {
                changed |= text_area(ui, "Notes", &mut c.notes, 5);
            });
        });
    });

    if changed {
        if let Some(x) = store.clients.iter_mut().find(|x| x.id == id) {
            *x = c;
        }
        store.touch(Kind::Client, id);
    }
}
