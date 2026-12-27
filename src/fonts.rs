//! The macOS fonts used by the PDFs (Avenir Next + Didot) and the interface (SF).
//! Loaded once, shared by the layout (measuring), the PDF writer (embedding) and egui
//! (the live preview), so the preview and the PDF line up.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Regular,
    Medium,
    Demi,
    Italic,
    Display,
}

impl Face {
    pub const ALL: [Face; 5] = [Face::Regular, Face::Medium, Face::Demi, Face::Italic, Face::Display];
    pub fn egui_name(self) -> &'static str {
        match self {
            Face::Regular => "doc-regular",
            Face::Medium => "doc-medium",
            Face::Demi => "doc-demi",
            Face::Italic => "doc-italic",
            Face::Display => "doc-display",
        }
    }
}

pub struct FaceData {
    pub bytes: &'static [u8],
    pub index: u32,
    pub face: ttf_parser::Face<'static>,
    pub units_per_em: f32,
    pub ascender: f32,
    pub descender: f32,
    pub ps_name: String,
}

impl FaceData {
    pub fn glyph(&self, c: char) -> u16 {
        self.face
            .glyph_index(c)
            .or_else(|| self.face.glyph_index(match c {
                '\u{202F}' | '\u{00A0}' => ' ',
                '−' => '-',
                '’' => '\'',
                _ => '?',
            }))
            .map(|g| g.0)
            .unwrap_or(0)
    }

    pub fn advance(&self, gid: u16) -> f32 {
        self.face.glyph_hor_advance(ttf_parser::GlyphId(gid)).unwrap_or(0) as f32
    }

    /// Width in points of `text` at `size`, with `tracking` points added after each character.
    pub fn width(&self, text: &str, size: f32, tracking: f32) -> f32 {
        let mut w = 0.0;
        let mut n = 0;
        for c in text.chars() {
            w += self.advance(self.glyph(c));
            n += 1;
        }
        w * size / self.units_per_em + tracking * n as f32
    }

    pub fn ascent(&self, size: f32) -> f32 {
        self.ascender * size / self.units_per_em
    }
}

pub struct Fonts {
    faces: Vec<FaceData>,
    /// Interface font (San Francisco), if found.
    pub ui: Option<&'static [u8]>,
}

impl Fonts {
    pub fn get(&self, f: Face) -> &FaceData {
        &self.faces[Face::ALL.iter().position(|x| *x == f).unwrap()]
    }
}

const AVENIR: &str = "/System/Library/Fonts/Avenir Next.ttc";
const HELVETICA: &str = "/System/Library/Fonts/HelveticaNeue.ttc";
const DIDOT: &str = "/System/Library/Fonts/Supplemental/Didot.ttc";
const GEORGIA: &str = "/System/Library/Fonts/Supplemental/Georgia.ttf";

fn read_static(path: &str) -> Option<&'static [u8]> {
    std::fs::read(path).ok().map(|b| &*Box::leak(b.into_boxed_slice()))
}

fn find(bytes: &'static [u8], ps_names: &[&str]) -> Option<FaceData> {
    let count = ttf_parser::fonts_in_collection(bytes).unwrap_or(1);
    for wanted in ps_names {
        for i in 0..count {
            let Ok(face) = ttf_parser::Face::parse(bytes, i) else { continue };
            let name = face
                .names()
                .into_iter()
                .filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
                .find_map(|n| n.to_string().or_else(|| Some(n.name.iter().map(|b| *b as char).collect())))
                .unwrap_or_default();
            if name == *wanted {
                return Some(FaceData {
                    bytes,
                    index: i,
                    units_per_em: face.units_per_em() as f32,
                    ascender: face.ascender() as f32,
                    descender: face.descender() as f32,
                    face,
                    ps_name: name,
                });
            }
        }
    }
    None
}

fn load() -> Fonts {
    let avenir = read_static(AVENIR);
    let helvetica = read_static(HELVETICA);
    let pick = |names: &[&str], fallback: &[&str]| -> FaceData {
        avenir
            .and_then(|b| find(b, names))
            .or_else(|| helvetica.and_then(|b| find(b, fallback)))
            .expect("Aucune police système (Avenir Next / Helvetica Neue) n’a été trouvée")
    };
    let regular = pick(&["AvenirNext-Regular"], &["HelveticaNeue"]);
    let medium = pick(&["AvenirNext-Medium"], &["HelveticaNeue-Medium"]);
    let demi = pick(&["AvenirNext-DemiBold"], &["HelveticaNeue-Bold"]);
    let italic = pick(&["AvenirNext-Italic"], &["HelveticaNeue-Italic"]);
    let display = read_static(DIDOT)
        .and_then(|b| find(b, &["Didot"]))
        .or_else(|| read_static(GEORGIA).and_then(|b| find(b, &["Georgia"])))
        .unwrap_or_else(|| pick(&["AvenirNext-Regular"], &["HelveticaNeue"]));
    Fonts {
        faces: vec![regular, medium, demi, italic, display],
        ui: read_static("/System/Library/Fonts/SFNS.ttf"),
    }
}

pub fn fonts() -> &'static Fonts {
    static F: OnceLock<Fonts> = OnceLock::new();
    F.get_or_init(load)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_fonts_are_found() {
        let f = fonts();
        assert_eq!(f.get(Face::Regular).ps_name, "AvenirNext-Regular");
        assert_eq!(f.get(Face::Display).ps_name, "Didot");
        assert!(f.get(Face::Demi).width("Facture", 10.0, 0.0) > 20.0);
    }
}

