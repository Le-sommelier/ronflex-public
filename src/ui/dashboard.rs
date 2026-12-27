//! Tableau de bord: money in, money expected, quotes waiting, what to keep aside,
//! the TVA threshold, and quick actions.

use chrono::Datelike;
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;

use super::theme::*;
use super::{options_bar, Action, App, Screen};
use crate::fmt;
use crate::model::*;
use crate::tax;

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, actions, decl, .. } = app;
    let store = store.as_ref().unwrap();
    let year = decl.year();
    let vat = &store.profile.vat;
    let now = today();

    let docs: Vec<&Document> = store.live_docs().collect();
    let receipts = tax::receipts(&docs, year, vat, &|id| store.client_name(id), store.declaration(year));
    let cashed: f64 = receipts.iter().map(|r| r.amount).sum();
    let mut unpaid: Vec<&Document> = docs.iter().copied().filter(|d| d.kind == DocKind::Facture && !d.is_paid).collect();
    unpaid.sort_by_key(|d| d.due_date);
    let overdue: Vec<&Document> = unpaid.iter().copied().filter(|d| d.is_overdue(now)).collect();
    let mut pending: Vec<&Document> = docs.iter().copied().filter(|d| d.kind == DocKind::Devis && d.status == DevisStatus::Envoye).collect();
    pending.sort_by(|a, b| b.date.cmp(&a.date));
    let est = tax::estimate(cashed, &store.profile.tax);

    options_bar(ctx, "Tableau de bord", |ui| {
        ui.label(RichText::new("Année").color(muted()));
        decl.year_picker(ui, store);
    });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(20))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let first = store.profile.name.split_whitespace().next().unwrap_or("").to_string();
            let first = first.chars().next().map(|c| c.to_uppercase().collect::<String>() + &first.chars().skip(1).collect::<String>().to_lowercase()).unwrap_or_default();
            heading(ui, &if first.is_empty() { "Bonjour".to_string() } else { format!("Bonjour {first}") });
            ui.label(RichText::new(fmt::date_long(now)).color(faint()));
            ui.add_space(10.0);

            // Alerts.
            for (k, n) in store.duplicate_numbers() {
                alert(ui, orange(), &format!("Le numéro {} {n} est utilisé deux fois (créé sur les deux Mac en même temps ?). Ouvre l’un des deux et change son numéro.", k.label().to_lowercase()));
            }
            if !overdue.is_empty() {
                alert(ui, red(), &format!("{} facture(s) en retard pour {} — pense à relancer.", overdue.len(), fmt::euro(overdue.iter().map(|d| d.amount_due(vat)).sum())));
            }
            match tax::vat_state(cashed, vat) {
                tax::VatState::AboveBase | tax::VatState::AboveMax => alert(ui, red(), "Le seuil de franchise de TVA est dépassé : voir Déclarations."),
                tax::VatState::Franchise if cashed > vat.works_threshold * 0.8 => {
                    alert(ui, orange(), &format!("Tu approches du seuil de franchise de TVA ({}).", fmt::euro(vat.works_threshold)))
                }
                _ => {}
            }

            let w = (ui.available_width() - 4.0 * 10.0) / 5.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kpi(ui, w, &format!("Encaissé en {year}"), &fmt::euro(cashed), green(), &format!("{} encaissement(s)", receipts.len()));
                kpi(ui, w, "À encaisser", &fmt::euro(unpaid.iter().map(|d| d.amount_due(vat)).sum()), orange(), &format!("{} facture(s)", unpaid.len()));
                kpi(ui, w, "En retard", &fmt::euro(overdue.iter().map(|d| d.amount_due(vat)).sum()), red(), &format!("{} facture(s)", overdue.len()));
                kpi(ui, w, "Devis en attente", &fmt::euro(pending.iter().map(|d| d.totals(vat).ttc).sum()), accent(), &format!("{} devis envoyé(s)", pending.len()));
                kpi(ui, w, "À mettre de côté", &fmt::euro(est.to_set_aside()), brass(), "URSSAF + impôt estimés");
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                ui.label(RichText::new(format!("Encaissements {year} par mois")).strong());
                ui.add_space(6.0);
                let mut months = [0.0f64; 12];
                for r in &receipts {
                    months[r.date.month0() as usize] += r.amount;
                }
                month_chart(ui, &months, year == now.year(), now.month0() as usize);
            });
            ui.add_space(12.0);

            ui.columns(3, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(RichText::new(format!("{}  Actions rapides", icon::LIGHTNING)).strong());
                    ui.add_space(6.0);
                    let actions_list: [(&str, &str, Action); 6] = [
                        (icon::FILE_PLUS, "Nouveau devis", Action::NewDocument(DocKind::Devis, None)),
                        (icon::RECEIPT, "Nouvelle facture", Action::NewDocument(DocKind::Facture, None)),
                        (icon::USER_PLUS, "Nouveau client", Action::NewClient),
                        (icon::FLASK, "Calculer un prix", Action::NewProduct),
                        (icon::BANK, "Mes déclarations", Action::Go(Screen::Declarations)),
                        (icon::MAGNIFYING_GLASS, "Tout chercher  ⌘K", Action::Palette),
                    ];
                    egui::Grid::new("quick").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                        let bw = (ui.available_width() - 8.0) / 2.0;
                        for (k, (ic, l, a)) in actions_list.into_iter().enumerate() {
                            let b = egui::Button::new(RichText::new(format!("{ic}  {l}"))).min_size(Vec2::new(bw, 34.0)).fill(panel_alt());
                            if ui.add(b).clicked() {
                                actions.push(a);
                            }
                            if k % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                });
                card(&mut cols[1], |ui| {
                    ui.label(RichText::new("Factures à encaisser").strong());
                    ui.add_space(4.0);
                    if unpaid.is_empty() {
                        ui.label(RichText::new("Tout est payé.").color(faint()));
                    }
                    for d in unpaid.iter().take(7) {
                        doc_line(ui, store, d, actions, true);
                    }
                });
                card(&mut cols[2], |ui| {
                    ui.label(RichText::new("Devis en attente de réponse").strong());
                    ui.add_space(4.0);
                    if pending.is_empty() {
                        ui.label(RichText::new("Aucun devis envoyé en attente.").color(faint()));
                    }
                    for d in pending.iter().take(7) {
                        doc_line(ui, store, d, actions, false);
                    }
                });
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(RichText::new("Franchise de TVA").strong());
                    ui.label(RichText::new(format!("Seuil artistes-auteurs (œuvres et droits) : {} — majoré {}", fmt::euro(vat.works_threshold), fmt::euro(vat.works_threshold_max))).size(11.0).color(faint()));
                    ui.add_space(6.0);
                    gauge(ui, cashed, vat.works_threshold, vat.works_threshold_max);
                });
                card(&mut cols[1], |ui| {
                    ui.label(RichText::new("Plafond du micro-BNC").strong());
                    ui.label(RichText::new(format!("Au-delà de {} de recettes, passage à la déclaration contrôlée", fmt::euro(store.profile.tax.micro_bnc_threshold))).size(11.0).color(faint()));
                    ui.add_space(6.0);
                    gauge(ui, cashed, store.profile.tax.micro_bnc_threshold, store.profile.tax.micro_bnc_threshold);
                });
            });
        });
    });
}

fn alert(ui: &mut egui::Ui, color: Color32, text: &str) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.5)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{}  {text}", icon::WARNING)).color(fg()));
        });
    ui.add_space(8.0);
}

fn doc_line(ui: &mut egui::Ui, store: &crate::store::Store, d: &Document, actions: &mut Vec<Action>, facture: bool) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(4), panel_alt());
    }
    let p = ui.painter();
    p.text(rect.left_top() + Vec2::new(6.0, 3.0), egui::Align2::LEFT_TOP, format!("N° {} · {}", d.number(), store.client_name(d.client_id)), FontId::proportional(12.0), fg());
    let (sub, color) = if facture {
        let late = d.days_overdue(today());
        if late > 0 {
            (format!("en retard de {late} j"), red())
        } else {
            (format!("échéance {}", fmt::date(d.due_date)), faint())
        }
    } else {
        (format!("envoyé le {}", fmt::date(d.date)), faint())
    };
    p.text(rect.left_top() + Vec2::new(6.0, 19.0), egui::Align2::LEFT_TOP, sub, FontId::proportional(10.5), color);
    let amount = if facture { d.amount_due(&store.profile.vat) } else { d.totals(&store.profile.vat).ttc };
    p.text(rect.right_center() - Vec2::new(6.0, 0.0), egui::Align2::RIGHT_CENTER, fmt::euro(amount), FontId::monospace(12.0), fg());
    if resp.clicked() {
        actions.push(Action::OpenDoc(d.id));
    }
}

fn month_chart(ui: &mut egui::Ui, months: &[f64; 12], current_year: bool, current: usize) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 180.0), Sense::hover());
    let p = ui.painter_at(rect);
    let max = super::progression::nice_max(months.iter().cloned().fold(0.0, f64::max).max(100.0));
    let plot = egui::Rect::from_min_max(rect.min + Vec2::new(56.0, 6.0), rect.max - Vec2::new(4.0, 20.0));
    for k in 0..=3 {
        let v = max * k as f64 / 3.0;
        let y = plot.bottom() - (v / max) as f32 * plot.height();
        p.hline(plot.x_range(), y, Stroke::new(1.0_f32, border_soft()));
        p.text(egui::pos2(plot.left() - 6.0, y), egui::Align2::RIGHT_CENTER, compact(v), FontId::proportional(9.5), faint());
    }
    let bw = plot.width() / 12.0;
    for (i, v) in months.iter().enumerate() {
        let h = (v / max) as f32 * plot.height();
        let r = egui::Rect::from_min_max(
            egui::pos2(plot.left() + i as f32 * bw + bw * 0.18, plot.bottom() - h),
            egui::pos2(plot.left() + (i + 1) as f32 * bw - bw * 0.18, plot.bottom()),
        );
        let hovered = resp.hover_pos().map(|pp| pp.x >= plot.left() + i as f32 * bw && pp.x < plot.left() + (i + 1) as f32 * bw).unwrap_or(false);
        let color = if current_year && i == current { brass() } else if hovered { bar_hover() } else { accent() };
        if *v > 0.0 {
            p.rect_filled(r, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, color);
        }
        p.text(egui::pos2(r.center().x, plot.bottom() + 4.0), egui::Align2::CENTER_TOP, fmt::MONTHS_SHORT[i], FontId::proportional(9.5), if current_year && i == current { fg() } else { faint() });
        if hovered && *v > 0.0 {
            p.text(egui::pos2(r.center().x, r.top() - 4.0), egui::Align2::CENTER_BOTTOM, fmt::euro(*v), FontId::proportional(10.5), fg());
        }
    }
}

fn gauge(ui: &mut egui::Ui, value: f64, threshold: f64, max: f64) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), field());
    let full = max.max(threshold).max(1.0);
    let ratio = (value / full).clamp(0.0, 1.0) as f32;
    let color = if value > threshold { red() } else if value > threshold * 0.8 { orange() } else { green() };
    p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * ratio, rect.height())), CornerRadius::same(6), color);
    if max > threshold {
        let x = rect.left() + (threshold / full) as f32 * rect.width();
        p.vline(x, rect.y_range().expand(3.0), Stroke::new(1.5_f32, fg()));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(fmt::euro(value)).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(format!("{} % du seuil", fmt::number((value / threshold.max(1.0) * 100.0).round()))).color(muted()));
        });
    });
}

/// "12 k€", "1,2 M€" for chart axes.
pub fn compact(v: f64) -> String {
    if v.abs() >= 1_000_000.0 {
        format!("{} M€", fmt::number((v / 100_000.0).round() / 10.0))
    } else if v.abs() >= 10_000.0 {
        format!("{} k€", fmt::number((v / 1000.0).round()))
    } else {
        fmt::euro(v.round())
    }
}
