//! Products: the catalogue of pieces whose price was worked out in the Atelier.

use std::collections::HashMap;

use base64::Engine;
use eframe::egui::{self, CornerRadius, FontId, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;
use uuid::Uuid;

use super::theme::*;
use super::{matches, options_bar, Action, App};
use crate::fmt;
use crate::model::*;
use crate::pricing;
use crate::store::Kind;

#[derive(Default)]
pub struct State {
    pub selected: Option<Uuid>,
    search: String,
    category: Option<String>,
    thumbs: HashMap<Uuid, (usize, egui::TextureHandle)>,
}

fn thumb(ctx: &egui::Context, st: &mut State, p: &Product) -> Option<egui::TextureId> {
    let b64 = p.photo_b64.as_ref()?;
    if let Some((len, t)) = st.thumbs.get(&p.id) {
        if *len == b64.len() {
            return Some(t.id());
        }
    }
    let img = crate::pdf::decode_b64(Some(b64))?;
    let (w, h) = img.dimensions();
    let t = ctx.load_texture(format!("p{}", p.id), egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()), egui::TextureOptions::LINEAR);
    let id = t.id();
    st.thumbs.insert(p.id, (b64.len(), t));
    Some(id)
}

fn load_photo() -> Option<String> {
    let path = rfd::FileDialog::new().add_filter("Image", &["jpg", "jpeg", "png", "heic"]).pick_file()?;
    let img = image::open(path).ok()?;
    let img = img.thumbnail(700, 700);
    let mut out = vec![];
    img.to_rgb8().write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(out))
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, products: st, actions, .. } = app;
    let store = store.as_mut().unwrap();
    let tax = store.profile.tax.clone();
    let subject = store.profile.vat.subject_to_vat;

    let mut cats: Vec<String> = store.live_products().map(|p| p.category.trim().to_string()).filter(|c| !c.is_empty()).collect();
    cats.sort();
    cats.dedup();
    let mut list: Vec<Product> = store
        .live_products()
        .filter(|p| st.category.as_ref().map(|c| &p.category == c).unwrap_or(true))
        .filter(|p| st.search.is_empty() || matches(&format!("{} {} {}", p.name, p.category, p.description), &st.search))
        .cloned()
        .collect();
    list.sort_by_key(|p| (p.category.to_lowercase(), p.display_name().to_lowercase()));
    if st.selected.map(|id| !store.products.iter().any(|p| p.id == id && !p.deleted)).unwrap_or(false) {
        st.selected = None;
    }

    options_bar(ctx, "Produits", |ui| {
        if primary(ui, format!("{}  Nouveau produit", icon::FLASK)).on_hover_text("Ouvre l’Atelier des prix pour calculer le prix, puis l’enregistrer").clicked() {
            actions.push(Action::NewProduct);
        }
        ui.add_space(8.0);
        ui.label(RichText::new(icon::MAGNIFYING_GLASS).color(faint()));
        ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Rechercher…").desired_width(200.0));
        if !cats.is_empty() {
            if ui.selectable_label(st.category.is_none(), "Tous").clicked() {
                st.category = None;
            }
            for c in &cats {
                if ui.selectable_label(st.category.as_ref() == Some(c), c).clicked() {
                    st.category = Some(c.clone());
                }
            }
        }
    });

    if let Some(id) = st.selected {
        let mut p = store.products.iter().find(|p| p.id == id).cloned().unwrap();
        let mut changed = false;
        egui::SidePanel::right("product_inspector")
            .default_width(380.0)
            .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                panel_header(ui, "Propriétés du produit");
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                        if let Some(t) = thumb(ctx, st, &p) {
                            let w = ui.available_width();
                            ui.add(egui::Image::new((t, Vec2::new(w, w * 0.66))).corner_radius(CornerRadius::same(6)).maintain_aspect_ratio(true).fit_to_exact_size(Vec2::new(w, w * 0.66)));
                        }
                        ui.horizontal(|ui| {
                            if ui.small_button(format!("{} {}", icon::IMAGE, if p.photo_b64.is_some() { "Changer la photo" } else { "Ajouter une photo" })).clicked() {
                                if let Some(b) = load_photo() {
                                    p.photo_b64 = Some(b);
                                    changed = true;
                                }
                            }
                            if p.photo_b64.is_some() && ui.small_button("Retirer").clicked() {
                                p.photo_b64 = None;
                                changed = true;
                            }
                        });
                        changed |= text_field(ui, "Nom", &mut p.name);
                        changed |= text_field(ui, "Catégorie", &mut p.category);
                        changed |= text_field(ui, "Description (sur le devis)", &mut p.description);
                        changed |= text_field(ui, "Dimensions", &mut p.dimensions);
                        section(ui, "Prix");
                        ui.horizontal(|ui| {
                            label(ui, "Prix HT par défaut");
                            if money(ui, &mut p.price_ht).changed() {
                                p.inputs.price_ht = p.price_ht;
                                changed = true;
                            }
                        });
                        let b = pricing::breakdown(&p.inputs, p.price_ht, &tax, subject);
                        subtle_frame(ui, |ui| {
                            egui::Grid::new("pb").num_columns(2).spacing([20.0, 3.0]).show(ui, |ui| {
                                for (l, v) in [
                                    ("Matières", b.materials),
                                    ("Galerie", b.gallery),
                                    ("URSSAF + retraite", b.urssaf + b.raap),
                                    ("Impôt", b.income_tax),
                                ] {
                                    ui.label(RichText::new(l).color(muted()));
                                    ui.label(money_text(v));
                                    ui.end_row();
                                }
                                ui.label(RichText::new("Net pour toi").strong());
                                ui.label(RichText::new(fmt::euro(b.net)).strong().color(amount_color(b.net)));
                                ui.end_row();
                                if let Some(h) = b.hourly_net {
                                    ui.label(RichText::new("Par heure").color(muted()));
                                    ui.label(money_text(h));
                                    ui.end_row();
                                }
                            });
                        });
                        ui.label(RichText::new(format!("{} · {}", p.inputs.channel.label(), if p.inputs.hours > 0.0 { format!("{} h de travail", fmt::number(p.inputs.hours)) } else { "temps non renseigné".into() })).size(11.0).color(faint()));
                        section(ui, "Notes");
                        changed |= ui.add(egui::TextEdit::multiline(&mut p.notes).desired_rows(3).desired_width(ui.available_width())).changed();
                        ui.add_space(10.0);
                        if primary(ui, format!("{}  Ouvrir dans l’Atelier", icon::FLASK)).clicked() {
                            actions.push(Action::ProductToAtelier(id));
                        }
                        ui.add_space(4.0);
                        if ghost(ui, format!("{}  Nouveau devis avec ce produit", icon::FILE_PLUS)).clicked() {
                            actions.push(Action::ProductToNewDevis(id));
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ghost(ui, format!("{} Dupliquer", icon::COPY)).clicked() {
                                let mut copy = p.clone();
                                copy.id = Uuid::new_v4();
                                copy.name = format!("{} (copie)", p.name);
                                copy.created_at = now();
                                let nid = store.add_product(copy);
                                st.selected = Some(nid);
                            }
                            if danger(ui, format!("{} Supprimer", icon::TRASH)).clicked() {
                                actions.push(Action::AskDelete(Kind::Product, id, format!("le produit « {} »", p.display_name())));
                            }
                        });
                    });
                });
            });
        if changed {
            if let Some(x) = store.products.iter_mut().find(|x| x.id == id) {
                *x = p;
            }
            store.touch(Kind::Product, id);
        }
    }

    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(18))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if list.is_empty() {
                ui.add_space(80.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(icon::PACKAGE).size(42.0).color(faint()));
                    ui.label(RichText::new("Aucun produit pour l’instant").size(15.0).color(muted()));
                    ui.label(RichText::new("Calcule un prix dans l’Atelier, puis « Enregistrer comme produit ».").color(faint()));
                    ui.add_space(8.0);
                    if primary(ui, format!("{}  Ouvrir l’Atelier des prix", icon::FLASK)).clicked() {
                        actions.push(Action::NewProduct);
                    }
                });
                return;
            }
            let card_w = 220.0;
            let per_row = ((ui.available_width() + 12.0) / (card_w + 12.0)).floor().max(1.0) as usize;
            let mut current_cat: Option<String> = None;
            let mut row: Vec<Product> = vec![];
            let flush = |ui: &mut egui::Ui, row: &mut Vec<Product>, st: &mut State| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for p in row.drain(..) {
                        product_card(ui, st, &p, card_w, &tax, subject);
                    }
                });
                ui.add_space(12.0);
            };
            for p in list {
                let cat = if p.category.trim().is_empty() { "Sans catégorie".to_string() } else { p.category.clone() };
                if current_cat.as_ref() != Some(&cat) {
                    if !row.is_empty() {
                        flush(ui, &mut row, st);
                    }
                    ui.label(RichText::new(cat.to_uppercase()).size(10.5).color(faint()).strong());
                    ui.add_space(4.0);
                    current_cat = Some(cat);
                }
                row.push(p);
                if row.len() == per_row {
                    flush(ui, &mut row, st);
                }
            }
            if !row.is_empty() {
                flush(ui, &mut row, st);
            }
        });
    });
}

fn product_card(ui: &mut egui::Ui, st: &mut State, p: &Product, w: f32, tax: &TaxSettings, subject: bool) {
    let selected = st.selected == Some(p.id);
    let h = 230.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), panel());
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(if selected { 2.0_f32 } else { 1.0 }, if selected { accent() } else if resp.hovered() { border() } else { border_soft() }),
        egui::StrokeKind::Inside,
    );
    let img_rect = egui::Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(w - 16.0, 130.0));
    if let Some(t) = thumb(ui.ctx(), st, p) {
        egui::Image::new((t, img_rect.size())).corner_radius(CornerRadius::same(5)).paint_at(ui, img_rect);
    } else {
        let painter = ui.painter();
        painter.rect_filled(img_rect, CornerRadius::same(5), panel_alt());
        painter.text(img_rect.center(), egui::Align2::CENTER_CENTER, icon::PACKAGE, FontId::proportional(34.0), placeholder());
    }
    let painter = ui.painter();
    let mut name = p.display_name().to_string();
    if name.chars().count() > 28 {
        name = name.chars().take(27).collect::<String>() + "…";
    }
    painter.text(rect.left_top() + Vec2::new(12.0, 146.0), egui::Align2::LEFT_TOP, name, FontId::proportional(13.0), fg());
    painter.text(rect.left_top() + Vec2::new(12.0, 166.0), egui::Align2::LEFT_TOP, fmt::euro(p.price_ht), FontId::new(17.0, title_family()), fg());
    painter.text(rect.right_top() + Vec2::new(-12.0, 170.0), egui::Align2::RIGHT_TOP, "HT", FontId::proportional(10.0), faint());
    let b = pricing::breakdown(&p.inputs, p.price_ht, tax, subject);
    painter.text(
        rect.left_top() + Vec2::new(12.0, 194.0),
        egui::Align2::LEFT_TOP,
        format!("net {}", fmt::euro(b.net)),
        FontId::proportional(11.0),
        amount_color(b.net),
    );
    painter.text(rect.left_top() + Vec2::new(12.0, 210.0), egui::Align2::LEFT_TOP, p.inputs.channel.label(), FontId::proportional(10.5), faint());
    if resp.clicked() {
        st.selected = if selected { None } else { Some(p.id) };
    }
}
