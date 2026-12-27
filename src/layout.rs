//! The A4 page layout of a devis / facture ("Moderne" template, same look as his
//! previous app). Produces drawing operations in points (origin top-left) that are
//! rendered both by the PDF writer and by the on-screen preview.

use crate::fmt;
use crate::fonts::{fonts, Face};
use crate::model::*;

pub const PAGE_W: f32 = 595.28;
pub const PAGE_H: f32 = 841.89;
const SIDE: f32 = 46.0;
const TOP: f32 = 36.0;
const BOTTOM: f32 = 22.0;
const W: f32 = PAGE_W - 2.0 * SIDE;
const R: f32 = PAGE_W - SIDE;
const DETAIL_AMOUNT_RIGHT: f32 = R - 102.0;
const TOTALS_W: f32 = 237.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub f32, pub f32, pub f32);

impl Rgb {
    pub fn hex(s: &str) -> Rgb {
        let h = s.trim().trim_start_matches('#');
        let v = u32::from_str_radix(h, 16).unwrap_or(0x8C6A3F);
        Rgb(((v >> 16) & 0xFF) as f32 / 255.0, ((v >> 8) & 0xFF) as f32 / 255.0, (v & 0xFF) as f32 / 255.0)
    }
}

pub const INK: Rgb = Rgb(0.11, 0.11, 0.12);
pub const INK_SOFT: Rgb = Rgb(0.29, 0.29, 0.30);
pub const MUTED: Rgb = Rgb(0.40, 0.40, 0.40);
pub const FAINT: Rgb = Rgb(0.58, 0.58, 0.58);
pub const HAIRLINE: Rgb = Rgb(0.86, 0.85, 0.82);
pub const PAPER: Rgb = Rgb(0.965, 0.955, 0.937);
pub const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Img {
    Signature,
    Logo,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// `y` is the baseline.
    Text { x: f32, y: f32, face: Face, size: f32, color: Rgb, text: String, tracking: f32 },
    Rect { x: f32, y: f32, w: f32, h: f32, fill: Option<Rgb>, stroke: Option<(Rgb, f32, bool)>, radius: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Rgb },
    Image { img: Img, x: f32, y: f32, w: f32, h: f32 },
}

pub struct Ctx<'a> {
    pub doc: &'a Document,
    pub client: Option<&'a Client>,
    pub profile: &'a Profile,
    pub source_devis_number: Option<String>,
    /// Pixel sizes of the images, for their aspect ratio.
    pub signature_size: Option<(u32, u32)>,
    pub logo_size: Option<(u32, u32)>,
}

// MARK: - Text helpers

fn width(face: Face, size: f32, tracking: f32, s: &str) -> f32 {
    fonts().get(face).width(s, size, tracking)
}

/// Splits `text` into lines no wider than `max` (words are never cut unless longer than a line).
pub fn wrap(text: &str, face: Face, size: f32, max: f32) -> Vec<String> {
    let mut out = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if width(face, size, 0.0, &candidate) <= max || line.is_empty() {
                line = candidate;
            } else {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            }
        }
        out.push(line);
    }
    out
}

/// A run of text in one face, for paragraphs mixing regular and bold.
struct Span {
    text: String,
    face: Face,
}

/// Lays out spans as a paragraph; returns lines of (x offset, text, face).
fn wrap_spans(spans: &[Span], size: f32, max: f32) -> Vec<Vec<(f32, String, Face)>> {
    let mut words: Vec<(String, Face, bool)> = vec![]; // (word, face, followed by space)
    for s in spans {
        let parts: Vec<&str> = s.text.split(' ').collect();
        for (i, p) in parts.iter().enumerate() {
            if p.is_empty() && i > 0 {
                if let Some(last) = words.last_mut() {
                    last.2 = true;
                }
                continue;
            }
            words.push((p.to_string(), s.face, i + 1 < parts.len()));
        }
    }
    let mut lines: Vec<Vec<(f32, String, Face)>> = vec![vec![]];
    let mut x = 0.0;
    for (word, face, space_after) in words {
        let ww = width(face, size, 0.0, &word);
        if x + ww > max && x > 0.0 {
            lines.push(vec![]);
            x = 0.0;
        }
        let line = lines.last_mut().unwrap();
        line.push((x, word.clone(), face));
        x += ww;
        if space_after {
            x += width(face, size, 0.0, " ");
        }
    }
    lines
}

/// Swaps characters the face can't draw (narrow no-break space…) for ones it can,
/// so the preview and the PDF show the same thing.
fn printable(face: Face, s: &str) -> String {
    let fd = fonts().get(face);
    let has = |c: char| fd.face.glyph_index(c).is_some();
    s.chars()
        .map(|c| match c {
            '\u{202F}' if !has(c) => if has('\u{00A0}') { '\u{00A0}' } else { ' ' },
            '−' if !has(c) => '-',
            _ => c,
        })
        .collect()
}

// MARK: - Builder

struct Builder {
    pages: Vec<Vec<Op>>,
    y: f32,
}

impl Builder {
    fn ops(&mut self) -> &mut Vec<Op> {
        self.pages.last_mut().unwrap()
    }

    /// Text whose top is at `top`; returns nothing, callers advance `y` themselves.
    fn text(&mut self, x: f32, top: f32, s: &str, face: Face, size: f32, color: Rgb, tracking: f32) {
        if s.is_empty() {
            return;
        }
        let y = top + fonts().get(face).ascent(size);
        self.ops().push(Op::Text { x, y, face, size, color, text: printable(face, s), tracking });
    }

    fn text_right(&mut self, right: f32, top: f32, s: &str, face: Face, size: f32, color: Rgb, tracking: f32) {
        let w = width(face, size, tracking, s) - tracking;
        self.text(right - w, top, s, face, size, color, tracking);
    }

    fn eyebrow(&mut self, x: f32, top: f32, s: &str, color: Rgb) {
        self.text(x, top, &s.to_uppercase(), Face::Demi, 6.6, color, 1.3);
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Rgb, radius: f32) {
        self.ops().push(Op::Rect { x, y, w, h, fill: Some(fill), stroke: None, radius });
    }

    fn hline(&mut self, x1: f32, x2: f32, y: f32, width: f32, color: Rgb) {
        self.ops().push(Op::Line { x1, y1: y, x2, y2: y, width, color });
    }
}

// MARK: - Layout

pub fn layout(c: &Ctx) -> Vec<Vec<Op>> {
    let accent = Rgb::hex(&c.profile.accent_hex);
    let footer = footer_lines(c);
    let footer_h = 14.0 + footer.len() as f32 * 7.5 + 4.0;
    let limit = PAGE_H - BOTTOM - footer_h - 10.0;

    let mut b = Builder { pages: vec![vec![]], y: TOP };
    header(&mut b, c, accent);
    table_header(&mut b);

    for (i, item) in c.doc.items.iter().enumerate() {
        let h = item_height(item);
        if b.y + h > limit && i > 0 {
            continuation(&mut b, c, accent);
        }
        item_block(&mut b, item, c);
    }

    let totals_h = totals_height(c);
    if b.y + totals_h > limit {
        continuation(&mut b, c, accent);
    }
    totals(&mut b, c, accent);

    let bottom_h = bottom_height(c);
    if bottom_h > 0.0 {
        if b.y + bottom_h > limit {
            continuation(&mut b, c, accent);
        }
        bottom_blocks(&mut b, c, accent);
    }

    let n = b.pages.len();
    for (i, page) in b.pages.iter_mut().enumerate() {
        let mut fb = Builder { pages: vec![std::mem::take(page)], y: 0.0 };
        draw_footer(&mut fb, &footer, footer_h, if n > 1 { Some((i + 1, n)) } else { None });
        *page = fb.pages.pop().unwrap();
    }
    b.pages
}

fn header(b: &mut Builder, c: &Ctx, accent: Rgb) {
    let p = c.profile;
    let doc = c.doc;
    let mut y = TOP;

    // Right: "Facture" + number.
    b.text_right(R, TOP - 8.0, doc.kind.label(), Face::Display, 30.0, INK, 0.0);
    b.text_right(R, TOP + 31.0, &format!("N° {}", doc.number()), Face::Demi, 9.5, accent, 1.6);

    // Left: identity.
    if let (Some((w, h)), true) = (c.logo_size, p.logo_b64.is_some()) {
        let (mw, mh) = (150.0, 46.0);
        let s = (mw / w as f32).min(mh / h as f32);
        b.ops().push(Op::Image { img: Img::Logo, x: SIDE, y, w: w as f32 * s, h: h as f32 * s });
        y += h as f32 * s + 8.0;
    }
    b.text(SIDE, y, &p.name.to_uppercase(), Face::Demi, 13.5, INK, 2.4);
    y += 19.0;
    if !p.status_mention.trim().is_empty() {
        b.text(SIDE, y, p.status_mention.trim(), Face::Regular, 8.0, MUTED, 0.0);
        y += 11.0;
    }
    if !p.tagline.trim().is_empty() {
        b.text(SIDE, y, p.tagline.trim(), Face::Regular, 8.5, MUTED, 0.0);
        y += 12.0;
    }
    y += 4.0;
    let city = [p.postal_code.trim(), p.city.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    let address = [p.street.trim(), city.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
    let contact = [p.phone.trim(), p.email.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
    for line in [address, contact] {
        if !line.is_empty() {
            b.text(SIDE, y, &line, Face::Regular, 8.0, MUTED, 0.0);
            y += 10.5;
        }
    }
    y += 6.0;
    b.rect(SIDE, y, 34.0, 2.0, accent, 0.0);
    y += 14.0;

    // Two columns: client, meta card.
    let col = (W - 24.0) / 2.0;
    let mut ly = y;
    b.eyebrow(SIDE, ly, "Adressé à", accent);
    ly += 13.0;
    let mut lines: Vec<(String, bool)> = vec![];
    match c.client {
        Some(cl) => {
            lines.push((cl.name.clone(), true));
            if !cl.contact.trim().is_empty() {
                lines.push((format!("À l’attention de {}", cl.contact.trim()), false));
            }
            if !cl.street.trim().is_empty() {
                for l in cl.street.trim().split('\n') {
                    lines.push((l.to_string(), false));
                }
            }
            if !cl.city_line().is_empty() {
                lines.push((cl.city_line(), false));
            }
            if !cl.siret.trim().is_empty() {
                lines.push((format!("SIRET {}", fmt::siret(&cl.siret)), false));
            }
        }
        None => lines.push(("—".into(), false)),
    }
    for (text, strong) in lines {
        if strong {
            for l in wrap(&text, Face::Demi, 10.0, col) {
                b.text(SIDE, ly, &l, Face::Demi, 10.0, INK, 0.0);
                ly += 14.0;
            }
        } else {
            for l in wrap(&text, Face::Regular, 9.0, col) {
                b.text(SIDE, ly, &l, Face::Regular, 9.0, INK_SOFT, 0.0);
                ly += 12.5;
            }
        }
    }

    let cx = SIDE + col + 24.0;
    let label_w = 70.0;
    let value_w = col - 24.0 - label_w;
    let mut cells: Vec<(&str, String)> = vec![];
    match doc.kind {
        DocKind::Devis => {
            cells.push(("Date", fmt::date(doc.date)));
            if doc.validity_days > 0 {
                cells.push(("Validité", format!("{} jours", doc.validity_days)));
            }
        }
        DocKind::Facture => {
            cells.push(("Émise le", fmt::date(doc.date)));
            cells.push(("Échéance", fmt::date(doc.due_date)));
            if let Some(n) = &c.source_devis_number {
                cells.push(("Devis", format!("N° {n}")));
            }
            if !doc.service_period.trim().is_empty() {
                cells.push(("Prestation", doc.service_period.trim().to_string()));
            }
        }
    }
    if !doc.reference.trim().is_empty() {
        cells.push(("Référence", doc.reference.trim().to_string()));
    }
    let rows: Vec<(&str, Vec<String>)> = cells.iter().map(|(l, v)| (*l, wrap(v, Face::Medium, 9.0, value_w))).collect();
    let card_h = 20.0 + rows.iter().map(|(_, v)| v.len() as f32 * 12.0).sum::<f32>() + (rows.len().saturating_sub(1)) as f32 * 5.0;
    b.rect(cx, y - 4.0, col, card_h, PAPER, 4.0);
    let mut cy = y + 6.0;
    for (label, vals) in rows {
        b.eyebrow(cx + 12.0, cy + 2.0, label, MUTED);
        for v in &vals {
            b.text(cx + 12.0 + label_w, cy, v, Face::Medium, 9.0, INK, 0.0);
            cy += 12.0;
        }
        cy += 5.0;
    }

    b.y = ly.max(y - 4.0 + card_h) + 14.0;

    // Intro with the prestation in bold.
    let intro = doc.intro.trim();
    let paras: Vec<&str> = if intro.is_empty() { vec![] } else { intro.split('\n').collect() };
    let prestation = doc.prestation.trim().trim_end_matches('.');
    let n = paras.len();
    for (i, para) in paras.iter().enumerate() {
        let mut spans = vec![Span { text: para.to_string(), face: Face::Regular }];
        if i + 1 == n && !prestation.is_empty() {
            spans.push(Span { text: format!(" {prestation}."), face: Face::Demi });
        }
        for line in wrap_spans(&spans, 9.0, W) {
            for (x, t, f) in line {
                b.text(SIDE + x, b.y, &t, f, 9.0, INK_SOFT, 0.0);
            }
            b.y += 13.5;
        }
        b.y += 3.0;
    }
    if paras.is_empty() && !prestation.is_empty() {
        let spans = vec![Span { text: "Prestation :".into(), face: Face::Regular }, Span { text: format!(" {prestation}."), face: Face::Demi }];
        for line in wrap_spans(&spans, 9.0, W) {
            for (x, t, f) in line {
                b.text(SIDE + x, b.y, &t, f, 9.0, INK_SOFT, 0.0);
            }
            b.y += 13.5;
        }
    }
    b.y += 6.0;
}

fn table_header(b: &mut Builder) {
    b.eyebrow(SIDE, b.y, "Désignation", MUTED);
    let w = width(Face::Demi, 6.6, 1.3, "MONTANT") - 1.3;
    b.eyebrow(R - w, b.y, "Montant", MUTED);
    b.y += 11.0;
    b.hline(SIDE, R, b.y, 1.0, INK);
    b.y += 9.0;
}

fn continuation(b: &mut Builder, c: &Ctx, accent: Rgb) {
    b.pages.push(vec![]);
    b.y = TOP;
    b.text(SIDE, b.y, &c.profile.name.to_uppercase(), Face::Demi, 9.0, INK, 1.6);
    b.text_right(R, b.y, &format!("{} N° {} — suite", c.doc.kind.label(), c.doc.number()), Face::Demi, 8.0, accent, 0.8);
    b.y += 26.0;
    table_header(b);
}

struct ItemRows {
    title: Vec<String>,
    details: Vec<(Vec<String>, Option<f64>)>,
    note: Vec<String>,
}

fn item_rows(item: &LineItem) -> ItemRows {
    let title_w = W - 110.0;
    let detail_w = DETAIL_AMOUNT_RIGHT - 50.0 - (SIDE + 12.0);
    let title = if item.title.trim().is_empty() { "Article".to_string() } else { item.title.trim().to_string() };
    let mut details: Vec<(Vec<String>, Option<f64>)> = item
        .details
        .iter()
        .filter(|d| !d.label.trim().is_empty() || d.amount.is_some())
        .map(|d| (wrap(d.label.trim(), Face::Regular, 8.0, detail_w), d.amount))
        .collect();
    if (item.quantity - 1.0).abs() > 1e-9 {
        details.push((vec![format!("{} × {}", fmt::number(item.quantity), fmt::euro(item.unit_price()))], None));
    }
    ItemRows {
        title: wrap(&title, Face::Demi, 10.5, title_w),
        details,
        note: if item.note.trim().is_empty() { vec![] } else { wrap(item.note.trim(), Face::Italic, 8.0, W - 12.0) },
    }
}

fn item_height(item: &LineItem) -> f32 {
    let r = item_rows(item);
    let mut h = r.title.len() as f32 * 14.0 + 3.0;
    h += r.details.iter().map(|(l, _)| l.len() as f32 * 11.5).sum::<f32>();
    h += r.note.len() as f32 * 11.5;
    h + 16.0
}

fn item_block(b: &mut Builder, item: &LineItem, c: &Ctx) {
    let r = item_rows(item);
    let top = b.y;
    for (i, t) in r.title.iter().enumerate() {
        b.text(SIDE, b.y, t, Face::Demi, 10.5, INK, 0.0);
        if i == 0 {
            b.text_right(R, b.y, &fmt::euro(item.price()), Face::Demi, 10.5, INK, 0.0);
        }
        b.y += 14.0;
    }
    if c.profile.vat.subject_to_vat {
        b.text_right(R, top + 14.0, &format!("TVA {}", fmt::percent(item.vat_rate)), Face::Regular, 7.0, FAINT, 0.0);
    }
    b.y += 3.0;
    for (lines, amount) in &r.details {
        for (i, l) in lines.iter().enumerate() {
            b.text(SIDE + 12.0, b.y, l, Face::Regular, 8.0, MUTED, 0.0);
            if i == 0 {
                if let Some(a) = amount {
                    b.text_right(DETAIL_AMOUNT_RIGHT, b.y, &fmt::euro(*a), Face::Regular, 8.0, MUTED, 0.0);
                }
            }
            b.y += 11.5;
        }
    }
    for l in &r.note {
        b.text(SIDE + 12.0, b.y, l, Face::Italic, 8.0, FAINT, 0.0);
        b.y += 11.5;
    }
    b.y += 5.0;
    b.hline(SIDE, R, b.y, 0.6, HAIRLINE);
    b.y += 11.0;
}

fn left_notes(c: &Ctx) -> Vec<(String, Face)> {
    let mut v = vec![];
    if !c.profile.vat.subject_to_vat && !c.profile.vat.franchise_mention.trim().is_empty() {
        v.push((c.profile.vat.franchise_mention.trim().to_string(), Face::Regular));
    }
    if c.doc.kind == DocKind::Devis && c.doc.deposit_percent > 0.0 && !c.profile.deposit_note.trim().is_empty() {
        let note = c.profile.deposit_note.replace("{pct}", &fmt::number(c.doc.deposit_percent));
        v.push((format!("{}.", note.trim().trim_end_matches('.')), Face::Italic));
    }
    v
}

fn totals_rows(c: &Ctx) -> (Vec<(String, String)>, (String, f64), Vec<(String, String)>) {
    let vat = &c.profile.vat;
    let t = c.doc.totals(vat);
    let mut before = vec![];
    let mut after = vec![];
    if vat.subject_to_vat {
        before.push(("Total HT".to_string(), fmt::euro(t.ht)));
        for (rate, _, amount) in &t.vat_lines {
            before.push((format!("TVA {}", fmt::percent(*rate)), fmt::euro(*amount)));
        }
    }
    let band = match c.doc.kind {
        DocKind::Devis => {
            if c.doc.deposit_percent > 0.0 {
                after.push((
                    format!("Acompte à la commande ({} %)", fmt::number(c.doc.deposit_percent)),
                    fmt::euro(c.doc.deposit_amount(vat)),
                ));
            }
            (if vat.subject_to_vat { "Total TTC" } else { "Total" }.to_string(), t.ttc)
        }
        DocKind::Facture => {
            if c.doc.deposit_paid > 0.0 {
                before.push((if vat.subject_to_vat { "Total TTC" } else { "Total" }.into(), fmt::euro(t.ttc)));
                before.push(("Acompte versé".into(), format!("− {}", fmt::euro(c.doc.deposit_paid))));
                ("Reste à payer".to_string(), c.doc.amount_due(vat))
            } else if c.doc.is_paid {
                ("Total payé".to_string(), t.ttc)
            } else {
                ("Total à payer".to_string(), t.ttc)
            }
        }
    };
    (before, band, after)
}

fn totals_height(c: &Ctx) -> f32 {
    let (before, _, after) = totals_rows(c);
    let right = (before.len() + after.len()) as f32 * 24.0 + 36.0;
    let left: f32 = left_notes(c).iter().map(|(t, f)| wrap(t, *f, 7.5, W - TOTALS_W - 24.0).len() as f32 * 11.0 + 5.0).sum();
    right.max(left) + 26.0
}

fn totals(b: &mut Builder, c: &Ctx, accent: Rgb) {
    b.y += 2.0;
    let top = b.y;
    let x = R - TOTALS_W;
    let (before, band, after) = totals_rows(c);

    let mut ly = top + 4.0;
    for (text, face) in left_notes(c) {
        for l in wrap(&text, face, 7.5, W - TOTALS_W - 24.0) {
            b.text(SIDE, ly, &l, face, 7.5, MUTED, 0.0);
            ly += 11.0;
        }
        ly += 5.0;
    }

    let mut y = top;
    let row = |b: &mut Builder, y: &mut f32, label: &str, value: &str| {
        b.text(x + 12.0, *y + 6.0, label, Face::Regular, 9.0, MUTED, 0.0);
        b.text_right(R - 12.0, *y + 5.0, value, Face::Demi, 10.0, INK, 0.0);
        *y += 24.0;
        b.hline(x, R, *y - 2.0, 0.6, HAIRLINE);
    };
    for (l, v) in &before {
        row(b, &mut y, l, v);
    }
    y += 2.0;
    b.rect(x, y, TOTALS_W, 33.0, accent, 4.0);
    b.text(x + 14.0, y + 13.0, &band.0.to_uppercase(), Face::Demi, 7.5, WHITE, 1.4);
    b.text_right(R - 14.0, y + 7.5, &fmt::euro(band.1), Face::Demi, 15.0, WHITE, 0.4);
    y += 37.0;
    for (l, v) in &after {
        row(b, &mut y, l, v);
    }
    b.y = y.max(ly) + 22.0;
}

fn bank_rows(p: &Profile) -> Vec<(&'static str, String)> {
    let mut v = vec![];
    if !p.bank.trim().is_empty() {
        v.push(("Banque", p.bank.trim().to_string()));
    }
    if !p.holder.trim().is_empty() {
        v.push(("Titulaire", p.holder.trim().to_string()));
    }
    if !p.iban.trim().is_empty() {
        v.push(("IBAN", fmt::iban(&p.iban)));
    }
    if !p.bic.trim().is_empty() {
        v.push(("BIC", p.bic.trim().to_string()));
    }
    v
}

fn bottom_height(c: &Ctx) -> f32 {
    let bank = bank_rows(c.profile);
    let bank_h = if bank.is_empty() { 0.0 } else { 36.0 + bank.len() as f32 * 14.0 };
    match c.doc.kind {
        DocKind::Devis => bank_h.max(92.0),
        DocKind::Facture => bank_h.max(70.0),
    }
}

fn bottom_blocks(b: &mut Builder, c: &Ctx, accent: Rgb) {
    let p = c.profile;
    let top = b.y;
    let bank = bank_rows(p);
    let card_w = 245.0;
    let h = bottom_height(c);
    if !bank.is_empty() {
        let card_h = 36.0 + bank.len() as f32 * 14.0;
        b.rect(SIDE, top, card_w, card_h.max(if c.doc.kind == DocKind::Devis { h } else { 0.0 }), PAPER, 4.0);
        b.eyebrow(SIDE + 14.0, top + 13.0, "Règlement par virement", accent);
        let mut y = top + 28.0;
        for (l, v) in bank {
            b.text(SIDE + 14.0, y + 0.5, l, Face::Regular, 8.0, MUTED, 0.0);
            b.text(SIDE + 62.0, y, &v, Face::Medium, 9.0, INK, 0.0);
            y += 14.0;
        }
    }
    let rx = SIDE + card_w + 16.0;
    let rw = R - rx;
    match c.doc.kind {
        DocKind::Facture => {
            b.eyebrow(rx + 4.0, top + 13.0, "Conditions", accent);
            let text = if c.doc.is_paid {
                format!(
                    "Facture acquittée le {} ({}).",
                    fmt::date(c.doc.paid_date.unwrap_or(c.doc.date)),
                    c.doc.payment_method.label().to_lowercase()
                )
            } else {
                format!(
                    "Paiement par virement au plus tard le {}, en indiquant le n° {} en référence.",
                    fmt::date(c.doc.due_date),
                    c.doc.number()
                )
            };
            let mut y = top + 28.0;
            for l in wrap(&text, Face::Regular, 8.5, rw - 8.0) {
                b.text(rx + 4.0, y, &l, Face::Regular, 8.5, INK_SOFT, 0.0);
                y += 12.5;
            }
        }
        DocKind::Devis => {
            let bw = (rw - 10.0) / 2.0;
            // His box, with his signature.
            b.ops().push(Op::Rect { x: rx, y: top, w: bw, h, fill: None, stroke: Some((HAIRLINE, 0.8, false)), radius: 4.0 });
            b.eyebrow(rx + 12.0, top + 13.0, "Le prestataire", MUTED);
            if let (Some((iw, ih)), true) = (c.signature_size, p.signature_b64.is_some()) {
                let (mw, mh) = (bw - 24.0, h - 36.0);
                let s = (mw / iw as f32).min(mh / ih as f32);
                let (w, hh) = (iw as f32 * s, ih as f32 * s);
                b.ops().push(Op::Image { img: Img::Signature, x: rx + (bw - w) / 2.0, y: top + 28.0 + (mh - hh) / 2.0, w, h: hh });
            }
            // The client's box.
            let cx = rx + bw + 10.0;
            b.ops().push(Op::Rect { x: cx, y: top, w: bw, h, fill: None, stroke: Some((HAIRLINE, 0.8, true)), radius: 4.0 });
            b.eyebrow(cx + 12.0, top + 13.0, "Bon pour accord", MUTED);
            for (i, l) in ["Date, signature et mention", "« Bon pour accord »"].iter().enumerate() {
                let w = width(Face::Regular, 6.5, 0.0, l);
                b.text(cx + (bw - w) / 2.0, top + h - 28.0 + i as f32 * 9.0, l, Face::Regular, 6.5, FAINT, 0.0);
            }
        }
    }
    b.y = top + h + 10.0;
}

fn footer_lines(c: &Ctx) -> Vec<String> {
    let p = c.profile;
    let mut mentions = vec![];
    if !p.late_penalty_mention.trim().is_empty() {
        mentions.push(p.late_penalty_mention.trim().to_string());
    }
    if c.doc.kind == DocKind::Facture {
        if !p.recovery_mention.trim().is_empty() {
            mentions.push(p.recovery_mention.trim().to_string());
        }
        mentions.push("Pas d’escompte pour paiement anticipé.".into());
    }
    if !p.extra_mention.trim().is_empty() {
        mentions.push(p.extra_mention.trim().to_string());
    }
    wrap(&mentions.join(" "), Face::Regular, 6.0, W)
}

fn draw_footer(b: &mut Builder, lines: &[String], h: f32, page: Option<(usize, usize)>) {
    let p_top = PAGE_H - BOTTOM - h;
    b.hline(SIDE, R, p_top, 0.6, HAIRLINE);
    // The identity line above the mentions is added by `pages`.
    let mut ly = p_top + 22.0;
    for l in lines {
        b.text(SIDE, ly, l, Face::Regular, 6.0, FAINT, 0.0);
        ly += 7.5;
    }
    if let Some((i, n)) = page {
        b.text_right(R, p_top + 8.0, &format!("{i} / {n}"), Face::Regular, 7.0, FAINT, 0.0);
    }
}

/// The identity line of the footer ("Camille LEFÈVRE · SIRET … · N° Sécu …").
pub fn identity_line(p: &Profile) -> String {
    let mut parts = vec![p.name.trim().to_string()];
    if !p.status_mention.trim().is_empty() {
        parts.push(p.status_mention.trim().to_string());
    }
    if !p.siret.trim().is_empty() {
        parts.push(format!("SIRET {}", fmt::siret(&p.siret)));
    }
    if !p.secu.trim().is_empty() {
        parts.push(format!("N° Sécu {}", p.secu.trim()));
    }
    parts.retain(|s| !s.is_empty());
    parts.join("  ·  ")
}

/// Full layout including the footer identity line.
pub fn pages(c: &Ctx) -> Vec<Vec<Op>> {
    let mut pages = layout(c);
    let footer = footer_lines(c);
    let footer_h = 14.0 + footer.len() as f32 * 7.5 + 4.0;
    let p_top = PAGE_H - BOTTOM - footer_h;
    let id = identity_line(c.profile);
    for page in &mut pages {
        let y = p_top + 8.0 + fonts().get(Face::Regular).ascent(7.5);
        page.push(Op::Text { x: SIDE, y, face: Face::Regular, size: 7.5, color: INK, text: id.clone(), tracking: 0.0 });
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Document, Profile, Client) {
        let p = crate::legacy::seed().profile;
        let cl = Client { name: "Maison Solenn".into(), contact: "Alice Morel".into(), ..Default::default() };
        let mut d = Document { kind: DocKind::Facture, seq: 1, client_id: Some(cl.id), deposit_paid: 1200.0, ..Default::default() };
        for i in 0..4 {
            d.items.push(LineItem {
                title: format!("Article {i}"),
                details: vec![LineDetail { label: "détail".into(), amount: Some(100.0), ..Default::default() }],
                ..Default::default()
            });
        }
        (d, p, cl)
    }

    #[test]
    fn short_document_fits_one_page() {
        let (d, p, cl) = sample();
        let c = Ctx { doc: &d, client: Some(&cl), profile: &p, source_devis_number: None, signature_size: None, logo_size: None };
        assert_eq!(pages(&c).len(), 1);
    }

    #[test]
    fn long_document_flows_onto_more_pages() {
        let (mut d, p, cl) = sample();
        for i in 0..40 {
            d.items.push(LineItem { title: format!("Ligne {i}"), manual_price: 10.0, ..Default::default() });
        }
        let c = Ctx { doc: &d, client: Some(&cl), profile: &p, source_devis_number: None, signature_size: None, logo_size: None };
        let pages = pages(&c);
        assert!(pages.len() >= 2);
        for page in &pages {
            for op in page {
                if let Op::Text { y, .. } = op {
                    assert!(*y < PAGE_H);
                }
            }
        }
    }

    #[test]
    fn wrap_respects_width() {
        let lines = wrap("conception et réalisation de socles et éléments de scénographie", Face::Regular, 9.0, 120.0);
        assert!(lines.len() > 1);
        for l in lines {
            assert!(width(Face::Regular, 9.0, 0.0, &l) <= 120.0 || !l.contains(' '));
        }
    }
}
