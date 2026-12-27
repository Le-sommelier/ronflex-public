//! The price playground ("Atelier des prix"): materials, time, sale channel and the
//! artiste-auteur charges, live — then saved as a product for devis and factures.

use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;
use uuid::Uuid;

use super::theme::*;
use super::{matches, options_bar, Action, App};
use crate::fmt;
use crate::model::*;
use crate::pricing::{self, Breakdown};
use crate::store::{Kind, Store};

#[derive(Clone)]
pub struct Variant {
    pub name: String,
    pub inputs: PriceInputs,
}

#[derive(Default)]
pub struct State {
    pub inputs: PriceInputs,
    pub product_id: Option<Uuid>,
    pub name: String,
    pub category: String,
    pub description: String,
    pub dimensions: String,
    pub target_net: f64,
    pub variants: Vec<Variant>,
    lib_search: String,
    save_open: bool,
    new_material: String,
}

impl State {
    pub fn reset(&mut self, store: &Store) {
        *self = State {
            inputs: PriceInputs {
                target_hourly: store.profile.default_hourly,
                vat_rate: store.profile.vat.rate_works,
                ..Default::default()
            },
            target_net: 300.0,
            ..Default::default()
        };
    }

    pub fn load_product(&mut self, p: &Product) {
        self.inputs = p.inputs.clone();
        self.inputs.price_ht = p.price_ht;
        self.product_id = Some(p.id);
        self.name = p.name.clone();
        self.category = p.category.clone();
        self.description = p.description.clone();
        self.dimensions = p.dimensions.clone();
        self.variants.clear();
    }
}

const C_GALLERY: Color32 = VIOLET;
const C_URSSAF: Color32 = Color32::from_rgb(0x4C, 0x8D, 0xF6);
const C_RAAP: Color32 = TEAL;
const C_TAX: Color32 = Color32::from_rgb(0xF2, 0xB8, 0x4B);
const C_MAT: Color32 = Color32::from_rgb(0xB0, 0x7A, 0x52);
const C_OTHER: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x93);
const C_NET: Color32 = Color32::from_rgb(0x4C, 0xC3, 0x8A);

fn parts(b: &Breakdown) -> Vec<(String, f64, Color32)> {
    vec![
        ("Galerie".into(), b.gallery, C_GALLERY),
        ("URSSAF".into(), b.urssaf, C_URSSAF),
        ("Retraite compl. (RAAP)".into(), b.raap, C_RAAP),
        ("Impôt sur le revenu".into(), b.income_tax, C_TAX),
        ("Matières".into(), b.materials, C_MAT),
        ("Autres frais".into(), b.other_costs, C_OTHER),
        ("Net pour toi".into(), b.net.max(0.0), C_NET),
    ]
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, atelier: st, actions, .. } = app;
    let store = store.as_mut().unwrap();
    let mut profile_changed = false;

    let editing = st.product_id.and_then(|id| store.products.iter().find(|p| p.id == id && !p.deleted)).map(|p| p.display_name().to_string());
    options_bar(ctx, "Atelier des prix", |ui| {
        match &editing {
            Some(n) => ui.label(RichText::new(format!("{} {n}", icon::PACKAGE)).color(brass())),
            None => ui.label(RichText::new("Nouveau calcul").color(muted())),
        };
        ui.add_space(8.0);
        if ghost(ui, format!("{}  Nouveau calcul", icon::PLUS)).clicked() {
            st.reset(store);
        }
        ui.menu_button(format!("{}  Ouvrir un produit", icon::FOLDER_OPEN), |ui| {
            ui.set_min_width(260.0);
            let mut ps: Vec<&Product> = store.live_products().collect();
            ps.sort_by_key(|p| p.display_name().to_lowercase());
            for p in ps {
                if ui.button(format!("{}   {}", p.display_name(), fmt::euro(p.price_ht))).clicked() {
                    st.load_product(p);
                    ui.close_menu();
                }
            }
            if store.live_products().next().is_none() {
                ui.label(RichText::new("Aucun produit enregistré").color(faint()));
            }
        });
        if ghost(ui, format!("{}  Figer en variante", icon::PUSH_PIN)).on_hover_text("Garde ce calcul de côté pour le comparer (comme les colonnes d’un tableur)").clicked() && st.variants.len() < 6 {
            let n = st.variants.len() + 1;
            st.variants.push(Variant { name: format!("Variante {n}"), inputs: st.inputs.clone() });
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if st.product_id.is_some() { "Mettre à jour le produit" } else { "Enregistrer comme produit" };
            if primary(ui, format!("{}  {label}", icon::PACKAGE)).clicked() {
                st.save_open = true;
            }
        });
    });

    // Left: materials library.
    egui::SidePanel::left("materials")
        .default_width(250.0)
        .width_range(210.0..=360.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, "Bibliothèque de matières");
            egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::MAGNIFYING_GLASS).color(faint()));
                    ui.add(egui::TextEdit::singleline(&mut st.lib_search).hint_text("Rechercher…").desired_width(ui.available_width()));
                });
                ui.label(RichText::new("Clique sur une matière pour l’ajouter à la recette.").size(10.5).color(faint()));
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut mats: Vec<Material> = store.live_materials().filter(|m| st.lib_search.is_empty() || matches(&m.name, &st.lib_search)).cloned().collect();
                mats.sort_by_key(|m| m.name.to_lowercase());
                for mut m in mats {
                    let mut edited = false;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::ZERO, hover());
                    }
                    ui.painter().text(rect.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, &m.name, FontId::proportional(12.5), fg());
                    ui.painter().text(
                        rect.right_center() - Vec2::new(34.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        format!("{} / {}", fmt::euro(m.unit_cost), m.unit),
                        FontId::proportional(11.0),
                        muted(),
                    );
                    let edit_rect = egui::Rect::from_center_size(rect.right_center() - Vec2::new(16.0, 0.0), Vec2::splat(20.0));
                    let edit = ui.interact(edit_rect, ui.id().with(("edit", m.id)), Sense::click());
                    ui.painter().text(edit_rect.center(), egui::Align2::CENTER_CENTER, icon::PENCIL_SIMPLE, FontId::proportional(13.0), if edit.hovered() { fg() } else { faint() });
                    let popup_id = ui.id().with(("pop", m.id));
                    if edit.clicked() {
                        ui.memory_mut(|mem| mem.toggle_popup(popup_id));
                    } else if resp.clicked() {
                        st.inputs.materials.push(MaterialLine {
                            name: m.name.clone(),
                            quantity: 1.0,
                            unit_cost: m.unit_cost,
                            unit: m.unit.clone(),
                            material_id: Some(m.id),
                            ..Default::default()
                        });
                    }
                    resp.on_hover_text("Ajouter à la recette");
                    egui::popup::popup_below_widget(ui, popup_id, &edit, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                        ui.set_min_width(220.0);
                        edited |= text_field(ui, "Nom", &mut m.name);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                label(ui, "Prix");
                                edited |= money(ui, &mut m.unit_cost).changed();
                            });
                            ui.vertical(|ui| {
                                label(ui, "Unité");
                                edited |= ui.add(egui::TextEdit::singleline(&mut m.unit).desired_width(80.0)).changed();
                            });
                        });
                        edited |= text_field(ui, "Fournisseur", &mut m.supplier);
                        ui.add_space(4.0);
                        if danger(ui, format!("{} Supprimer", icon::TRASH)).clicked() {
                            m.deleted = true;
                            edited = true;
                            ui.memory_mut(|mem| mem.close_popup());
                        }
                    });
                    if edited {
                        let id = m.id;
                        if let Some(x) = store.materials.iter_mut().find(|x| x.id == id) {
                            *x = m;
                        }
                        store.touch(Kind::Material, id);
                    }
                }
                ui.add_space(8.0);
                egui::Frame::new().inner_margin(Margin::symmetric(8, 0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut st.new_material).hint_text("Nouvelle matière").desired_width(ui.available_width() - 32.0));
                        if (icon_button(ui, icon::PLUS, "Ajouter à la bibliothèque").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))) && !st.new_material.trim().is_empty() {
                            store.add_material(Material { name: st.new_material.trim().to_string(), ..Default::default() });
                            st.new_material.clear();
                        }
                    });
                });
            });
        });

    // Right: recipe & parameters.
    egui::SidePanel::right("recipe")
        .default_width(380.0)
        .width_range(320.0..=520.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, "Propriétés de la pièce");
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    profile_changed |= properties(ui, st, store);
                });
            });
        });
    if profile_changed {
        store.touch_profile();
    }

    let tax = store.profile.tax.clone();
    let subject = store.profile.vat.subject_to_vat;
    let b = pricing::breakdown(&st.inputs, st.inputs.price_ht, &tax, subject);

    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(18))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(980.0));
            price_card(ui, st, &tax);
            ui.add_space(12.0);
            kpis(ui, &b, &st.inputs, subject);
            ui.add_space(12.0);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Où va l’argent").strong());
                    ui.label(RichText::new(format!("sur {} HT", fmt::euro(b.price_ht))).color(faint()));
                });
                ui.add_space(6.0);
                let ps = parts(&b);
                stacked_bar(ui, &ps, 26.0);
                ui.add_space(10.0);
                ui.columns(2, |cols| {
                    for (i, (l, v, c)) in ps.iter().enumerate() {
                        if *v <= 0.0 && i != ps.len() - 1 {
                            continue;
                        }
                        let col = &mut cols[if i < 4 { 0 } else { 1 }];
                        let shown = if i == ps.len() - 1 { b.net } else { *v };
                        legend_dot(col, *c, l, &fmt::euro2(shown));
                    }
                });
                ui.add_space(6.0);
                ui.separator();
                waterfall(ui, &b, &tax);
            });
            ui.add_space(12.0);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Ce qu’il te reste selon le prix").strong());
                    ui.label(RichText::new("survole la courbe").color(faint()));
                });
                ui.add_space(6.0);
                if let Some(p) = curve(ui, &st.inputs, &tax, subject) {
                    st.inputs.price_ht = p;
                }
            });
            ui.add_space(12.0);
            variants(ui, st, &tax, subject);
            ui.add_space(30.0);
        });
    });

    if st.save_open {
        save_dialog(ctx, st, store, actions);
    }
}

fn properties(ui: &mut egui::Ui, st: &mut State, store: &mut Store) -> bool {
    let mut profile_changed = false;
    let inputs = &mut st.inputs;

    section(ui, "Recette — matières premières");
    let mut remove = None;
    if inputs.materials.is_empty() {
        ui.label(RichText::new("Ajoute des matières depuis la bibliothèque à gauche.").color(faint()));
    }
    for (i, m) in inputs.materials.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 250.0).max(60.0);
            ui.add_sized([w, 22.0], egui::TextEdit::singleline(&mut m.name));
            ui.add_sized([52.0, 22.0], egui::DragValue::new(&mut m.quantity).speed(0.1).range(0.0..=10_000.0).max_decimals(2).prefix("× "));
            ui.add_sized([62.0, 22.0], egui::DragValue::new(&mut m.unit_cost).speed(0.5).range(0.0..=1_000_000.0).custom_formatter(|v, _| format!("{} €", fmt::number(v))).custom_parser(fmt::parse_number));
            ui.allocate_ui_with_layout(Vec2::new(54.0, 22.0), Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(fmt::euro(m.cost())).color(muted()));
            });
            if ui.add(egui::Button::new(RichText::new(icon::X).color(faint())).frame(false)).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        inputs.materials.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.small_button(format!("{} ligne libre", icon::PLUS)).clicked() {
            inputs.materials.push(MaterialLine { name: "Matière".into(), ..Default::default() });
        }
        let has_lib = inputs.materials.iter().any(|m| m.material_id.is_some());
        if has_lib && ui.small_button(format!("{} prix de la bibliothèque", icon::ARROWS_CLOCKWISE)).on_hover_text("Reprend les prix actuels de la bibliothèque").clicked() {
            for m in &mut inputs.materials {
                if let Some(lib) = m.material_id.and_then(|id| store.materials.iter().find(|x| x.id == id && !x.deleted)) {
                    m.unit_cost = lib.unit_cost;
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(fmt::euro(inputs.materials_cost())).strong().color(fg()));
            ui.label(RichText::new("Total").color(muted()));
        });
    });

    section(ui, "Autres frais pour cette pièce");
    ui.horizontal(|ui| {
        money(ui, &mut inputs.other_costs);
        ui.label(RichText::new("encadrement, transport, photos…").size(11.0).color(faint()));
    });

    section(ui, "Temps");
    egui::Grid::new("time").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new("Heures de travail").color(muted()));
        number(ui, &mut inputs.hours, " h", 0.25);
        ui.end_row();
        ui.label(RichText::new("Taux horaire visé").color(muted()));
        number(ui, &mut inputs.target_hourly, " €/h", 0.5);
        ui.end_row();
    });

    section(ui, "Vente");
    ui.horizontal(|ui| {
        for c in [SaleChannel::Direct, SaleChannel::Galerie] {
            if ui.selectable_label(inputs.channel == c, c.label()).clicked() {
                inputs.channel = c;
            }
        }
    });
    if inputs.channel == SaleChannel::Galerie {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Part de la galerie").color(muted()));
            ui.add(egui::Slider::new(&mut inputs.gallery_percent, 0.0..=70.0).suffix(" %").step_by(1.0));
        });
        let t = &mut store.profile.tax;
        ui.horizontal(|ui| {
            profile_changed |= toggle(ui, &mut t.contributions_on_full_price).changed();
            ui.label(RichText::new("Cotisations sur le prix total").color(fg()));
        });
        ui.label(
            RichText::new(if t.contributions_on_full_price {
                "La galerie vend en ton nom (dépôt-vente) : tes recettes sont le prix total et sa commission ne se déduit pas en micro-BNC. C’est le calcul prudent, à garder dans le doute."
            } else {
                "La galerie t’achète la pièce ou te reverse ta part : tes recettes sont seulement ta part."
            })
            .size(10.5)
            .color(faint()),
        );
    }
    if store.profile.vat.subject_to_vat {
        ui.horizontal(|ui| {
            ui.label(RichText::new("TVA sur la vente").color(muted()));
            for r in [5.5, 10.0, 20.0] {
                if ui.selectable_label((inputs.vat_rate - r).abs() < 1e-9, fmt::percent(r)).clicked() {
                    inputs.vat_rate = r;
                }
            }
        });
    }

    section(ui, "Cotisations & impôt");
    let t = &mut store.profile.tax;
    ui.horizontal(|ui| {
        if ui.selectable_label(t.simple_mode, "Simple (mes taux)").clicked() {
            t.simple_mode = true;
            profile_changed = true;
        }
        if ui.selectable_label(!t.simple_mode, "Détaillé (règles 2026)").clicked() {
            t.simple_mode = false;
            profile_changed = true;
        }
    });
    if t.simple_mode {
        egui::Grid::new("simple").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("URSSAF").color(muted()));
            profile_changed |= percent(ui, &mut t.simple_urssaf_rate).changed();
            ui.end_row();
            ui.label(RichText::new("Impôt sur le revenu").color(muted()));
            profile_changed |= percent(ui, &mut t.simple_income_tax_rate).changed();
            ui.end_row();
        });
        let d = pricing::Rates::detailed(t);
        ui.label(
            RichText::new(format!(
                "En % du prix, en mode simple. Pour comparaison, les règles 2026 donnent {} d’URSSAF et {} d’impôt à ton taux de {}.",
                fmt::percent((d.urssaf * 1000.0).round() / 10.0),
                fmt::percent((d.income_tax * 1000.0).round() / 10.0),
                fmt::percent(t.income_tax_rate)
            ))
            .size(10.5)
            .color(faint()),
        );
        if ui.small_button("Utiliser les taux 2026").clicked() {
            t.simple_urssaf_rate = (d.urssaf * 1000.0).round() / 10.0;
            t.simple_income_tax_rate = (d.income_tax * 1000.0).round() / 10.0;
            profile_changed = true;
        }
    } else {
        let d = pricing::Rates::detailed(t);
        ui.label(
            RichText::new(format!(
                "Micro-BNC : abattement {} puis +{} → assiette {} du prix. Cotisations URSSAF {} de l’assiette, soit {} du prix.",
                fmt::percent(t.micro_bnc_allowance),
                fmt::percent(t.social_base_markup),
                fmt::percent(((1.0 - t.micro_bnc_allowance / 100.0) * (1.0 + t.social_base_markup / 100.0) * 1000.0).round() / 10.0),
                fmt::percent(t.vieillesse_plafonnee + t.vieillesse_deplafonnee + t.csg + t.crds + t.cfp),
                fmt::percent((d.urssaf * 1000.0).round() / 10.0),
            ))
            .size(10.5)
            .color(faint()),
        );
        egui::Grid::new("detailed").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("Ton taux d’impôt").color(muted()));
            profile_changed |= percent(ui, &mut t.income_tax_rate).on_hover_text("Le taux de prélèvement à la source de ton avis d’impôt").changed();
            ui.end_row();
            ui.label(RichText::new("Retraite RAAP (8 %)").color(muted()));
            profile_changed |= toggle(ui, &mut t.raap_enabled).changed();
            ui.end_row();
        });
        ui.label(RichText::new("Tous les taux se règlent dans Mes infos → Taux.").size(10.5).color(faint()));
    }
    profile_changed
}

fn price_card(ui: &mut egui::Ui, st: &mut State, tax: &TaxSettings) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("PRIX DE VENTE HT").size(10.0).color(muted()));
                let r = ui.add(
                    egui::DragValue::new(&mut st.inputs.price_ht)
                        .speed(5.0)
                        .range(0.0..=1_000_000.0)
                        .custom_formatter(|v, _| format!("{} €", fmt::number(v)))
                        .custom_parser(fmt::parse_number),
                );
                let _ = r;
            });
            ui.add_space(10.0);
            let max = [
                st.inputs.price_ht * 1.6,
                pricing::price_for_time(&st.inputs, tax).unwrap_or(0.0) * 1.5,
                2000.0,
            ]
            .into_iter()
            .fold(0.0, f64::max);
            ui.style_mut().spacing.slider_width = (ui.available_width() - 120.0).max(120.0);
            ui.add(egui::Slider::new(&mut st.inputs.price_ht, 0.0..=max).show_value(false).step_by(5.0));
            if ui.small_button("Arrondir").on_hover_text("Prix « propre » : au 5, 10, 50 ou 100 € supérieur").clicked() {
                st.inputs.price_ht = pricing::nice_price(st.inputs.price_ht);
            }
        });
        ui.add_space(8.0);
        {
            let mut apply = None;
            ui.columns(2, |cols| {
            if let Some(p) = pricing::break_even(&st.inputs, tax) {
                let ui = &mut cols[0];
                suggestion(ui, icon::SCALES, "Prix plancher", "0 € net, tu rentres juste dans tes frais", p, &mut apply);
            }
            let ui = &mut cols[1];
            if st.inputs.hours <= 0.0 {
                egui::Frame::new().fill(panel_alt()).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(format!("{}  Indique ton temps de travail pour voir le prix qui le paie.", icon::CLOCK)).color(faint()));
                });
            }
            if st.inputs.hours > 0.0 {
                if let Some(p) = pricing::price_for_time(&st.inputs, tax) {
                    suggestion(
                        ui,
                        icon::CLOCK,
                        "Payer ton temps",
                        &format!("{} h × {} net", fmt::number(st.inputs.hours), fmt::euro(st.inputs.target_hourly)),
                        p,
                        &mut apply,
                    );
                }
            }
            });
            ui.add_space(6.0);
            egui::Frame::new().fill(panel_alt()).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::TARGET).color(brass()));
                    ui.label(RichText::new("Je veux gagner").color(muted()));
                    money(ui, &mut st.target_net);
                    ui.label(RichText::new("net →").color(muted()));
                    if let Some(p) = pricing::price_for_net(&st.inputs, st.target_net, tax) {
                        ui.label(RichText::new(fmt::euro(pricing::nice_price(p))).strong().color(fg()));
                        if ui.small_button("Appliquer").clicked() {
                            apply = Some(p);
                        }
                    } else {
                        ui.label(RichText::new("impossible").color(red()));
                    }
                });
            });
            if let Some(p) = apply {
                st.inputs.price_ht = pricing::nice_price(p);
            }
        }
    });
}

fn suggestion(ui: &mut egui::Ui, ic: &str, title: &str, sub: &str, price: f64, apply: &mut Option<f64>) {
    egui::Frame::new().fill(panel_alt()).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic).color(brass()));
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{title} : {}", fmt::euro(pricing::nice_price(price)))).strong());
                ui.label(RichText::new(sub).size(10.5).color(faint()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Appliquer").clicked() {
                    *apply = Some(price);
                }
            });
        });
    });
}

fn kpis(ui: &mut egui::Ui, b: &Breakdown, i: &PriceInputs, subject: bool) {
    let hourly = b.hourly_net.map(|h| format!("{}/h", fmt::euro(h))).unwrap_or_else(|| "—".into());
    let hourly_sub = if i.hours > 0.0 { format!("objectif {}/h", fmt::euro(i.target_hourly)) } else { "indique ton temps".into() };
    let mut tiles: Vec<(&str, String, Color32, String)> = vec![
        ("Net pour toi", fmt::euro(b.net), if b.net >= 0.0 { green() } else { red() }, format!("{} du prix HT", fmt::percent((b.net_ratio() * 100.0).round()))),
        ("Taux horaire net", hourly, brass(), hourly_sub),
        ("Marge brute", fmt::euro(b.gross_margin), accent(), "prix − matières − galerie".into()),
        ("Charges", fmt::euro(b.urssaf + b.raap + b.income_tax), orange(), "URSSAF + retraite + impôt".into()),
    ];
    if subject {
        tiles.push(("Prix TTC", fmt::euro(b.price_ttc), muted(), format!("TVA {}", fmt::euro(b.vat))));
    }
    let per_row = if ui.available_width() < 720.0 { 2 } else { tiles.len() };
    let w = (ui.available_width() - (per_row as f32 - 1.0) * 8.0) / per_row as f32;
    for row in tiles.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (l, v, c, sub) in row {
                kpi(ui, w, l, v, *c, sub);
            }
        });
        ui.add_space(8.0);
    }
}

fn waterfall(ui: &mut egui::Ui, b: &Breakdown, tax: &TaxSettings) {
    egui::Grid::new("waterfall").num_columns(2).spacing([30.0, 3.0]).show(ui, |ui| {
        let row = |ui: &mut egui::Ui, l: &str, v: f64, strong: bool, color: Color32| {
            ui.label(if strong { RichText::new(l).strong() } else { RichText::new(l).color(muted()) });
            ui.allocate_ui_with_layout(Vec2::new(110.0, 18.0), Layout::right_to_left(Align::Center), |ui| {
                let t = RichText::new(fmt::euro2(v)).color(color);
                ui.label(if strong { t.strong() } else { t });
            });
            ui.end_row();
        };
        row(ui, "Prix de vente HT", b.price_ht, true, fg());
        if b.gallery > 0.0 {
            row(ui, "− commission galerie", -b.gallery, false, C_GALLERY);
            row(ui, "= ce que tu encaisses", b.receipts, true, fg());
        }
        let base_note = if (b.contribution_base - b.price_ht).abs() > 0.005 { " (sur ta part)" } else { "" };
        row(ui, &format!("− URSSAF{base_note}"), -b.urssaf, false, C_URSSAF);
        if b.raap > 0.0 {
            row(ui, "− retraite complémentaire RAAP", -b.raap, false, C_RAAP);
        }
        row(ui, "− impôt sur le revenu", -b.income_tax, false, C_TAX);
        row(ui, "− matières", -b.materials, false, C_MAT);
        if b.other_costs > 0.0 {
            row(ui, "− autres frais", -b.other_costs, false, C_OTHER);
        }
        row(ui, "= net pour toi", b.net, true, amount_color(b.net));
    });
    let _ = tax;
}

/// Net as a function of the price; click to set the price.
fn curve(ui: &mut egui::Ui, i: &PriceInputs, tax: &TaxSettings, subject: bool) -> Option<f64> {
    let even = pricing::break_even(i, tax).unwrap_or(0.0);
    let time = pricing::price_for_time(i, tax).unwrap_or(0.0);
    let max_p = [i.price_ht * 1.6, even * 3.0, time * 1.4, 500.0].into_iter().fold(0.0, f64::max);
    let net_at = |p: f64| pricing::breakdown(i, p, tax, subject).net;
    let (min_n, max_n) = (net_at(0.0).min(0.0), net_at(max_p).max(1.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 210.0), Sense::click_and_drag());
    let plot = rect.shrink2(Vec2::new(46.0, 16.0)).translate(Vec2::new(16.0, -4.0));
    let p = ui.painter_at(rect);
    let x = |price: f64| plot.left() + (price / max_p) as f32 * plot.width();
    let y = |net: f64| plot.bottom() - ((net - min_n) / (max_n - min_n)) as f32 * plot.height();

    // Grid.
    for k in 0..=4 {
        let v = min_n + (max_n - min_n) * k as f64 / 4.0;
        let yy = y(v);
        p.hline(plot.x_range(), yy, Stroke::new(1.0_f32, border_soft()));
        p.text(egui::pos2(plot.left() - 6.0, yy), egui::Align2::RIGHT_CENTER, super::dashboard::compact(v), FontId::proportional(10.0), faint());
    }
    for k in 0..=4 {
        let v = max_p * k as f64 / 4.0;
        p.text(egui::pos2(x(v), plot.bottom() + 4.0), egui::Align2::CENTER_TOP, fmt::euro(v.round()), FontId::proportional(10.0), faint());
    }
    p.hline(plot.x_range(), y(0.0), Stroke::new(1.0_f32, zero_line()));

    // Curve (piecewise linear: two points suffice, but sample for safety).
    let pts: Vec<egui::Pos2> = (0..=60).map(|k| max_p * k as f64 / 60.0).map(|pp| egui::pos2(x(pp), y(net_at(pp)))).collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, green())));

    let marker = |price: f64, color: Color32, text: &str| {
        if price <= 0.0 || price > max_p {
            return;
        }
        let xx = x(price);
        p.vline(xx, plot.y_range(), Stroke::new(1.0_f32, color.gamma_multiply(0.5)));
        p.text(egui::pos2(xx + 4.0, plot.top() + 2.0), egui::Align2::LEFT_TOP, text, FontId::proportional(10.0), color);
    };
    marker(even, muted(), "plancher");
    if i.hours > 0.0 {
        marker(time, brass(), "ton temps payé");
    }
    let cx = x(i.price_ht);
    let cy = y(net_at(i.price_ht));
    p.circle_filled(egui::pos2(cx, cy), 5.0, ring());
    p.circle_stroke(egui::pos2(cx, cy), 8.0, Stroke::new(1.5_f32, accent()));

    if let Some(pos) = resp.hover_pos() {
        if plot.x_range().contains(pos.x) {
            let price = ((pos.x - plot.left()) / plot.width()) as f64 * max_p;
            let n = net_at(price);
            p.vline(pos.x, plot.y_range(), Stroke::new(1.0_f32, faint().gamma_multiply(0.5)));
            p.circle_filled(egui::pos2(pos.x, y(n)), 3.5, green());
            let txt = format!("{} HT → {} net", fmt::euro(price.round()), fmt::euro(n.round()));
            let g = p.layout_no_wrap(txt, FontId::proportional(11.0), fg());
            let at = egui::pos2((pos.x + 10.0).min(rect.right() - g.size().x - 8.0), y(n) - 26.0);
            p.rect_filled(egui::Rect::from_min_size(at - Vec2::new(6.0, 3.0), g.size() + Vec2::new(12.0, 6.0)), CornerRadius::same(4), tooltip_bg());
            p.galley(at, g, fg());
            if resp.clicked() || resp.dragged() {
                return Some((price / 5.0).round() * 5.0);
            }
        }
    }
    None
}

fn variants(ui: &mut egui::Ui, st: &mut State, tax: &TaxSettings, subject: bool) {
    card(ui, |ui| {
        ui.label(RichText::new("Comparer des variantes").strong());
        ui.label(RichText::new("Fige le calcul en cours avec « Figer en variante », puis change le prix, la galerie, les matières… pour comparer côte à côte.").color(faint()));
        ui.add_space(6.0);
        let mut cols: Vec<(String, PriceInputs, bool)> = st.variants.iter().map(|v| (v.name.clone(), v.inputs.clone(), false)).collect();
        cols.push(("Actuel".into(), st.inputs.clone(), true));
        let bs: Vec<Breakdown> = cols.iter().map(|(_, i, _)| pricing::breakdown(i, i.price_ht, tax, subject)).collect();
        let mut load = None;
        let mut remove = None;
        egui::ScrollArea::horizontal().show(ui, |ui| {
            egui::Grid::new("variants").striped(true).spacing([18.0, 5.0]).min_col_width(90.0).show(ui, |ui| {
                ui.label("");
                for (k, (n, _, current)) in cols.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(n).strong().color(if *current { accent() } else { fg() }));
                        if !current {
                            if icon_button(ui, icon::ARROW_SQUARE_OUT, "Recharger cette variante").clicked() {
                                load = Some(k);
                            }
                            if icon_button(ui, icon::X, "Retirer").clicked() {
                                remove = Some(k);
                            }
                        }
                    });
                }
                ui.end_row();
                let rows: Vec<(&str, Box<dyn Fn(&Breakdown, &PriceInputs) -> String>)> = vec![
                    ("Prix HT", Box::new(|b, _| fmt::euro(b.price_ht))),
                    ("Vente", Box::new(|_, i| match i.channel {
                        SaleChannel::Direct => "Directe".to_string(),
                        SaleChannel::Galerie => format!("Galerie {}", fmt::percent(i.gallery_percent)),
                    })),
                    ("Galerie", Box::new(|b, _| fmt::euro(b.gallery))),
                    ("URSSAF + retraite", Box::new(|b, _| fmt::euro(b.urssaf + b.raap))),
                    ("Impôt", Box::new(|b, _| fmt::euro(b.income_tax))),
                    ("Matières + frais", Box::new(|b, _| fmt::euro(b.materials + b.other_costs))),
                    ("Net pour toi", Box::new(|b, _| fmt::euro(b.net))),
                    ("Net / heure", Box::new(|b, _| b.hourly_net.map(fmt::euro).unwrap_or_else(|| "—".into()))),
                ];
                for (label_text, f) in rows {
                    ui.label(RichText::new(label_text).color(muted()));
                    for (k, (_, i, _)) in cols.iter().enumerate() {
                        let s = f(&bs[k], i);
                        let strong = label_text == "Net pour toi";
                        ui.label(if strong { RichText::new(s).strong().color(amount_color(bs[k].net)) } else { RichText::new(s).monospace() });
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(k) = load {
            st.inputs = st.variants[k].inputs.clone();
        }
        if let Some(k) = remove {
            st.variants.remove(k);
        }
    });
}

fn save_dialog(ctx: &egui::Context, st: &mut State, store: &mut Store, actions: &mut Vec<Action>) {
    let mut close = false;
    egui::Modal::new(egui::Id::new("save_product")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new(format!("{}  {}", icon::PACKAGE, if st.product_id.is_some() { "Mettre à jour le produit" } else { "Enregistrer comme produit" })).size(16.0).strong());
        ui.label(RichText::new(format!("Prix de vente : {} HT", fmt::euro(st.inputs.price_ht))).color(brass()));
        ui.add_space(6.0);
        text_field(ui, "Nom (titre sur le devis)", &mut st.name);
        label(ui, "Catégorie");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.category).desired_width(200.0).hint_text("Luminaires, sculptures…"));
            let mut cats: Vec<String> = store.live_products().map(|p| p.category.clone()).filter(|c| !c.is_empty()).collect();
            cats.sort();
            cats.dedup();
            if !cats.is_empty() {
                ui.menu_button(icon::CARET_DOWN, |ui| {
                    for c in cats {
                        if ui.button(&c).clicked() {
                            st.category = c;
                            ui.close_menu();
                        }
                    }
                });
            }
        });
        text_field(ui, "Description (ligne de détail sur le devis)", &mut st.description);
        text_field(ui, "Dimensions", &mut st.dimensions);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let ok = !st.name.trim().is_empty();
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Enregistrer").color(Color32::WHITE).strong()).fill(accent())).clicked() {
                let existing = st.product_id.filter(|id| store.products.iter().any(|p| p.id == *id && !p.deleted));
                let id = match existing {
                    Some(id) => {
                        let p = store.products.iter_mut().find(|p| p.id == id).unwrap();
                        p.name = st.name.trim().to_string();
                        p.category = st.category.trim().to_string();
                        p.description = st.description.clone();
                        p.dimensions = st.dimensions.clone();
                        p.inputs = st.inputs.clone();
                        p.price_ht = st.inputs.price_ht;
                        store.touch(Kind::Product, id);
                        id
                    }
                    None => store.add_product(Product {
                        name: st.name.trim().to_string(),
                        category: st.category.trim().to_string(),
                        description: st.description.clone(),
                        dimensions: st.dimensions.clone(),
                        inputs: st.inputs.clone(),
                        price_ht: st.inputs.price_ht,
                        ..Default::default()
                    }),
                };
                st.product_id = Some(id);
                actions.push(Action::Toast(format!("Produit « {} » enregistré — disponible dans les devis et factures", st.name.trim()), false));
                close = true;
            }
            if ghost(ui, "Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        });
    });
    if close {
        st.save_open = false;
    }
}
