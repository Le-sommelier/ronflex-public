//! Pièces externes: supplier quotes, supplier invoices and other files attached to a
//! devis or a facture.
//!
//! The metadata is an ordinary synced record (`pieces/<id>.json`). The file is copied once
//! into the data folder, under a tidy path computed when it is attached:
//!
//! ```text
//! Pièces externes/
//!   2026/
//!     Devis 026021 - Galerie Corail/
//!       Devis chêne Bois&Co [3f9a1c2e].pdf
//!   À classer/            ← pieces attached to nothing
//!   _Corbeille/           ← deleted pieces (never unlinked on Drive)
//! ```
//!
//! Files are never renamed or moved automatically afterwards: with two Macs on Google
//! Drive, automatic moves would race and create conflict copies. The `[id8]` suffix lets
//! the app find a file again if it was moved by hand or renamed by Drive.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::model::*;
use crate::store::{write_atomic, Kind, Store};

pub const FILES_DIR: &str = "Pièces externes";
pub const TRASH_DIR: &str = "_Corbeille";
pub const UNSORTED_DIR: &str = "À classer";
const MAX_SIZE: u64 = 80 * 1024 * 1024;

/// File types offered in the picker.
pub const EXTENSIONS: [&str; 9] = ["pdf", "png", "jpg", "jpeg", "heic", "webp", "tif", "tiff", "gif"];

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Makes a string safe as a file or folder name on macOS and Google Drive.
pub fn sanitize(s: &str, max_chars: usize) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if "/\\:*?\"<>|\n\r\t".contains(c) { '-' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c == ' ' || c == '-').to_string();
    let cut: String = cleaned.chars().take(max_chars).collect();
    if cut.is_empty() {
        "Sans nom".into()
    } else {
        cut.trim_end().to_string()
    }
}

/// Folder (relative to the data folder) for the pieces of a document.
pub fn folder_for(store: &Store, doc: Option<&Document>) -> PathBuf {
    let base = PathBuf::from(FILES_DIR);
    match doc {
        Some(d) => {
            let client = store.client(d.client_id).map(|c| format!(" - {}", sanitize(c.display_name(), 40))).unwrap_or_default();
            base.join(d.year.to_string()).join(format!("{} {}{client}", d.kind.label(), d.number()))
        }
        None => base.join(UNSORTED_DIR),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Attached {
    Added(Uuid),
    /// The same file is already attached to this document.
    AlreadyThere(Uuid),
}

/// Copies `src` into the data folder and creates its record. The source is left alone.
pub fn attach(store: &mut Store, src: &Path, doc_id: Option<Uuid>) -> Result<Attached, String> {
    let meta = fs::metadata(src).map_err(|e| format!("Fichier illisible : {e}"))?;
    if !meta.is_file() {
        return Err("Seuls les fichiers peuvent être joints (pas les dossiers).".into());
    }
    if meta.len() > MAX_SIZE {
        return Err(format!("Fichier trop lourd ({} Mo, maximum {} Mo).", meta.len() / 1_048_576, MAX_SIZE / 1_048_576));
    }
    let bytes = fs::read(src).map_err(|e| format!("Fichier illisible : {e}"))?;
    let sha = sha256_hex(&bytes);
    if let Some(existing) = store.attachments.iter().find(|a| !a.deleted && a.doc_id == doc_id && a.sha256 == sha) {
        return Ok(Attached::AlreadyThere(existing.id));
    }

    let original = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "pièce".into());
    let stem = src.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "pièce".into());
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut att = Attachment {
        doc_id,
        title: stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" "),
        original_name: original,
        sha256: sha,
        size: meta.len(),
        ..Default::default()
    };
    let doc = doc_id.and_then(|id| store.doc(id)).cloned();
    if let Some(d) = &doc {
        // A supplier invoice usually comes with a facture, a quote with a devis.
        if d.kind == DocKind::Facture {
            att.kind = PieceKind::Facture;
        }
    }
    let name = if ext.is_empty() {
        format!("{} [{}]", sanitize(&stem, 70), att.short_id())
    } else {
        format!("{} [{}].{ext}", sanitize(&stem, 70), att.short_id())
    };
    let rel = folder_for(store, doc.as_ref()).join(name);
    write_atomic(&store.dir.join(&rel), &bytes).map_err(|e| format!("Copie impossible : {e}"))?;
    att.rel_path = rel.to_string_lossy().to_string();
    let id = att.id;
    store.attachments.push(att);
    store.touch(Kind::Attachment, id);
    Ok(Attached::Added(id))
}

/// Where the file is now. Usually `rel_path`; otherwise found by its `[id8]` suffix
/// anywhere under `Pièces externes/` (moved by hand, or renamed by Drive). None while
/// Google Drive hasn't downloaded it yet. Touches the disk: call it off the UI thread.
pub fn locate(dir: &Path, att: &Attachment) -> Option<PathBuf> {
    let direct = dir.join(&att.rel_path);
    if direct.is_file() {
        return Some(direct);
    }
    let tag = format!("[{}]", att.short_id());
    find_by_tag(&dir.join(FILES_DIR), &tag, 0)
}

fn find_by_tag(dir: &Path, tag: &str, depth: usize) -> Option<PathBuf> {
    if depth > 4 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    let mut subdirs = vec![];
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            subdirs.push(p);
        } else if p.file_name().map(|n| n.to_string_lossy().contains(tag)).unwrap_or(false) {
            return Some(p);
        }
    }
    subdirs.into_iter().find_map(|d| find_by_tag(&d, tag, depth + 1))
}

/// Deletes a piece: the file goes to `Pièces externes/_Corbeille/`, the record becomes a
/// tombstone (synced to the other Mac).
pub fn trash(store: &mut Store, id: Uuid) -> Result<(), String> {
    let Some(att) = store.attachments.iter().find(|a| a.id == id).cloned() else { return Ok(()) };
    if let Some(path) = locate(&store.dir, &att) {
        let bin = store.dir.join(FILES_DIR).join(TRASH_DIR);
        fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        let target = bin.join(path.file_name().unwrap());
        fs::rename(&path, &target).map_err(|e| format!("Impossible de mettre la pièce à la corbeille : {e}"))?;
        if let Some(a) = store.attachments.iter_mut().find(|a| a.id == id) {
            a.rel_path = target.strip_prefix(&store.dir).unwrap_or(&target).to_string_lossy().to_string();
        }
    }
    store.delete(Kind::Attachment, id);
    Ok(())
}

/// Pieces shown with a document: its own, then (for a facture) those of the devis it
/// came from. The flag is true for the inherited ones.
pub fn for_doc<'a>(store: &'a Store, doc: &Document) -> Vec<(&'a Attachment, bool)> {
    let live = |id: Uuid| store.attachments.iter().filter(move |a| !a.deleted && a.doc_id == Some(id));
    let mut v: Vec<(&Attachment, bool)> = live(doc.id).map(|a| (a, false)).collect();
    if let Some(src) = doc.source_devis_id {
        v.extend(live(src).map(|a| (a, true)));
    }
    v.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.date.cmp(&b.0.date)).then(a.0.created_at.cmp(&b.0.created_at)));
    v
}

/// Sum of the supplier amounts entered for a document's pieces (devis fournisseurs and
/// factures fournisseurs), to compare with what he charges.
pub fn supplier_cost(pieces: &[(&Attachment, bool)]) -> Option<f64> {
    let amounts: Vec<f64> = pieces.iter().filter(|(a, _)| a.kind != PieceKind::Autre).filter_map(|(a, _)| a.amount_ht).collect();
    if amounts.is_empty() {
        return None;
    }
    // A supplier invoice replaces the quote of the same supplier: count each supplier's
    // invoices if there are any, otherwise their quotes.
    let mut by_supplier: std::collections::BTreeMap<String, (f64, f64)> = Default::default();
    for (a, _) in pieces {
        let Some(v) = a.amount_ht else { continue };
        let e = by_supplier.entry(a.supplier.trim().to_lowercase()).or_default();
        match a.kind {
            PieceKind::Devis => e.0 += v,
            PieceKind::Facture => e.1 += v,
            PieceKind::Autre => {}
        }
    }
    Some(by_supplier.values().map(|(q, i)| if *i > 0.0 { *i } else { *q }).sum())
}

/// Supplier names already used, for the suggestions.
pub fn suppliers(store: &Store) -> Vec<String> {
    let mut v: Vec<String> = store.attachments.iter().filter(|a| !a.deleted).map(|a| a.supplier.trim().to_string()).filter(|s| !s.is_empty()).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup_by_key(|s| s.to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("ronflex-pieces-{name}-{}", Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn setup(name: &str) -> (PathBuf, Store, Uuid, PathBuf) {
        let dir = tmp(name);
        let mut s = Store::open(&dir.join("data")).unwrap();
        let cid = s.add_client(Client { name: "Galerie: Corail/Paris".into(), ..Default::default() });
        let mut d = s.new_document(DocKind::Devis);
        d.client_id = Some(cid);
        d.year = 2026;
        d.seq = 21;
        let did = s.add_document(d);
        let src = dir.join("Devis_chêne Bois&Co.pdf");
        fs::write(&src, b"%PDF-1.4 fake").unwrap();
        (dir, s, did, src)
    }

    #[test]
    fn attach_copies_into_a_tidy_folder() {
        let (dir, mut s, did, src) = setup("tidy");
        let Attached::Added(id) = attach(&mut s, &src, Some(did)).unwrap() else { panic!() };
        let a = s.attachments.iter().find(|a| a.id == id).unwrap();
        assert!(a.rel_path.starts_with("Pièces externes/2026/Devis 026021 - Galerie- Corail-Paris/"), "{}", a.rel_path);
        assert!(a.rel_path.ends_with(&format!("[{}].pdf", a.short_id())));
        assert_eq!(a.title, "Devis chêne Bois&Co");
        assert!(s.dir.join(&a.rel_path).is_file());
        assert!(src.is_file(), "the source must not be moved");
        // Same file again on the same devis: not duplicated.
        assert_eq!(attach(&mut s, &src, Some(did)).unwrap(), Attached::AlreadyThere(id));
        // Its metadata syncs like any record.
        s.flush();
        let other = Store::open(&s.dir).unwrap();
        assert_eq!(other.attachments.len(), 1);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn file_is_found_again_after_a_move_and_missing_while_syncing() {
        let (dir, mut s, did, src) = setup("move");
        let Attached::Added(id) = attach(&mut s, &src, Some(did)).unwrap() else { panic!() };
        let a = s.attachments.iter().find(|a| a.id == id).unwrap().clone();
        let moved = s.dir.join(FILES_DIR).join("Rangé à la main").join(std::path::Path::new(&a.rel_path).file_name().unwrap());
        fs::create_dir_all(moved.parent().unwrap()).unwrap();
        fs::rename(s.dir.join(&a.rel_path), &moved).unwrap();
        assert_eq!(locate(&s.dir, &a), Some(moved.clone()));
        // Metadata arrived from the other Mac but not the file yet.
        fs::remove_file(&moved).unwrap();
        assert_eq!(locate(&s.dir, &a), None);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn facture_shows_the_pieces_of_its_devis_and_trash_keeps_the_file() {
        let (dir, mut s, did, src) = setup("facture");
        let Attached::Added(id) = attach(&mut s, &src, Some(did)).unwrap() else { panic!() };
        let f = s.facture_from_devis(did).unwrap();
        let fid = s.add_document(f);
        let f = s.doc(fid).unwrap().clone();
        let pieces = for_doc(&s, &f);
        assert_eq!(pieces.len(), 1);
        assert!(pieces[0].1, "inherited from the devis");

        trash(&mut s, id).unwrap();
        assert!(for_doc(&s, &f).is_empty());
        let a = s.attachments.iter().find(|a| a.id == id).unwrap();
        assert!(a.deleted);
        assert!(a.rel_path.contains("_Corbeille"));
        assert!(s.dir.join(&a.rel_path).is_file(), "file kept in the corbeille");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn supplier_cost_prefers_invoices_over_quotes() {
        let q = Attachment { supplier: "Bois & Co".into(), kind: PieceKind::Devis, amount_ht: Some(600.0), ..Default::default() };
        let i = Attachment { supplier: "bois & co".into(), kind: PieceKind::Facture, amount_ht: Some(640.0), ..Default::default() };
        let other = Attachment { supplier: "Laiton SA".into(), kind: PieceKind::Devis, amount_ht: Some(300.0), ..Default::default() };
        assert_eq!(supplier_cost(&[(&q, false), (&other, false)]), Some(900.0));
        assert_eq!(supplier_cost(&[(&q, false), (&i, false), (&other, true)]), Some(940.0));
        assert_eq!(supplier_cost(&[]), None);
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(sanitize("  a/b:c  ", 20), "a-b-c");
        assert_eq!(sanitize("...", 20), "Sans nom");
    }
}
