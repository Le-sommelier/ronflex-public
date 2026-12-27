//! Everything that leaves the app: PDF files, e-mails in Mail, the livre des recettes.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::fmt;
use crate::model::{DocKind, Document};
use crate::store::{write_atomic, Store};

fn safe(s: &str) -> String {
    s.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect::<String>().trim().to_string()
}

pub fn pdf_file_name(store: &Store, doc: &Document) -> String {
    let client = store.client(doc.client_id).map(|c| format!(" - {}", safe(c.display_name()))).unwrap_or_default();
    format!("{} {}{}.pdf", doc.kind.label(), doc.number(), client)
}

/// Writes the PDF into the data folder's `PDF/<year>/` (so it is on Google Drive too).
pub fn save_pdf(store: &Store, doc: &Document) -> Result<PathBuf, String> {
    let dir = store.pdf_dir().join(doc.year.to_string());
    let path = dir.join(pdf_file_name(store, doc));
    let bytes = crate::pdf::document_pdf(store, doc);
    write_atomic(&path, &bytes).map_err(|e| format!("PDF non enregistré : {e}"))?;
    Ok(path)
}

pub fn open(path: &Path) {
    let _ = Command::new("open").arg(path).spawn();
}

pub fn reveal(path: &Path) {
    let _ = Command::new("open").arg("-R").arg(path).spawn();
}

pub fn open_url(url: &str) {
    let _ = Command::new("open").arg(url).spawn();
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MailKind {
    Send,
    Reminder,
}

pub fn subject(doc: &Document, kind: MailKind) -> String {
    let base = format!(
        "{} N° {}{}",
        doc.kind.label(),
        doc.number(),
        if doc.reference.trim().is_empty() { String::new() } else { format!(" - {}", doc.reference.trim()) }
    );
    if kind == MailKind::Reminder {
        format!("Relance - {base}")
    } else {
        base
    }
}

pub fn body(store: &Store, doc: &Document, kind: MailKind) -> String {
    let p = &store.profile;
    let greeting = match store.client(doc.client_id).map(|c| c.contact.trim().to_string()) {
        Some(c) if !c.is_empty() => format!("Bonjour {c},"),
        _ => "Bonjour,".into(),
    };
    let due = fmt::euro(doc.amount_due(&p.vat));
    let what = if doc.prestation.trim().is_empty() { String::new() } else { format!(" pour la prestation : {}", doc.prestation.trim()) };
    let message = match (doc.kind, kind) {
        (DocKind::Devis, _) => format!("Veuillez trouver ci-joint le devis N° {}{what}.\n\nJe reste à votre disposition pour toute question.", doc.number()),
        (DocKind::Facture, MailKind::Send) => format!(
            "Veuillez trouver ci-joint la facture N° {} d’un montant de {due}, à régler avant le {}.\n\nMerci d’avance.",
            doc.number(),
            fmt::date(doc.due_date)
        ),
        (DocKind::Facture, MailKind::Reminder) => format!(
            "Sauf erreur de ma part, la facture N° {} d’un montant de {due}, arrivée à échéance le {}, reste à ce jour impayée.\n\nJe vous la renvoie ci-jointe et vous remercie de bien vouloir procéder à son règlement.\n\nSi le paiement a été effectué entre-temps, merci de ne pas tenir compte de ce message.",
            doc.number(),
            fmt::date(doc.due_date)
        ),
    };
    let name = titlecase(&p.name);
    let signature = [name.as_str(), p.phone.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
    format!("{greeting}\n\n{message}\n\nBien cordialement,\n{signature}")
}

fn titlecase(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn applescript_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Opens a new message in Mail with the PDF attached and the text ready.
pub fn email(store: &Store, doc: &Document, kind: MailKind) -> Result<(), String> {
    let path = save_pdf(store, doc)?;
    let to = store.client(doc.client_id).map(|c| c.email.trim().to_string()).unwrap_or_default();
    let mut script = format!(
        "tell application \"Mail\"\nset m to make new outgoing message with properties {{subject:{}, content:{}, visible:true}}\ntell m\n",
        applescript_string(&subject(doc, kind)),
        applescript_string(&(body(store, doc, kind) + "\n\n"))
    );
    if !to.is_empty() {
        script += &format!("make new to recipient at end of to recipients with properties {{address:{}}}\n", applescript_string(&to));
    }
    script += &format!(
        "make new attachment with properties {{file name:(POSIX file {})}} at after the last paragraph\nend tell\nactivate\nend tell\n",
        applescript_string(&path.to_string_lossy())
    );
    let out = Command::new("osascript").arg("-e").arg(&script).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        // Fall back: reveal the PDF so it can be attached by hand.
        reveal(&path);
        Err(format!(
            "Mail n’a pas pu être ouvert ({}). Le PDF est affiché dans le Finder.",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Livre des recettes for a year, as a CSV for a French Excel (";" and decimal comma).
pub fn receipts_csv(receipts: &[crate::tax::Receipt], year: i32) -> String {
    let mut rows = vec!["Date d’encaissement;N° facture;Client;Nature de la recette;Montant (€);Mode de règlement".to_string()];
    for r in receipts {
        rows.push(
            [fmt::date(r.date), r.number.clone(), r.client.clone(), r.label.clone(), fmt::plain(r.amount), r.method.clone()]
                .iter()
                .map(|s| csv_field(s))
                .collect::<Vec<_>>()
                .join(";"),
        );
    }
    let total: f64 = receipts.iter().map(|r| r.amount).sum();
    rows.push(format!(";;;Total {year};{};", fmt::plain(total)));
    format!("\u{FEFF}{}\r\n", rows.join("\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_has_bom_and_total() {
        let r = vec![crate::tax::Receipt {
            date: chrono::NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            doc_id: None,
            number: "026001".into(),
            client: "Galerie; Paris".into(),
            label: "Lampe".into(),
            amount: 650.5,
            method: "Virement".into(),
        }];
        let csv = receipts_csv(&r, 2026);
        assert!(csv.starts_with('\u{FEFF}'));
        assert!(csv.contains("\"Galerie; Paris\""));
        assert!(csv.contains("Total 2026;650,50"));
    }

    #[test]
    fn names_are_title_cased() {
        assert_eq!(titlecase("Camille LEFÈVRE"), "Camille Lefèvre");
    }
}
