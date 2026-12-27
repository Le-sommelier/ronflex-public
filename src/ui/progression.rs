//! Progression: revenue month by month, by quarter and by year, compared with the year
//! before, cumulative curves year after year, a yearly goal and the top clients.

use std::collections::BTreeMap;

use chrono::Datelike;
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;

use super::dashboard::compact;
use super::theme::*;
use super::{options_bar, App};
use crate::fmt;
use crate::model::*;
use crate::stats::{self, Granularity, Monthly, Period};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    Encaisse,
    Facture,
}

pub struct State {
    gran: Granularity,
    range: usize,
    metric: Metric,
    clients_year: Option<i32>,
}

impl Default for State {
    fn default() -> Self {
        State { gran: Granularity::Mois, range: 0, metric: Metric::Encaisse, clients_year: None }
    }
}

const RANGES: [(&str, Option<usize>); 3] = [("12 mois", Some(12)), ("24 mois", Some(24)), ("Tout", None)];

fn year_colors() -> [Color32; 5] {
    [brass(), accent(), VIOLET, TEAL, faint()]
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let App { store, progression: st, .. } = app;
    let store = store.as_mut().unwrap();
    let now = today();
    let end = (now.year(), now.month());

    let receipts = stats::receipts_by_month(store);
    let invoiced = stats::invoiced_by_month(store);

    options_bar(ctx, "Progression", |ui| {
        for (m, l) in [(Metric::Encaisse, "Encaissé"), (Metric::Facture, "Facturé")] {
            if ui.selectable_label(st.metric == m, l).on_hover_text(match m {
                Metric::Encaisse => "L’argent reçu, à la date du paiement (ce qui compte pour l’URSSAF et les impôts)",
                Metric::Facture => "Les factures émises, à leur date, payées ou non",
            }).clicked() {
                st.metric = m;
            }
        }
        ui.add_space(12.0);
        for g in Granularity::ALL {
            if ui.selectable_label(st.gran == g, g.label()).clicked() {
                st.gran = g;
            }
        }
        if st.gran != Granularity::Annee {
            ui.add_space(12.0);
            for (i, (l, _)) in RANGES.iter().enumerate() {
                if ui.selectable_label(st.range == i, *l).clicked() {
                    st.range = i;
                }
            }
        }
    });

    let series: &Monthly = if st.metric == Metric::Encaisse { &receipts } else { &invoiced };
    let count = match st.gran {
        Granularity::Mois => RANGES[st.range].1,
        Granularity::Trimestre => RANGES[st.range].1.map(|m| m / 3),
        Granularity::Annee => None,
    };
    let periods = stats::periods(series, st.gran, now, count);

    let ytd = stats::sum_range(series, (end.0, 1), end);
    let ytd_prev = stats::sum_range(series, (end.0 - 1, 1), (end.0 - 1, end.1));
    let ttm = stats::trailing_12(series, end);
    let ttm_prev = stats::trailing_12(series, stats::shift(end, -12));
    let best = series.iter().filter(|(k, _)| *k <= &end).max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|(k, v)| (*k, *v));
    let mut goal = store.profile.revenue_goal;
    let mut goal_changed = false;

    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas()).inner_margin(Margin::same(20))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let noun = if st.metric == Metric::Encaisse { "encaissé" } else { "facturé" };

            // KPIs.
            let w = (ui.available_width() - 4.0 * 10.0) / 5.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kpi(ui, w, &format!("{} à ce jour", end.0), &fmt::euro(ytd), green(), &growth_text(stats::growth(ytd, ytd_prev), &format!("vs {} à la même date", end.0 - 1)));
                kpi(ui, w, "12 derniers mois", &fmt::euro(ttm), accent(), &growth_text(stats::growth(ttm, ttm_prev), "vs les 12 mois d’avant"));
                kpi(ui, w, "Moyenne par mois", &fmt::euro((ttm / 12.0).round()), VIOLET, "sur les 12 derniers mois");
                let (bl, bv) = best.map(|((y, m), v)| (format!("{} {y}", fmt::MONTHS[m as usize - 1]), v)).unwrap_or(("—".into(), 0.0));
                kpi(ui, w, "Meilleur mois", &fmt::euro(bv), brass(), &bl);
                let goal_text = if goal > 0.0 {
                    format!("{} % de {}", fmt::number((ytd / goal * 100.0).round()), fmt::euro(goal))
                } else {
                    "fixe-le dans « Année après année »".into()
                };
                kpi(ui, w, &format!("Objectif {}", end.0), &if goal > 0.0 { fmt::euro((goal - ytd).max(0.0)) } else { "—".into() }, orange(), &if goal > 0.0 { format!("restant · {goal_text}") } else { goal_text });
            });
            ui.add_space(12.0);

            // Main chart.
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    let what = match st.gran {
                        Granularity::Mois => "par mois",
                        Granularity::Trimestre => "par trimestre",
                        Granularity::Annee => "par année",
                    };
                    ui.label(RichText::new(format!("Montant {noun} {what}")).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        legend_chip(ui, faint().gamma_multiply(0.5), "même période l’an dernier", st.gran != Granularity::Annee);
                        legend_chip(ui, accent(), "cette période", true);
                    });
                });
                ui.add_space(8.0);
                bars(ui, &periods, st.gran != Granularity::Annee);
            });
            ui.add_space(12.0);

            // Cumulative, year after year.
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}  Année après année", icon::TREND_UP)).strong());
                    ui.label(RichText::new(format!("cumul {noun} depuis janvier")).color(faint()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        goal_changed |= money(ui, &mut goal).on_hover_text("Montant à encaisser sur l’année (0 = pas d’objectif)").changed();
                        ui.label(RichText::new(format!("{} Objectif annuel", icon::FLAG_CHECKERED)).color(muted()));
                    });
                });
                ui.add_space(8.0);
                cumulative_chart(ui, series, end, goal);
            });
            ui.add_space(12.0);

            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(RichText::new("Bilan par année").strong());
                    ui.label(RichText::new("argent encaissé ; l’année en cours est comparée aux mêmes mois de l’an dernier ; « net estimé » = après URSSAF et impôt, avec tes taux").size(10.5).color(faint()));
                    ui.add_space(6.0);
                    year_table(ui, store, &receipts, end.0);
                });
                let years: Vec<i32> = {
                    let first = stats::first_month(&receipts).map(|f| f.0).unwrap_or(end.0);
                    (first..=end.0).rev().collect()
                };
                let cy = st.clients_year.filter(|y| years.contains(y)).unwrap_or(end.0);
                card(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  Meilleurs clients", icon::TROPHY)).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut y = cy;
                            egui::ComboBox::from_id_salt("clients_year").width(70.0).selected_text(y.to_string()).show_ui(ui, |ui| {
                                for yy in &years {
                                    ui.selectable_value(&mut y, *yy, yy.to_string());
                                }
                            });
                            st.clients_year = Some(y);
                        });
                    });
                    ui.add_space(6.0);
                    top_clients(ui, store, cy);
                });
            });
            ui.add_space(20.0);
        });
    });

    if goal_changed {
        store.profile.revenue_goal = goal.max(0.0);
        store.touch_profile();
    }
}

/// Rounds an axis maximum up so that its four gridlines fall on clean values.
pub fn nice_max(v: f64) -> f64 {
    let raw = v * 1.05 / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    step * 4.0
}

fn growth_text(g: Option<f64>, what: &str) -> String {
    match g {
        Some(p) if p >= 0.0 => format!("▲ +{} % {what}", fmt::number(p.round())),
        Some(p) => format!("▼ {} % {what}", fmt::number(p.round())),
        None => format!("pas de point de comparaison ({what})"),
    }
}

fn legend_chip(ui: &mut egui::Ui, c: Color32, text: &str, show: bool) {
    if !show {
        return;
    }
    ui.label(RichText::new(text).size(10.5).color(muted()));
    let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
    ui.painter().rect_filled(r.shrink(1.0), CornerRadius::same(2), c);
    ui.add_space(8.0);
}

fn tooltip(p: &egui::Painter, rect: egui::Rect, anchor: egui::Pos2, lines: &[(String, Color32)]) {
    let galleys: Vec<_> = lines.iter().map(|(t, c)| p.layout_no_wrap(t.clone(), FontId::proportional(11.5), *c)).collect();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 16.0;
    let h = galleys.iter().map(|g| g.size().y + 2.0).sum::<f32>() + 10.0;
    let mut x = anchor.x + 12.0;
    if x + w > rect.right() {
        x = anchor.x - w - 12.0;
    }
    let y = (anchor.y - h / 2.0).clamp(rect.top(), rect.bottom() - h);
    let r = egui::Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, h));
    p.rect_filled(r, CornerRadius::same(5), tooltip_bg());
    p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0_f32, border()), egui::StrokeKind::Inside);
    let mut yy = r.top() + 5.0;
    for g in galleys {
        let gh = g.size().y;
        p.galley(egui::pos2(r.left() + 8.0, yy), g, fg());
        yy += gh + 2.0;
    }
}

fn bars(ui: &mut egui::Ui, periods: &[Period], with_previous: bool) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 260.0), Sense::hover());
    let p = ui.painter_at(rect);
    let plot = egui::Rect::from_min_max(rect.min + Vec2::new(56.0, 8.0), rect.max - Vec2::new(6.0, 24.0));
    let max = periods
        .iter()
        .map(|x| x.value.max(if with_previous { x.previous.unwrap_or(0.0) } else { 0.0 }))
        .fold(0.0, f64::max)
        .max(100.0);
    let max = nice_max(max);
    let y = |v: f64| plot.bottom() - (v / max) as f32 * plot.height();
    for k in 0..=4 {
        let v = max * k as f64 / 4.0;
        p.hline(plot.x_range(), y(v), Stroke::new(1.0_f32, border_soft()));
        p.text(egui::pos2(plot.left() - 6.0, y(v)), egui::Align2::RIGHT_CENTER, compact(v), FontId::proportional(9.5), faint());
    }
    let n = periods.len().max(1);
    let bw = plot.width() / n as f32;
    let label_every = ((n as f32 * 46.0) / plot.width()).ceil().max(1.0) as usize;
    let mut hovered = None;
    for (i, per) in periods.iter().enumerate() {
        let x0 = plot.left() + i as f32 * bw;
        let slot = egui::Rect::from_min_max(egui::pos2(x0, plot.top()), egui::pos2(x0 + bw, plot.bottom()));
        let is_hover = resp.hover_pos().map(|h| slot.contains(h)).unwrap_or(false);
        if is_hover {
            p.rect_filled(slot, CornerRadius::ZERO, hover());
            hovered = Some(i);
        }
        let pad = (bw * 0.16).min(10.0);
        if with_previous {
            if let Some(prev) = per.previous.filter(|v| *v > 0.0) {
                let r = egui::Rect::from_min_max(egui::pos2(x0 + pad, y(prev)), egui::pos2(x0 + bw - pad, plot.bottom()));
                p.rect_filled(r, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, faint().gamma_multiply(0.28));
            }
        }
        if per.value > 0.0 {
            let inner = if with_previous { pad + (bw - 2.0 * pad) * 0.22 } else { pad };
            let r = egui::Rect::from_min_max(egui::pos2(x0 + inner, y(per.value)), egui::pos2(x0 + bw - inner, plot.bottom()));
            let c = if i == n - 1 { brass() } else if is_hover { bar_hover() } else { accent() };
            p.rect_filled(r, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, c);
        }
        if i % label_every == 0 || i == n - 1 {
            p.text(egui::pos2(slot.center().x, plot.bottom() + 5.0), egui::Align2::CENTER_TOP, &per.short, FontId::proportional(9.5), if i == n - 1 { fg() } else { faint() });
        }
    }
    // Average line.
    let avg = periods.iter().map(|x| x.value).sum::<f64>() / n as f64;
    if avg > 0.0 {
        let yy = y(avg);
        p.extend(egui::Shape::dashed_line(&[egui::pos2(plot.left(), yy), egui::pos2(plot.right(), yy)], Stroke::new(1.0_f32, orange()), 5.0, 4.0));
        p.text(egui::pos2(plot.right() - 2.0, yy - 3.0), egui::Align2::RIGHT_BOTTOM, format!("moyenne {}", fmt::euro(avg.round())), FontId::proportional(10.0), orange());
    }
    if let (Some(i), Some(pos)) = (hovered, resp.hover_pos()) {
        let per = &periods[i];
        let mut lines = vec![(per.label.clone(), fg()), (fmt::euro(per.value), fg())];
        if let Some(prev) = per.previous.filter(|_| with_previous) {
            lines.push((format!("l’an dernier : {}", fmt::euro(prev)), muted()));
            if let Some(g) = stats::growth(per.value, prev) {
                lines.push((format!("{}{} %", if g >= 0.0 { "+" } else { "" }, fmt::number(g.round())), if g >= 0.0 { green() } else { red() }));
            }
        }
        tooltip(&p, rect, pos, &lines);
    }
}

fn cumulative_chart(ui: &mut egui::Ui, series: &Monthly, end: (i32, u32), goal: f64) {
    let first = stats::first_month(series).map(|f| f.0).unwrap_or(end.0);
    let years: Vec<i32> = (first.max(end.0 - 4)..=end.0).rev().collect();
    let curves: Vec<(i32, [f64; 12])> = years.iter().map(|y| (*y, stats::cumulative(series, *y))).collect();
    let max = nice_max(curves.iter().map(|(_, c)| c[11]).fold(goal, f64::max).max(100.0));

    ui.horizontal_wrapped(|ui| {
        for (k, (y, c)) in curves.iter().enumerate() {
            let col = year_colors()[k.min(4)];
            let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 10.0), Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(if k == 0 { 3.0_f32 } else { 2.0 }, col));
            let total = if *y == end.0 { c[end.1 as usize - 1] } else { c[11] };
            ui.label(RichText::new(format!("{y} · {}", fmt::euro(total))).color(if k == 0 { fg() } else { muted() }));
            ui.add_space(10.0);
        }
    });
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 240.0), Sense::hover());
    let p = ui.painter_at(rect);
    let plot = egui::Rect::from_min_max(rect.min + Vec2::new(56.0, 8.0), rect.max - Vec2::new(10.0, 22.0));
    let x = |m: usize| plot.left() + (m as f32 + 0.5) / 12.0 * plot.width();
    let y = |v: f64| plot.bottom() - (v / max) as f32 * plot.height();
    for k in 0..=4 {
        let v = max * k as f64 / 4.0;
        p.hline(plot.x_range(), y(v), Stroke::new(1.0_f32, border_soft()));
        p.text(egui::pos2(plot.left() - 6.0, y(v)), egui::Align2::RIGHT_CENTER, compact(v), FontId::proportional(9.5), faint());
    }
    for (m, name) in fmt::MONTHS_SHORT.iter().enumerate() {
        p.text(egui::pos2(x(m), plot.bottom() + 5.0), egui::Align2::CENTER_TOP, *name, FontId::proportional(9.5), faint());
    }
    if goal > 0.0 {
        p.extend(egui::Shape::dashed_line(&[egui::pos2(x(0), y(goal / 12.0)), egui::pos2(x(11), y(goal))], Stroke::new(1.2_f32, orange()), 6.0, 4.0));
        p.text(egui::pos2(x(11) - 4.0, y(goal) - 4.0), egui::Align2::RIGHT_BOTTOM, format!("objectif {}", fmt::euro(goal)), FontId::proportional(10.0), orange());
    }
    // Older years first so the current one is drawn on top.
    for (k, (yr, c)) in curves.iter().enumerate().rev() {
        let last = if *yr == end.0 { end.1 as usize } else { 12 };
        let pts: Vec<egui::Pos2> = (0..last).map(|m| egui::pos2(x(m), y(c[m]))).collect();
        let col = year_colors()[k.min(4)];
        p.add(egui::Shape::line(pts.clone(), Stroke::new(if k == 0 { 3.0_f32 } else { 1.8 }, if k == 0 { col } else { col.gamma_multiply(0.75) })));
        if k == 0 {
            if let Some(lp) = pts.last() {
                p.circle_filled(*lp, 4.5, col);
            }
        }
    }
    if let Some(pos) = resp.hover_pos() {
        if plot.expand(10.0).contains(pos) {
            let m = (((pos.x - plot.left()) / plot.width() * 12.0).floor() as i32).clamp(0, 11) as usize;
            p.vline(x(m), plot.y_range(), Stroke::new(1.0_f32, faint().gamma_multiply(0.6)));
            let mut lines = vec![(format!("fin {}", fmt::MONTHS[m]), fg())];
            for (k, (yr, c)) in curves.iter().enumerate() {
                if *yr == end.0 && m + 1 > end.1 as usize {
                    continue;
                }
                lines.push((format!("{yr} : {}", fmt::euro(c[m])), year_colors()[k.min(4)]));
            }
            if goal > 0.0 {
                lines.push((format!("objectif : {}", fmt::euro(goal * (m as f64 + 1.0) / 12.0)), orange()));
            }
            tooltip(&p, rect, pos, &lines);
        }
    }
}

fn year_table(ui: &mut egui::Ui, store: &crate::store::Store, receipts: &Monthly, current: i32) {
    let first = stats::first_month(receipts).map(|f| f.0).unwrap_or(current);
    let mut paid: BTreeMap<i32, (usize, std::collections::HashSet<uuid::Uuid>)> = BTreeMap::new();
    for d in store.live_docs().filter(|d| d.kind == DocKind::Facture && d.is_paid) {
        let y = d.paid_date.unwrap_or(d.date).year();
        let e = paid.entry(y).or_default();
        e.0 += 1;
        if let Some(c) = d.client_id {
            e.1.insert(c);
        }
    }
    egui::Grid::new("years").num_columns(6).striped(true).spacing([16.0, 6.0]).show(ui, |ui| {
        for h in ["Année", "Encaissé", "Évolution", "Factures payées", "Panier moyen", "Net estimé"] {
            ui.label(RichText::new(h).size(10.5).color(faint()));
        }
        ui.end_row();
        let mut prev: Option<f64> = None;
        let mut rows = vec![];
        for y in first..=current {
            let total = stats::sum_range(receipts, (y, 1), (y, 12));
            let (n, _) = paid.get(&y).map(|(n, c)| (*n, c.len())).unwrap_or((0, 0));
            let net = total - crate::tax::estimate(total, &store.profile.tax).to_set_aside();
            // The current year is compared with the same months of last year.
            let g = if y == current {
                let m = today().month();
                stats::growth(total, stats::sum_range(receipts, (y - 1, 1), (y - 1, m)))
            } else {
                prev.and_then(|p| stats::growth(total, p))
            };
            rows.push((y, total, g, n, net));
            prev = Some(total);
        }
        for (y, total, g, n, net) in rows.into_iter().rev() {
            ui.label(RichText::new(if y == current { format!("{y} (en cours)") } else { y.to_string() }).strong());
            ui.label(money_text(total));
            match g {
                Some(g) => ui.label(RichText::new(format!("{} {}{} %", if g >= 0.0 { "▲" } else { "▼" }, if g >= 0.0 { "+" } else { "" }, fmt::number(g.round()))).color(if g >= 0.0 { green() } else { red() })),
                None => ui.label(RichText::new("—").color(faint())),
            };
            ui.label(n.to_string());
            ui.label(if n > 0 { money_text((total / n as f64).round()) } else { RichText::new("—").color(faint()) });
            ui.label(money_text(net.round()));
            ui.end_row();
        }
    });
}

fn top_clients(ui: &mut egui::Ui, store: &crate::store::Store, year: i32) {
    let docs: Vec<&Document> = store.live_docs().collect();
    let receipts = crate::tax::receipts(&docs, year, &store.profile.vat, &|id| store.client_name(id), store.declaration(year));
    let mut by: BTreeMap<String, f64> = BTreeMap::new();
    for r in &receipts {
        let name = if r.client.is_empty() || r.client == "—" { "Autres recettes".to_string() } else { r.client.clone() };
        *by.entry(name).or_default() += r.amount;
    }
    let total: f64 = by.values().sum();
    let mut list: Vec<(String, f64)> = by.into_iter().collect();
    list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    if list.is_empty() {
        ui.label(RichText::new("Aucun encaissement cette année.").color(faint()));
        return;
    }
    for (name, v) in list.into_iter().take(8) {
        let share = if total > 0.0 { v / total } else { 0.0 };
        ui.horizontal(|ui| {
            let mut n = name.clone();
            if n.chars().count() > 26 {
                n = n.chars().take(25).collect::<String>() + "…";
            }
            let (nr, _) = ui.allocate_exact_size(Vec2::new(170.0, 18.0), Sense::hover());
            ui.painter().text(nr.left_center(), egui::Align2::LEFT_CENTER, n, FontId::proportional(12.5), fg());
            let w = (ui.available_width() - 130.0).max(40.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 10.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(5), field());
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * share as f32, r.height())), CornerRadius::same(5), accent());
            ui.allocate_ui_with_layout(Vec2::new(120.0, 18.0), Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} % ", fmt::number((share * 100.0).round()))).color(muted()));
                ui.label(money_text(v));
            });
        });
    }
}
