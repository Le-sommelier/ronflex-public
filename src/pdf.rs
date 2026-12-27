//! A small PDF writer for the layout ops: subsetted embedded fonts (Identity-H),
//! RGB colours, rounded rectangles, dashed strokes and PNG images with transparency.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use base64::Engine;
use subsetter::GlyphRemapper;

use crate::fonts::{fonts, Face};
use crate::layout::{Img, Op, Rgb, PAGE_H, PAGE_W};

pub struct Images {
    pub signature: Option<image::RgbaImage>,
    pub logo: Option<image::RgbaImage>,
}

impl Images {
    pub fn from_profile(p: &crate::model::Profile) -> Images {
        Images { signature: decode_b64(p.signature_b64.as_deref()), logo: decode_b64(p.logo_b64.as_deref()) }
    }
    pub fn get(&self, i: Img) -> Option<&image::RgbaImage> {
        match i {
            Img::Signature => self.signature.as_ref(),
            Img::Logo => self.logo.as_ref(),
        }
    }
    pub fn size(&self, i: Img) -> Option<(u32, u32)> {
        self.get(i).map(|im| im.dimensions())
    }
}

pub fn decode_b64(b64: Option<&str>) -> Option<image::RgbaImage> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64?.trim()).ok()?;
    image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8())
}

/// Removes a light paper background from a scanned signature: keeps only the ink.
pub fn ink_only(png: &[u8]) -> Vec<u8> {
    let Ok(img) = image::load_from_memory(png) else { return png.to_vec() };
    let mut img = img.to_rgba8();
    for p in img.pixels_mut() {
        let lum = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        let ink = ((235.0 - lum) / 120.0).clamp(0.0, 1.0);
        let a = (ink * p[3] as f32).round() as u8;
        *p = image::Rgba([20, 20, 24, a]);
    }
    let mut out = vec![];
    let _ = img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

fn color(c: Rgb) -> String {
    format!("{:.3} {:.3} {:.3}", c.0, c.1, c.2)
}

struct Writer {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl Writer {
    fn reserve(&mut self) -> usize {
        self.offsets.push(0);
        self.offsets.len()
    }
    fn obj(&mut self, id: usize, body: &str) {
        self.offsets[id - 1] = self.out.len();
        self.out.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    fn stream(&mut self, id: usize, dict: &str, data: &[u8]) {
        self.offsets[id - 1] = self.out.len();
        self.out.extend_from_slice(format!("{id} 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes());
        self.out.extend_from_slice(data);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
    }
}

fn pdf_string(s: &str) -> String {
    // UTF-16BE with BOM, hex encoded: safe for any title.
    let mut hex = String::from("<FEFF");
    for u in s.encode_utf16() {
        let _ = write!(hex, "{u:04X}");
    }
    hex.push('>');
    hex
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    // y is the top in layout space; convert to PDF space.
    let (x0, y0, x1, y1) = (x, PAGE_H - y - h, x + w, PAGE_H - y);
    if r <= 0.0 {
        return format!("{x0:.2} {y0:.2} {w:.2} {h:.2} re\n");
    }
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.5523;
    let mut s = String::new();
    let _ = writeln!(s, "{:.2} {:.2} m", x0 + r, y0);
    let _ = writeln!(s, "{:.2} {:.2} l", x1 - r, y0);
    let _ = writeln!(s, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c", x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    let _ = writeln!(s, "{:.2} {:.2} l", x1, y1 - r);
    let _ = writeln!(s, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c", x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    let _ = writeln!(s, "{:.2} {:.2} l", x0 + r, y1);
    let _ = writeln!(s, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c", x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    let _ = writeln!(s, "{:.2} {:.2} l", x0, y0 + r);
    let _ = writeln!(s, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h", x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    s
}

/// Renders the pages to a PDF file's bytes.
pub fn render(pages: &[Vec<Op>], images: &Images, title: &str, author: &str) -> Vec<u8> {
    let f = fonts();

    // 1. Glyphs used per face (+ the text they stand for, for copy/paste).
    let mut remappers: HashMap<Face, GlyphRemapper> = HashMap::new();
    let mut unicode: HashMap<Face, BTreeMap<u16, char>> = HashMap::new();
    for page in pages {
        for op in page {
            if let Op::Text { face, text, .. } = op {
                let fd = f.get(*face);
                let rm = remappers.entry(*face).or_insert_with(GlyphRemapper::new);
                for c in text.chars() {
                    let g = fd.glyph(c);
                    let new = rm.remap(g);
                    unicode.entry(*face).or_default().entry(new).or_insert(c);
                }
            }
        }
    }

    let mut w = Writer { out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), offsets: vec![] };
    let catalog = w.reserve();
    let pages_id = w.reserve();
    let info = w.reserve();

    // 2. Fonts.
    let mut font_res = String::new();
    let mut font_names: HashMap<Face, String> = HashMap::new();
    for (i, face) in Face::ALL.iter().enumerate() {
        let Some(rm) = remappers.get(face) else { continue };
        let fd = f.get(*face);
        let name = format!("F{i}");
        let Ok(sub) = subsetter::subset(fd.bytes, fd.index, rm) else { continue };
        let is_cff = ttf_parser::Face::parse(&sub, 0).map(|x| x.tables().cff.is_some()).unwrap_or(false);

        let file_id = w.reserve();
        let desc_id = w.reserve();
        let cid_id = w.reserve();
        let tu_id = w.reserve();
        let type0_id = w.reserve();

        let compressed = deflate(&sub);
        if is_cff {
            w.stream(file_id, "/Subtype /OpenType /Filter /FlateDecode", &compressed);
        } else {
            w.stream(file_id, &format!("/Length1 {} /Filter /FlateDecode", sub.len()), &compressed);
        }

        let scale = 1000.0 / fd.units_per_em;
        let bb = fd.face.global_bounding_box();
        let base = format!("ABCDE{}+{}", (b'A' + i as u8) as char, fd.ps_name);
        let italic = fd.face.italic_angle();
        let cap = fd.face.capital_height().unwrap_or(fd.face.ascender()) as f32;
        let file_key = if is_cff { "FontFile3" } else { "FontFile2" };
        w.obj(
            desc_id,
            &format!(
                "<< /Type /FontDescriptor /FontName /{base} /Flags {} /FontBBox [{:.0} {:.0} {:.0} {:.0}] /ItalicAngle {:.1} /Ascent {:.0} /Descent {:.0} /CapHeight {:.0} /StemV 80 /{file_key} {file_id} 0 R >>",
                if italic != 0.0 { 32 + 64 } else { 32 },
                bb.x_min as f32 * scale,
                bb.y_min as f32 * scale,
                bb.x_max as f32 * scale,
                bb.y_max as f32 * scale,
                italic,
                fd.ascender * scale,
                fd.descender * scale,
                cap * scale
            ),
        );

        // Widths of the new glyph ids, in the order of the subset.
        let mut widths = String::from("[0 [");
        for old in rm.remapped_gids() {
            let _ = write!(widths, "{:.0} ", fd.advance(old) * scale);
        }
        widths.push_str("]]");
        let subtype = if is_cff { "CIDFontType0" } else { "CIDFontType2" };
        let cid_to_gid = if is_cff { "" } else { "/CIDToGIDMap /Identity" };
        w.obj(
            cid_id,
            &format!(
                "<< /Type /Font /Subtype /{subtype} /BaseFont /{base} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {desc_id} 0 R /DW 0 /W {widths} {cid_to_gid} >>"
            ),
        );

        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        let entries: Vec<(&u16, &char)> = unicode.get(face).map(|m| m.iter().collect()).unwrap_or_default();
        for chunk in entries.chunks(100) {
            let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
            for (g, c) in chunk {
                let mut hex = String::new();
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    let _ = write!(hex, "{u:04X}");
                }
                let _ = writeln!(cmap, "<{:04X}> <{hex}>", g);
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        w.stream(tu_id, "/Filter /FlateDecode", &deflate(cmap.as_bytes()));

        w.obj(
            type0_id,
            &format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H /DescendantFonts [{cid_id} 0 R] /ToUnicode {tu_id} 0 R >>"
            ),
        );
        let _ = write!(font_res, "/{name} {type0_id} 0 R ");
        font_names.insert(*face, name);
    }

    // 3. Images.
    let mut xobj_res = String::new();
    let mut image_names: HashMap<Img, String> = HashMap::new();
    for (i, which) in [Img::Signature, Img::Logo].iter().enumerate() {
        let used = pages.iter().flatten().any(|op| matches!(op, Op::Image { img, .. } if img == which));
        let Some(im) = images.get(*which).filter(|_| used) else { continue };
        let (iw, ih) = im.dimensions();
        let mut rgb = Vec::with_capacity((iw * ih * 3) as usize);
        let mut alpha = Vec::with_capacity((iw * ih) as usize);
        for p in im.pixels() {
            rgb.extend_from_slice(&p.0[..3]);
            alpha.push(p.0[3]);
        }
        let mask_id = w.reserve();
        let img_id = w.reserve();
        w.stream(
            mask_id,
            &format!("/Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode"),
            &deflate(&alpha),
        );
        w.stream(
            img_id,
            &format!("/Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8 /SMask {mask_id} 0 R /Filter /FlateDecode"),
            &deflate(&rgb),
        );
        let name = format!("Im{i}");
        let _ = write!(xobj_res, "/{name} {img_id} 0 R ");
        image_names.insert(*which, name);
    }

    // 4. Pages.
    let mut kids = vec![];
    for page in pages {
        let mut c = String::new();
        for op in page {
            match op {
                Op::Text { x, y, face, size, color: col, text, tracking } => {
                    let Some(name) = font_names.get(face) else { continue };
                    let fd = f.get(*face);
                    let rm = &remappers[face];
                    let mut hex = String::new();
                    for ch in text.chars() {
                        let g = rm.get(fd.glyph(ch)).unwrap_or(0);
                        let _ = write!(hex, "{g:04X}");
                    }
                    let _ = writeln!(
                        c,
                        "BT /{name} {size:.2} Tf {} rg {tracking:.2} Tc 1 0 0 1 {x:.2} {:.2} Tm <{hex}> Tj ET",
                        color(*col),
                        PAGE_H - y
                    );
                }
                Op::Rect { x, y, w: rw, h, fill, stroke, radius } => {
                    c.push_str("q\n");
                    if let Some(fc) = fill {
                        let _ = writeln!(c, "{} rg", color(*fc));
                    }
                    if let Some((sc, lw, dashed)) = stroke {
                        let _ = writeln!(c, "{} RG {lw:.2} w", color(*sc));
                        if *dashed {
                            c.push_str("[3 2] 0 d\n");
                        }
                    }
                    c.push_str(&rounded_rect(*x, *y, *rw, *h, *radius));
                    c.push_str(match (fill.is_some(), stroke.is_some()) {
                        (true, true) => "B\n",
                        (true, false) => "f\n",
                        _ => "S\n",
                    });
                    c.push_str("Q\n");
                }
                Op::Line { x1, y1, x2, y2, width, color: col } => {
                    let _ = writeln!(
                        c,
                        "q {} RG {width:.2} w {x1:.2} {:.2} m {x2:.2} {:.2} l S Q",
                        color(*col),
                        PAGE_H - y1,
                        PAGE_H - y2
                    );
                }
                Op::Image { img, x, y, w: iw, h } => {
                    if let Some(name) = image_names.get(img) {
                        let _ = writeln!(c, "q {iw:.2} 0 0 {h:.2} {x:.2} {:.2} cm /{name} Do Q", PAGE_H - y - h);
                    }
                }
            }
        }
        let content_id = w.reserve();
        w.stream(content_id, "/Filter /FlateDecode", &deflate(c.as_bytes()));
        let page_id = w.reserve();
        w.obj(
            page_id,
            &format!(
                "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {PAGE_W:.2} {PAGE_H:.2}] /Resources << /Font << {font_res}>> /XObject << {xobj_res}>> >> /Contents {content_id} 0 R >>"
            ),
        );
        kids.push(format!("{page_id} 0 R"));
    }

    w.obj(pages_id, &format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len()));
    w.obj(catalog, &format!("<< /Type /Catalog /Pages {pages_id} 0 R >>"));
    let date = chrono::Local::now().format("D:%Y%m%d%H%M%S").to_string();
    w.obj(
        info,
        &format!(
            "<< /Title {} /Author {} /Producer (Ronflex) /CreationDate ({date}) >>",
            pdf_string(title),
            pdf_string(author)
        ),
    );

    let xref = w.out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", w.offsets.len() + 1);
    for o in &w.offsets {
        let _ = writeln!(tail, "{o:010} 00000 n ");
    }
    let _ = write!(tail, "trailer\n<< /Size {} /Root {catalog} 0 R /Info {info} 0 R >>\nstartxref\n{xref}\n%%EOF\n", w.offsets.len() + 1);
    w.out.extend_from_slice(tail.as_bytes());
    w.out
}

/// Layout + render for one document.
pub fn document_pdf(store: &crate::store::Store, doc: &crate::model::Document) -> Vec<u8> {
    let images = Images::from_profile(&store.profile);
    let ctx = crate::layout::Ctx {
        doc,
        client: store.client(doc.client_id),
        profile: &store.profile,
        source_devis_number: doc.source_devis_id.and_then(|id| store.doc(id)).map(|d| d.number()),
        signature_size: images.size(Img::Signature),
        logo_size: images.size(Img::Logo),
    };
    let pages = crate::layout::pages(&ctx);
    let title = match store.client(doc.client_id) {
        Some(c) => format!("{} — {}", doc.title(), c.display_name()),
        None => doc.title(),
    };
    render(&pages, &images, &title, &store.profile.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_valid_looking_pdf() {
        let p = crate::legacy::seed().profile;
        let images = Images::from_profile(&p);
        let d = crate::model::Document {
            kind: crate::model::DocKind::Devis,
            prestation: "conception et réalisation de socles".into(),
            intro: p.devis_intro.clone(),
            items: vec![crate::model::LineItem { title: "Main d’oeuvre".into(), manual_price: 4450.0, ..Default::default() }],
            ..Default::default()
        };
        let ctx = crate::layout::Ctx {
            doc: &d,
            client: None,
            profile: &p,
            source_devis_number: None,
            signature_size: images.size(Img::Signature),
            logo_size: None,
        };
        let bytes = render(&crate::layout::pages(&ctx), &images, "Devis", "T");
        assert!(bytes.starts_with(b"%PDF-1.7"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        assert!(bytes.len() < 400_000, "PDF is {} bytes", bytes.len());
        if let Ok(dir) = std::env::var("ATELIER_TEST_OUT") {
            std::fs::write(format!("{dir}/test-devis.pdf"), &bytes).unwrap();
        }
    }
}
