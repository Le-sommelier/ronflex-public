//! Paints the layout ops on screen: the live A4 preview of a devis / facture, drawn
//! with the same fonts and positions as the PDF.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use eframe::epaint::text::{LayoutJob, TextFormat};

use crate::fonts::fonts;
use crate::layout::{Img, Op, Rgb, PAGE_H, PAGE_W};
use crate::pdf::Images;

#[derive(Default)]
pub struct Textures {
    cache: Vec<(Img, u64, egui::TextureHandle)>,
}

fn hash_img(im: &image::RgbaImage) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    im.dimensions().hash(&mut h);
    im.as_raw().len().hash(&mut h);
    im.as_raw().iter().step_by(97).for_each(|b| b.hash(&mut h));
    h.finish()
}

impl Textures {
    pub fn get(&mut self, ctx: &egui::Context, which: Img, images: &Images) -> Option<egui::TextureId> {
        let im = images.get(which)?;
        let h = hash_img(im);
        if let Some((_, _, t)) = self.cache.iter().find(|(w, hh, _)| *w == which && *hh == h) {
            return Some(t.id());
        }
        self.cache.retain(|(w, _, _)| *w != which);
        let (w, hgt) = im.dimensions();
        let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, hgt as usize], im.as_raw());
        let t = ctx.load_texture(format!("{which:?}"), color, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.cache.push((which, h, t));
        Some(id)
    }
}

fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb((rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8)
}

/// Paints one page at `origin` with `scale` px per point.
pub fn paint_page(ui: &Ui, origin: Pos2, scale: f32, ops: &[Op], images: &Images, tex: &mut Textures) {
    let painter = ui.painter();
    let page = Rect::from_min_size(origin, Vec2::new(PAGE_W * scale, PAGE_H * scale));
    // Drop shadow + paper.
    for i in 1..=6 {
        let a = 24 - i * 3;
        painter.rect_filled(page.expand(i as f32).translate(Vec2::new(0.0, 2.0)), CornerRadius::same(2), Color32::from_black_alpha(a as u8));
    }
    painter.rect_filled(page, CornerRadius::ZERO, Color32::WHITE);
    let p = |x: f32, y: f32| origin + Vec2::new(x * scale, y * scale);
    let clip = painter.with_clip_rect(page.intersect(ui.clip_rect()));

    for op in ops {
        match op {
            Op::Text { x, y, face, size, color, text, tracking } => {
                let fd = fonts().get(*face);
                let mut job = LayoutJob::default();
                job.append(
                    text,
                    0.0,
                    TextFormat {
                        font_id: FontId::new(size * scale, FontFamily::Name(face.egui_name().into())),
                        color: c(*color),
                        extra_letter_spacing: tracking * scale,
                        ..Default::default()
                    },
                );
                let galley = ui.fonts(|f| f.layout_job(job));
                let top = p(*x, *y - fd.ascent(*size));
                clip.galley(top, galley, c(*color));
            }
            Op::Rect { x, y, w, h, fill, stroke, radius } => {
                let r = Rect::from_min_size(p(*x, *y), Vec2::new(w * scale, h * scale));
                let cr = CornerRadius::same((radius * scale).round().min(255.0) as u8);
                if let Some(f) = fill {
                    clip.rect_filled(r, cr, c(*f));
                }
                if let Some((sc, lw, dashed)) = stroke {
                    let st = Stroke::new((lw * scale).max(0.8), c(*sc));
                    if *dashed {
                        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                        clip.extend(Shape::dashed_line(&pts, st, 3.0 * scale, 2.0 * scale));
                    } else {
                        clip.rect_stroke(r, cr, st, egui::StrokeKind::Inside);
                    }
                }
            }
            Op::Line { x1, y1, x2, y2, width, color } => {
                clip.line_segment([p(*x1, *y1), p(*x2, *y2)], Stroke::new((width * scale).max(0.6), c(*color)));
            }
            Op::Image { img, x, y, w, h } => {
                if let Some(id) = tex.get(ui.ctx(), *img, images) {
                    let r = Rect::from_min_size(p(*x, *y), Vec2::new(w * scale, h * scale));
                    clip.image(id, r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
            }
        }
    }
}

/// Scrollable stack of pages, centred, scaled to `zoom` (0 = fit width).
pub fn pages_view(ui: &mut Ui, pages: &[Vec<Op>], images: &Images, tex: &mut Textures, zoom: f32) {
    let avail = ui.available_width();
    let fit = ((avail - 80.0) / PAGE_W).clamp(0.3, 3.0);
    let scale = if zoom <= 0.0 { fit } else { zoom };
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        let w = (PAGE_W * scale + 80.0).max(ui.available_width());
        let total_h = pages.len() as f32 * (PAGE_H * scale + 30.0) + 30.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, total_h), egui::Sense::hover());
        for (i, page) in pages.iter().enumerate() {
            let origin = Pos2::new(rect.center().x - PAGE_W * scale / 2.0, rect.top() + 30.0 + i as f32 * (PAGE_H * scale + 30.0));
            let page_rect = Rect::from_min_size(origin, Vec2::new(PAGE_W * scale, PAGE_H * scale));
            if ui.is_rect_visible(page_rect) {
                paint_page(ui, origin, scale, page, images, tex);
            }
        }
    });
}
