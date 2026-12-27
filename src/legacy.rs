//! Import from the previous Mac app ("Devis & Factures", Swift): one `data.json` with
//! camelCase keys and ISO-8601 dates. Also the first-launch content when there is
//! nothing to import.

use std::path::{Path, PathBuf};

use base64::Engine;
use chrono::{DateTime, Local, NaiveDate, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::model::*;
use crate::store::Bundle;

pub fn default_legacy_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let p = PathBuf::from(home).join("Library/Application Support/DevisFactures/data.json");
    p.exists().then_some(p)
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}
fn f(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(d)
}
fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
}
fn id(v: &Value, k: &str) -> Option<Uuid> {
    v.get(k).and_then(|x| x.as_str()).and_then(|x| Uuid::parse_str(x).ok())
}
fn dt(v: &Value, k: &str) -> Option<DateTime<Utc>> {
    v.get(k).and_then(|x| x.as_str()).and_then(|x| DateTime::parse_from_rfc3339(x).ok()).map(|d| d.with_timezone(&Utc))
}
fn date(v: &Value, k: &str) -> Option<NaiveDate> {
    dt(v, k).map(|d| d.with_timezone(&Local).date_naive())
}

fn lines(v: &Value) -> Vec<LineItem> {
    v.get("items")
        .and_then(|x| x.as_array())
        .map(|items| {
            items
                .iter()
                .map(|it| LineItem {
                    id: id(it, "id").unwrap_or_else(Uuid::new_v4),
                    title: s(it, "title"),
                    details: it
                        .get("details")
                        .and_then(|x| x.as_array())
                        .map(|ds| {
                            ds.iter()
                                .map(|d| LineDetail {
                                    id: id(d, "id").unwrap_or_else(Uuid::new_v4),
                                    label: s(d, "label"),
                                    amount: d.get("amount").and_then(|x| x.as_f64()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    note: s(it, "note"),
                    manual_price: f(it, "manualPrice", 0.0),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn import_file(path: &Path) -> Result<Bundle, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Lecture impossible : {e}"))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("Fichier illisible : {e}"))?;
    // A backup of this app is also accepted.
    if v.get("format").and_then(|x| x.as_str()).map(|x| x.starts_with("ronflex")).unwrap_or(false) {
        return serde_json::from_value(v).map_err(|e| e.to_string());
    }
    if v.get("documents").is_none() && v.get("profile").is_none() {
        return Err("Ce fichier ne vient ni de « Devis & Factures » ni de Ronflex.".into());
    }
    Ok(convert(&v))
}

fn convert(v: &Value) -> Bundle {
    let now = Utc::now();
    let p = v.get("profile").cloned().unwrap_or(Value::Null);
    let mut profile = Profile {
        updated_at: now,
        name: s(&p, "name"),
        status_mention: s(&p, "statusMention"),
        siret: s(&p, "siret"),
        secu: s(&p, "secu"),
        phone: s(&p, "phone"),
        email: s(&p, "email"),
        street: s(&p, "street"),
        postal_code: s(&p, "postalCode"),
        city: s(&p, "city"),
        bank: s(&p, "bank"),
        holder: s(&p, "holder"),
        iban: s(&p, "iban"),
        bic: s(&p, "bic"),
        payment_days: f(&p, "paymentDays", 30.0) as i64,
        default_deposit_percent: f(&p, "defaultDepositPercent", 50.0),
        first_devis_seq: f(&p, "firstDevisSeq", 1.0) as u32,
        first_facture_seq: f(&p, "firstFactureSeq", 1.0) as u32,
        tagline: s(&p, "tagline"),
        signature_b64: p.get("signaturePNG").and_then(|x| x.as_str()).map(String::from),
        logo_b64: p.get("logoPNG").and_then(|x| x.as_str()).map(String::from),
        ..Default::default()
    };
    if profile.status_mention.is_empty() {
        profile.status_mention = "Artiste-auteur".into();
    }
    for (key, target) in [
        ("latePenaltyMention", &mut profile.late_penalty_mention),
        ("recoveryMention", &mut profile.recovery_mention),
        ("devisIntro", &mut profile.devis_intro),
        ("factureIntro", &mut profile.facture_intro),
        ("depositNote", &mut profile.deposit_note),
        ("accentHex", &mut profile.accent_hex),
    ] {
        let val = s(&p, key);
        if !val.is_empty() {
            *target = val;
        }
    }
    let vm = s(&p, "vatMention");
    if !vm.is_empty() {
        profile.vat.franchise_mention = vm;
    }

    let clients = v
        .get("clients")
        .and_then(|x| x.as_array())
        .map(|cs| {
            cs.iter()
                .map(|c| Client {
                    id: id(c, "id").unwrap_or_else(Uuid::new_v4),
                    updated_at: now,
                    name: s(c, "name"),
                    contact: s(c, "contact"),
                    street: s(c, "street"),
                    postal_code: s(c, "postalCode"),
                    city: s(c, "city"),
                    email: s(c, "email"),
                    phone: s(c, "phone"),
                    siret: s(c, "siret"),
                    notes: s(c, "notes"),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default();

    let documents = v
        .get("documents")
        .and_then(|x| x.as_array())
        .map(|ds| {
            ds.iter()
                .map(|d| {
                    let kind = if s(d, "kind") == "facture" { DocKind::Facture } else { DocKind::Devis };
                    let doc_date = date(d, "date").unwrap_or_else(today);
                    Document {
                        id: id(d, "id").unwrap_or_else(Uuid::new_v4),
                        updated_at: now,
                        kind,
                        year: f(d, "year", 2026.0) as i32,
                        seq: f(d, "seq", 1.0) as u32,
                        client_id: id(d, "clientID"),
                        reference: s(d, "reference"),
                        date: doc_date,
                        prestation: s(d, "prestation"),
                        intro: s(d, "intro"),
                        items: lines(d),
                        deposit_percent: f(d, "depositPercent", 50.0),
                        created_at: dt(d, "createdAt").unwrap_or(now),
                        status: match s(d, "status").as_str() {
                            "envoye" => DevisStatus::Envoye,
                            "accepte" => DevisStatus::Accepte,
                            "refuse" => DevisStatus::Refuse,
                            _ => DevisStatus::Brouillon,
                        },
                        source_devis_id: id(d, "sourceDevisID"),
                        due_date: date(d, "dueDate").unwrap_or(doc_date),
                        deposit_paid: f(d, "depositPaid", 0.0),
                        is_paid: b(d, "isPaid"),
                        paid_date: date(d, "paidDate"),
                        payment_method: match s(d, "paymentMethod").as_str() {
                            "cheque" => PaymentMethod::Cheque,
                            "especes" => PaymentMethod::Especes,
                            "carte" => PaymentMethod::Carte,
                            "autre" => PaymentMethod::Autre,
                            _ => PaymentMethod::Virement,
                        },
                        service_period: s(d, "servicePeriod"),
                        ..Default::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    Bundle {
        format: "ronflex-1".into(),
        saved_at: Some(now),
        profile,
        clients,
        documents,
        products: vec![],
        materials: default_materials(),
        declarations: vec![],
        attachments: vec![],
    }
}

/// Example raw materials for a first launch.
pub fn default_materials() -> Vec<Material> {
    [
        ("Cuivre", 20.0),
        ("Tube acier", 12.0),
        ("Pièce de fixation", 5.0),
        ("Gaz", 0.0),
        ("Ampoule", 5.0),
        ("Câble électrique", 5.0),
        ("Douille", 8.0),
        ("Pigments", 0.0),
        ("Acide", 0.0),
        ("Quincaillerie", 0.0),
    ]
    .into_iter()
    .map(|(name, cost)| Material { name: name.into(), unit_cost: cost, unit: "pièce".into(), ..Default::default() })
    .collect()
}

/// First launch without anything to import: an example profile to fill in.
pub fn seed() -> Bundle {
    let profile = Profile {
        name: "Camille LEFÈVRE".into(),
        siret: "12345678900011".into(),
        secu: "190017500000000".into(),
        phone: "06 00 00 00 00".into(),
        email: "atelier@exemple.fr".into(),
        street: "12 rue de l’Exemple".into(),
        postal_code: "75011".into(),
        city: "Paris".into(),
        bank: "Banque Exemple".into(),
        holder: "Camille Lefèvre".into(),
        iban: "FR76 3000 6000 0112 3456 7890 189".into(),
        bic: "AGRIFRPPXXX".into(),
        tagline: "Conception & réalisation · Scénographie".into(),
        signature_b64: Some(base64::engine::general_purpose::STANDARD.encode(crate::pdf::ink_only(include_bytes!("../assets/signature.png")))),
        first_devis_seq: 1,
        ..Default::default()
    };
    let materials = default_materials();
    // An example product, so the catalogue isn't empty.
    let pick = |n: &str, q: f64| {
        let m = materials.iter().find(|m| m.name == n).unwrap();
        MaterialLine { name: m.name.clone(), quantity: q, unit_cost: m.unit_cost, unit: m.unit.clone(), material_id: Some(m.id), ..Default::default() }
    };
    let lamp = Product {
        name: "Lampe cuivre — Exemple".into(),
        category: "Luminaires".into(),
        description: "Pièce unique, cuivre et acier".into(),
        inputs: PriceInputs {
            materials: vec![
                pick("Cuivre", 1.0),
                pick("Tube acier", 1.0),
                pick("Pièce de fixation", 1.0),
                pick("Ampoule", 1.0),
                pick("Câble électrique", 1.0),
                pick("Douille", 1.0),
            ],
            hours: 10.0,
            channel: SaleChannel::Galerie,
            gallery_percent: 35.0,
            price_ht: 800.0,
            ..Default::default()
        },
        price_ht: 800.0,
        ..Default::default()
    };
    Bundle {
        format: "ronflex-1".into(),
        saved_at: Some(Utc::now()),
        profile,
        clients: vec![],
        documents: vec![],
        products: vec![lamp],
        materials,
        declarations: vec![],
        attachments: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_a_legacy_file() {
        let json = r#"{
          "version": 1,
          "profile": {"name": "Camille LEFÈVRE", "paymentDays": 45, "vatMention": "TVA non applicable, art. 293 B du CGI."},
          "clients": [{"id": "11111111-1111-1111-1111-111111111111", "name": "Maison Solenn", "postalCode": "44000"}],
          "documents": [{
            "id": "22222222-2222-2222-2222-222222222222", "kind": "facture", "year": 2026, "seq": 1,
            "clientID": "11111111-1111-1111-1111-111111111111", "date": "2026-10-08T15:24:02Z",
            "dueDate": "2026-11-22T16:24:02Z", "depositPaid": 1200, "isPaid": true, "paidDate": "2026-10-20T10:00:00Z",
            "paymentMethod": "cheque",
            "items": [{"title": "Main d’oeuvre", "details": [{"label": "atelier", "amount": 2400}], "manualPrice": 0}]
          }]
        }"#;
        let v: Value = serde_json::from_str(json).unwrap();
        let b = convert(&v);
        assert_eq!(b.profile.payment_days, 45);
        assert_eq!(b.profile.vat.franchise_mention, "TVA non applicable, art. 293 B du CGI.");
        assert_eq!(b.clients[0].postal_code, "44000");
        let d = &b.documents[0];
        assert_eq!(d.number(), "026001");
        assert_eq!(d.client_id, Some(b.clients[0].id));
        assert_eq!(d.items[0].price(), 2400.0);
        assert!(d.is_paid);
        assert_eq!(d.payment_method, PaymentMethod::Cheque);
        assert_eq!(d.deposit_paid, 1200.0);
    }
}
