//! Look & feel: a dense "creative suite" interface (graphite or light-grey panels,
//! blue focus, brass for money), plus the small widgets every screen uses.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Layout, Margin, Response,
    RichText, Sense, Stroke, TextStyle, Ui, Vec2,
};

use crate::fmt;
pub use crate::store::ThemePref;
use crate::fonts::{fonts, Face};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

/// One colour per mode: `c(dark, light)`.
macro_rules! themed {
    ($($name:ident = $dark:expr, $light:expr;)*) => {
        $(
            pub fn $name() -> Color32 {
                if is_light() { $light } else { $dark }
            }
        )*
    };
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

themed! {
    canvas = rgb(0x1B, 0x1B, 0x1D), rgb(0xE6, 0xE6, 0xEA);
    panel = rgb(0x25, 0x25, 0x28), rgb(0xF7, 0xF7, 0xF9);
    panel_alt = rgb(0x2C, 0x2C, 0x30), rgb(0xEE, 0xEE, 0xF2);
    header = rgb(0x31, 0x31, 0x35), rgb(0xE8, 0xE8, 0xEC);
    field = rgb(0x1F, 0x1F, 0x22), rgb(0xFF, 0xFF, 0xFF);
    border = rgb(0x3A, 0x3A, 0x3F), rgb(0xCC, 0xCC, 0xD4);
    border_soft = rgb(0x30, 0x30, 0x34), rgb(0xDD, 0xDD, 0xE3);
    fg = rgb(0xE8, 0xE8, 0xEA), rgb(0x1D, 0x1D, 0x21);
    muted = rgb(0x9C, 0x9C, 0xA3), rgb(0x5C, 0x5C, 0x66);
    faint = rgb(0x6C, 0x6C, 0x73), rgb(0x8C, 0x8C, 0x96);
    accent = rgb(0x4C, 0x8D, 0xF6), rgb(0x2F, 0x6F, 0xE0);
    accent_dim = rgb(0x24, 0x3D, 0x66), rgb(0xDA, 0xE7, 0xFD);
    brass = rgb(0xD6, 0xA8, 0x64), rgb(0x9E, 0x6A, 0x26);
    green = rgb(0x4C, 0xC3, 0x8A), rgb(0x18, 0x8F, 0x5A);
    red = rgb(0xF0, 0x61, 0x6D), rgb(0xCF, 0x34, 0x44);
    orange = rgb(0xF2, 0xB8, 0x4B), rgb(0xB8, 0x74, 0x10);
    // Chrome and states.
    chrome = rgb(0x1F, 0x1F, 0x22), rgb(0xEC, 0xEC, 0xF0);
    strip = rgb(0x22, 0x22, 0x25), rgb(0xE2, 0xE2, 0xE7);
    options_bg = rgb(0x2A, 0x2A, 0x2E), rgb(0xF2, 0xF2, 0xF5);
    popover = rgb(0x2A, 0x2A, 0x2E), rgb(0xFF, 0xFF, 0xFF);
    hover = rgb(0x2E, 0x2E, 0x33), rgb(0xEA, 0xEA, 0xF0);
    hover_strong = rgb(0x34, 0x34, 0x39), rgb(0xE2, 0xE2, 0xE9);
    placeholder = rgb(0x4A, 0x4A, 0x52), rgb(0xC2, 0xC2, 0xCA);
    tooltip_bg = rgb(0x3A, 0x3A, 0x40), rgb(0xFF, 0xFF, 0xFF);
    zero_line = rgb(0x55, 0x55, 0x5D), rgb(0xA8, 0xA8, 0xB2);
    open_border = rgb(0x45, 0x45, 0x4C), rgb(0xBC, 0xBC, 0xC6);
    monogram = rgb(0x3A, 0x3A, 0x42), rgb(0xE2, 0xE2, 0xEA);
    toggle_off = rgb(0x48, 0x48, 0x4F), rgb(0xC4, 0xC4, 0xCC);
    on_selected = Color32::WHITE, rgb(0x1F, 0x5C, 0xC8);
    ring = Color32::WHITE, rgb(0x1D, 0x1D, 0x21);
    toast_bg = rgb(0x2F, 0x33, 0x3B), rgb(0xFF, 0xFF, 0xFF);
    toast_err_bg = rgb(0x4A, 0x22, 0x27), rgb(0xFD, 0xEC, 0xEE);
    toast_err_text = rgb(0xFF, 0xC9, 0xCE), rgb(0x8E, 0x1D, 0x2A);
    danger_border = rgb(0x5A, 0x2E, 0x33), rgb(0xF0, 0xB7, 0xBD);
    bar_hover = rgb(0x6E, 0xA4, 0xF8), rgb(0x5A, 0x8E, 0xEA);
}

pub const VIOLET: Color32 = Color32::from_rgb(0xA7, 0x8B, 0xFA);
pub const TEAL: Color32 = Color32::from_rgb(0x3F, 0xC1, 0xC9);

/// Should the interface be light, given this Mac's preference?
pub fn wants_light(pref: ThemePref, ctx: &egui::Context) -> bool {
    match pref {
        ThemePref::Sombre => false,
        ThemePref::Clair => true,
        ThemePref::Systeme => ctx.system_theme() == Some(egui::Theme::Light),
    }
}

pub fn title_family() -> FontFamily {
    FontFamily::Name("title".into())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let f = fonts();
    if let Some(ui) = f.ui {
        defs.font_data.insert("sf".into(), Arc::new(FontData::from_static(ui)));
        defs.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "sf".into());
    }
    egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
    for face in Face::ALL {
        let fd = f.get(face);
        defs.font_data.insert(
            face.egui_name().into(),
            Arc::new(FontData { font: std::borrow::Cow::Borrowed(fd.bytes), index: fd.index, tweak: Default::default() }),
        );
        let mut chain = vec![face.egui_name().to_string()];
        chain.extend(defs.families[&FontFamily::Proportional].iter().cloned());
        defs.families.insert(FontFamily::Name(face.egui_name().into()), chain);
    }
    let mut title = vec![Face::Demi.egui_name().to_string()];
    title.extend(defs.families[&FontFamily::Proportional].iter().cloned());
    defs.families.insert(title_family(), title);
    ctx.set_fonts(defs);
}

/// Builds the whole style for the current mode and installs it for both egui themes,
/// so macOS switching appearance never swaps in egui's default look.
pub fn apply(ctx: &egui::Context) {
    let light = is_light();
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(10.5)),
        (TextStyle::Body, FontId::proportional(12.5)),
        (TextStyle::Button, FontId::proportional(12.5)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
        (TextStyle::Heading, FontId::new(17.0, title_family())),
    ]
    .into();
    let s = &mut style.spacing;
    s.item_spacing = Vec2::new(8.0, 6.0);
    s.button_padding = Vec2::new(9.0, 4.0);
    s.interact_size = Vec2::new(32.0, 24.0);
    s.window_margin = Margin::same(12);
    s.menu_margin = Margin::same(6);
    s.combo_width = 160.0;
    s.text_edit_width = 220.0;
    s.slider_width = 180.0;
    s.indent = 14.0;

    let v = &mut style.visuals;
    *v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = None;
    v.panel_fill = panel();
    v.window_fill = panel_alt();
    v.window_stroke = Stroke::new(1.0_f32, border());
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = field();
    v.faint_bg_color = if light { rgb(0xF1, 0xF1, 0xF4) } else { rgb(0x29, 0x29, 0x2D) };
    v.code_bg_color = field();
    v.hyperlink_color = accent();
    v.selection.bg_fill = accent_dim();
    v.selection.stroke = Stroke::new(1.0_f32, accent());
    v.warn_fg_color = orange();
    v.error_fg_color = red();
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if light { 40 } else { 110 }) };
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if light { 35 } else { 100 }) };
    v.slider_trailing_fill = true;
    v.striped = true;

    let r = CornerRadius::same(4);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = panel();
    w.noninteractive.weak_bg_fill = panel();
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, border_soft());
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, fg());
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = if light { rgb(0xDE, 0xDE, 0xE4) } else { rgb(0x36, 0x36, 0x3B) };
    w.inactive.weak_bg_fill = if light { rgb(0xFF, 0xFF, 0xFF) } else { rgb(0x34, 0x34, 0x39) };
    w.inactive.bg_stroke = Stroke::new(1.0_f32, if light { rgb(0xC8, 0xC8, 0xD0) } else { rgb(0x40, 0x40, 0x46) });
    w.inactive.fg_stroke = Stroke::new(1.0_f32, fg());
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = if light { rgb(0xCF, 0xCF, 0xD8) } else { rgb(0x41, 0x41, 0x47) };
    w.hovered.weak_bg_fill = if light { rgb(0xF0, 0xF0, 0xF5) } else { rgb(0x3F, 0x3F, 0x45) };
    w.hovered.bg_stroke = Stroke::new(1.0_f32, if light { rgb(0xA8, 0xA8, 0xB4) } else { rgb(0x55, 0x55, 0x5D) });
    w.hovered.fg_stroke = Stroke::new(1.0_f32, if light { rgb(0x00, 0x00, 0x00) } else { Color32::WHITE });
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = accent_dim();
    w.active.weak_bg_fill = accent_dim();
    w.active.bg_stroke = Stroke::new(1.0_f32, accent());
    w.active.fg_stroke = Stroke::new(1.0_f32, if light { rgb(0x00, 0x00, 0x00) } else { Color32::WHITE });
    w.active.corner_radius = r;
    w.active.expansion = 0.0;

    w.open = w.active;
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

// MARK: - Layout helpers

/// Section header in the creative-suite style: small caps label on a darker strip.
pub fn panel_header(ui: &mut Ui, title: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, header());
    ui.painter().text(
        rect.left_center() + Vec2::new(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        title.to_uppercase(),
        FontId::proportional(10.0),
        muted(),
    );
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0_f32, border()));
}

/// Small grey label above a field.
pub fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(10.5).color(muted()));
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text.to_uppercase()).size(10.0).color(faint()).strong());
    ui.add_space(2.0);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(panel())
        .stroke(Stroke::new(1.0_f32, border_soft()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(14))
        .show(ui, add)
        .inner
}

pub fn subtle_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(panel_alt())
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(10))
        .show(ui, add)
        .inner
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(20.0, title_family())).color(fg()));
}

// MARK: - Inputs

/// Text field with a small label; returns true when changed.
pub fn text_field(ui: &mut Ui, label_text: &str, value: &mut String) -> bool {
    label(ui, label_text);
    ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width())).changed()
}

pub fn text_area(ui: &mut Ui, label_text: &str, value: &mut String, rows: usize) -> bool {
    label(ui, label_text);
    ui.add(egui::TextEdit::multiline(value).desired_rows(rows).desired_width(ui.available_width())).changed()
}

/// Euro amount with a drag-to-adjust feel (like a Photoshop numeric field).
pub fn money(ui: &mut Ui, value: &mut f64) -> Response {
    ui.add(
        egui::DragValue::new(value)
            .speed(1.0)
            .range(-1_000_000.0..=10_000_000.0)
            .custom_formatter(|v, _| format!("{} €", fmt::number(v)))
            .custom_parser(fmt::parse_number)
            .min_decimals(0)
            .max_decimals(2),
    )
}

pub fn number(ui: &mut Ui, value: &mut f64, suffix: &'static str, speed: f64) -> Response {
    ui.add(
        egui::DragValue::new(value)
            .speed(speed)
            .range(0.0..=1_000_000.0)
            .custom_formatter(move |v, _| format!("{}{suffix}", fmt::number(v)))
            .custom_parser(fmt::parse_number)
            .max_decimals(2),
    )
}

pub fn percent(ui: &mut Ui, value: &mut f64) -> Response {
    ui.add(
        egui::DragValue::new(value)
            .speed(0.1)
            .range(0.0..=100.0)
            .custom_formatter(|v, _| format!("{} %", fmt::number(v)))
            .custom_parser(fmt::parse_number)
            .max_decimals(2),
    )
}

/// Date as dd/mm/yyyy, typed freely and applied when valid.
pub fn date(ui: &mut Ui, id_salt: impl std::hash::Hash, value: &mut NaiveDate) -> bool {
    let id = ui.make_persistent_id(("date", id_salt));
    let mut buf: String = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| fmt::date(*value));
    let resp = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(92.0).hint_text("jj/mm/aaaa"));
    let mut changed = false;
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf.clone()));
        if let Some(d) = fmt::parse_date(&buf) {
            if d != *value && buf.len() >= 8 {
                *value = d;
                changed = true;
            }
        }
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    if resp.lost_focus() {
        if let Some(d) = fmt::parse_date(&buf) {
            if d != *value {
                *value = d;
                changed = true;
            }
        }
    }
    changed
}

// MARK: - Buttons & badges

pub fn primary(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text.into()).color(Color32::WHITE).strong())
            .fill(accent())
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(4)),
    )
}

pub fn ghost(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(egui::Button::new(RichText::new(text.into()).color(fg())).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0_f32, border())))
}

pub fn danger(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(egui::Button::new(RichText::new(text.into()).color(red())).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0_f32, danger_border())))
}

pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(icon).size(14.0)).frame(false).min_size(Vec2::splat(22.0))).on_hover_text(tip)
}

pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(10.5), color);
    let size = galley.size() + Vec2::new(14.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(9), color.gamma_multiply(0.16));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Big number tile for dashboards.
pub fn kpi(ui: &mut Ui, width: f32, label_text: &str, value: &str, tone: Color32, sub: &str) {
    egui::Frame::new()
        .fill(panel())
        .stroke(Stroke::new(1.0_f32, border_soft()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(width - 30.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.0, tone);
                    ui.label(RichText::new(label_text.to_uppercase()).size(9.5).color(muted()));
                });
                ui.label(RichText::new(value).font(FontId::new(22.0, title_family())).color(fg()));
                if !sub.is_empty() {
                    ui.label(RichText::new(sub).size(10.5).color(faint()));
                }
            });
        });
}

/// Horizontal stacked bar (where the money goes).
pub fn stacked_bar(ui: &mut Ui, parts: &[(String, f64, Color32)], height: f32) -> Option<usize> {
    let total: f64 = parts.iter().map(|p| p.1.max(0.0)).sum();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(4), field());
    if total <= 0.0 {
        return None;
    }
    let mut x = rect.left();
    let mut hovered = None;
    for (i, (_, v, c)) in parts.iter().enumerate() {
        let w = (v.max(0.0) / total) as f32 * rect.width();
        if w <= 0.0 {
            continue;
        }
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(w, rect.height()));
        painter.rect_filled(r.shrink2(Vec2::new(0.5, 0.0)), CornerRadius::ZERO, *c);
        if let Some(p) = resp.hover_pos() {
            if r.contains(p) {
                hovered = Some(i);
                painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.5_f32, ring()), egui::StrokeKind::Inside);
            }
        }
        x += w;
    }
    if let Some(i) = hovered {
        let (l, v, _) = &parts[i];
        resp.on_hover_text(format!("{l} : {} ({} %)", fmt::euro(*v), fmt::number((*v / total * 100.0).round())));
    }
    hovered
}

pub fn legend_dot(ui: &mut Ui, color: Color32, text: &str, value: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r.shrink(1.0), CornerRadius::same(2), color);
        ui.label(RichText::new(text).color(muted()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(fg()).monospace());
        });
    });
}

/// A toggle switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = Vec2::new(30.0, 16.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let bg = if *on { accent() } else { toggle_off() };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    let x = egui::lerp(rect.left() + 8.0..=rect.right() - 8.0, t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 6.0, Color32::WHITE);
    resp
}

pub fn money_text(v: f64) -> RichText {
    RichText::new(fmt::euro(v)).monospace().color(fg())
}

pub fn amount_color(v: f64) -> Color32 {
    if v < -0.005 {
        red()
    } else {
        green()
    }
}
