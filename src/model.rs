//! The data: profile, clients, documents (devis / factures), products, materials.
//!
//! Every record carries `id`, `updated_at` and `deleted` so that two Macs sharing the
//! same Google Drive folder can merge record by record (last write wins, deletions are
//! tombstones). Every field has a serde default so old files never break.

use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn now() -> DateTime<Utc> {
    Utc::now()
}

fn new_id() -> Uuid {
    Uuid::new_v4()
}

fn default_one() -> f64 {
    1.0
}

/// Common interface for the record types stored one file per record.
pub trait Record: Clone + Serialize + for<'de> Deserialize<'de> {
    const FOLDER: &'static str;
    fn id(&self) -> Uuid;
    fn updated_at(&self) -> DateTime<Utc>;
    fn set_updated_at(&mut self, t: DateTime<Utc>);
    fn set_deleted(&mut self, d: bool);
}

macro_rules! impl_record {
    ($t:ty, $folder:expr) => {
        impl Record for $t {
            const FOLDER: &'static str = $folder;
            fn id(&self) -> Uuid {
                self.id
            }
            fn updated_at(&self) -> DateTime<Utc> {
                self.updated_at
            }
            fn set_updated_at(&mut self, t: DateTime<Utc>) {
                self.updated_at = t;
            }
            fn set_deleted(&mut self, d: bool) {
                self.deleted = d;
            }
        }
    };
}

// MARK: - Client

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Client {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    pub name: String,
    pub contact: String,
    pub street: String,
    pub postal_code: String,
    pub city: String,
    pub email: String,
    pub phone: String,
    pub siret: String,
    /// Galerie, particulier, entreprise… free text used to filter.
    pub category: String,
    pub notes: String,
}

impl Default for Client {
    fn default() -> Self {
        Self {
            id: new_id(),
            updated_at: now(),
            deleted: false,
            name: String::new(),
            contact: String::new(),
            street: String::new(),
            postal_code: String::new(),
            city: String::new(),
            email: String::new(),
            phone: String::new(),
            siret: String::new(),
            category: String::new(),
            notes: String::new(),
        }
    }
}

impl Client {
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            "Nouveau client"
        } else {
            &self.name
        }
    }
    pub fn city_line(&self) -> String {
        [self.postal_code.trim(), self.city.trim()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    }
}
impl_record!(Client, "clients");

// MARK: - Lines

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LineDetail {
    pub id: Uuid,
    pub label: String,
    pub amount: Option<f64>,
}

impl Default for LineDetail {
    fn default() -> Self {
        Self { id: new_id(), label: String::new(), amount: None }
    }
}

/// An article: a title, optional detail lines (whose amounts add up to the unit price),
/// an italic note, a quantity and a TVA rate (used only when he is subject to TVA).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LineItem {
    pub id: Uuid,
    pub title: String,
    pub details: Vec<LineDetail>,
    pub note: String,
    /// Used only when no detail carries an amount.
    pub manual_price: f64,
    #[serde(default = "default_one")]
    pub quantity: f64,
    /// TVA rate in % (5.5 for an original work, 20 for a service). Ignored under franchise.
    pub vat_rate: f64,
    /// The product this line was created from, if any.
    pub product_id: Option<Uuid>,
}

impl Default for LineItem {
    fn default() -> Self {
        Self {
            id: new_id(),
            title: String::new(),
            details: vec![],
            note: String::new(),
            manual_price: 0.0,
            quantity: 1.0,
            vat_rate: 20.0,
            product_id: None,
        }
    }
}

impl LineItem {
    pub fn is_computed(&self) -> bool {
        self.details.iter().any(|d| d.amount.is_some())
    }
    pub fn unit_price(&self) -> f64 {
        if self.is_computed() {
            self.details.iter().filter_map(|d| d.amount).sum()
        } else {
            self.manual_price
        }
    }
    pub fn price(&self) -> f64 {
        round2(self.unit_price() * self.quantity)
    }
}

// MARK: - Document

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum DocKind {
    #[default]
    Devis,
    Facture,
}

impl DocKind {
    pub fn label(self) -> &'static str {
        match self {
            DocKind::Devis => "Devis",
            DocKind::Facture => "Facture",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DevisStatus {
    #[default]
    Brouillon,
    Envoye,
    Accepte,
    Refuse,
}

impl DevisStatus {
    pub const ALL: [DevisStatus; 4] =
        [DevisStatus::Brouillon, DevisStatus::Envoye, DevisStatus::Accepte, DevisStatus::Refuse];
    pub fn label(self) -> &'static str {
        match self {
            DevisStatus::Brouillon => "Brouillon",
            DevisStatus::Envoye => "Envoyé",
            DevisStatus::Accepte => "Accepté",
            DevisStatus::Refuse => "Refusé",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum PaymentMethod {
    #[default]
    Virement,
    Cheque,
    Especes,
    Carte,
    Autre,
}

impl PaymentMethod {
    pub const ALL: [PaymentMethod; 5] = [
        PaymentMethod::Virement,
        PaymentMethod::Cheque,
        PaymentMethod::Especes,
        PaymentMethod::Carte,
        PaymentMethod::Autre,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PaymentMethod::Virement => "Virement",
            PaymentMethod::Cheque => "Chèque",
            PaymentMethod::Especes => "Espèces",
            PaymentMethod::Carte => "Carte",
            PaymentMethod::Autre => "Autre",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Document {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    pub kind: DocKind,
    pub year: i32,
    pub seq: u32,
    pub client_id: Option<Uuid>,
    pub reference: String,
    pub date: NaiveDate,
    pub prestation: String,
    pub intro: String,
    pub items: Vec<LineItem>,
    /// 0 = no deposit line on the devis.
    pub deposit_percent: f64,
    pub created_at: DateTime<Utc>,
    // Devis
    pub status: DevisStatus,
    pub validity_days: u32,
    // Facture
    pub source_devis_id: Option<Uuid>,
    pub due_date: NaiveDate,
    pub deposit_paid: f64,
    /// When the deposit was cashed (counted in the receipts of that day).
    pub deposit_date: Option<NaiveDate>,
    pub is_paid: bool,
    pub paid_date: Option<NaiveDate>,
    pub payment_method: PaymentMethod,
    /// Free text, e.g. "du 5 au 9 octobre 2026".
    pub service_period: String,
    /// Private notes, never printed.
    pub internal_notes: String,
}

impl Default for Document {
    fn default() -> Self {
        let t = today();
        Self {
            id: new_id(),
            updated_at: now(),
            deleted: false,
            kind: DocKind::Devis,
            year: t.year(),
            seq: 1,
            client_id: None,
            reference: String::new(),
            date: t,
            prestation: String::new(),
            intro: String::new(),
            items: vec![],
            deposit_percent: 50.0,
            created_at: now(),
            status: DevisStatus::Brouillon,
            validity_days: 30,
            source_devis_id: None,
            due_date: t,
            deposit_paid: 0.0,
            deposit_date: None,
            is_paid: false,
            paid_date: None,
            payment_method: PaymentMethod::Virement,
            service_period: String::new(),
            internal_notes: String::new(),
        }
    }
}

impl Document {
    /// "026020" = year 2026 (026) + sequence 20 (020).
    pub fn number(&self) -> String {
        format!("{:03}{:03}", self.year.rem_euclid(1000), self.seq)
    }

    pub fn title(&self) -> String {
        format!("{} {}", self.kind.label(), self.number())
    }

    pub fn is_overdue(&self, now: NaiveDate) -> bool {
        self.kind == DocKind::Facture && !self.is_paid && now > self.due_date
    }

    pub fn days_overdue(&self, now: NaiveDate) -> i64 {
        (now - self.due_date).num_days()
    }

    pub fn totals(&self, vat: &VatSettings) -> Totals {
        Totals::compute(&self.items, vat.subject_to_vat)
    }

    /// Amount actually cashed (what counts as "recettes" for a BNC artist): the TTC total
    /// of a paid invoice. Under franchise TTC == HT.
    pub fn deposit_amount(&self, vat: &VatSettings) -> f64 {
        round2(self.totals(vat).ttc * self.deposit_percent / 100.0)
    }

    pub fn amount_due(&self, vat: &VatSettings) -> f64 {
        (self.totals(vat).ttc - self.deposit_paid).max(0.0)
    }
}
impl_record!(Document, "documents");

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub ht: f64,
    /// (rate, base HT, TVA) per rate, empty under franchise.
    pub vat_lines: Vec<(f64, f64, f64)>,
    pub vat: f64,
    pub ttc: f64,
}

impl Totals {
    pub fn compute(items: &[LineItem], subject_to_vat: bool) -> Totals {
        let ht = round2(items.iter().map(|i| i.price()).sum());
        if !subject_to_vat {
            return Totals { ht, vat_lines: vec![], vat: 0.0, ttc: ht };
        }
        let mut by_rate: Vec<(f64, f64)> = vec![];
        for it in items {
            match by_rate.iter_mut().find(|(r, _)| (*r - it.vat_rate).abs() < 1e-9) {
                Some(e) => e.1 += it.price(),
                None => by_rate.push((it.vat_rate, it.price())),
            }
        }
        by_rate.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let vat_lines: Vec<(f64, f64, f64)> = by_rate
            .into_iter()
            .filter(|(_, base)| base.abs() > 1e-9)
            .map(|(r, base)| (r, round2(base), round2(base * r / 100.0)))
            .collect();
        let vat = round2(vat_lines.iter().map(|l| l.2).sum());
        Totals { ht, vat_lines, vat, ttc: round2(ht + vat) }
    }
}

// MARK: - Products & materials

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MaterialLine {
    pub id: Uuid,
    pub name: String,
    pub quantity: f64,
    /// Price for one unit, in €.
    pub unit_cost: f64,
    pub unit: String,
    /// The library material this line came from, if any.
    pub material_id: Option<Uuid>,
}

impl Default for MaterialLine {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            quantity: 1.0,
            unit_cost: 0.0,
            unit: String::new(),
            material_id: None,
        }
    }
}

impl MaterialLine {
    pub fn cost(&self) -> f64 {
        self.quantity * self.unit_cost
    }
}

/// A reusable raw material with its usual price: "Cuivre", "Tube acier"…
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Material {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    pub name: String,
    pub unit: String,
    pub unit_cost: f64,
    pub supplier: String,
    pub notes: String,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            id: new_id(),
            updated_at: now(),
            deleted: false,
            name: String::new(),
            unit: "pièce".into(),
            unit_cost: 0.0,
            supplier: String::new(),
            notes: String::new(),
        }
    }
}
impl_record!(Material, "matieres");

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SaleChannel {
    /// Sold by him, no commission.
    #[default]
    Direct,
    /// Sold through a gallery / a shop taking a commission.
    Galerie,
}

impl SaleChannel {
    pub fn label(self) -> &'static str {
        match self {
            SaleChannel::Direct => "Vente directe",
            SaleChannel::Galerie => "Via une galerie",
        }
    }
}

/// Everything the price playground plays with. Saved as-is inside a product so the
/// simulation can be reopened later.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PriceInputs {
    pub materials: Vec<MaterialLine>,
    /// Other costs for this piece (shipping, framing, photos…), in €.
    pub other_costs: f64,
    pub hours: f64,
    /// The hourly rate he wants to earn, used for the "price from time" suggestion.
    pub target_hourly: f64,
    pub channel: SaleChannel,
    pub gallery_percent: f64,
    /// Selling price HT (before TVA) the simulation looks at.
    pub price_ht: f64,
    /// TVA rate applied to the sale when subject to TVA (5.5 for an original work).
    pub vat_rate: f64,
}

impl Default for PriceInputs {
    fn default() -> Self {
        Self {
            materials: vec![],
            other_costs: 0.0,
            hours: 0.0,
            target_hourly: 25.0,
            channel: SaleChannel::Direct,
            gallery_percent: 40.0,
            price_ht: 0.0,
            vat_rate: 5.5,
        }
    }
}

impl PriceInputs {
    pub fn materials_cost(&self) -> f64 {
        self.materials.iter().map(|m| m.cost()).sum::<f64>()
    }
    pub fn direct_costs(&self) -> f64 {
        self.materials_cost() + self.other_costs
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Product {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    pub name: String,
    pub category: String,
    /// Printed under the article title on a devis / facture.
    pub description: String,
    pub dimensions: String,
    pub inputs: PriceInputs,
    /// Default price HT used when the product is added to a devis / facture.
    pub price_ht: f64,
    /// Small JPEG photo, base64.
    pub photo_b64: Option<String>,
    pub notes: String,
    pub created_at: DateTime<Utc>,
}

impl Default for Product {
    fn default() -> Self {
        Self {
            id: new_id(),
            updated_at: now(),
            deleted: false,
            name: String::new(),
            category: String::new(),
            description: String::new(),
            dimensions: String::new(),
            inputs: PriceInputs::default(),
            price_ht: 0.0,
            photo_b64: None,
            notes: String::new(),
            created_at: now(),
        }
    }
}

impl Product {
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            "Produit sans nom"
        } else {
            &self.name
        }
    }

    /// The devis / facture line this product turns into. Everything stays editable.
    pub fn to_line(&self, vat: &VatSettings) -> LineItem {
        let mut details = vec![];
        if !self.description.trim().is_empty() {
            details.push(LineDetail { label: self.description.trim().to_string(), ..Default::default() });
        }
        if !self.dimensions.trim().is_empty() {
            details.push(LineDetail { label: self.dimensions.trim().to_string(), ..Default::default() });
        }
        LineItem {
            title: self.name.clone(),
            details,
            manual_price: self.price_ht,
            quantity: 1.0,
            vat_rate: if self.inputs.vat_rate > 0.0 { self.inputs.vat_rate } else { vat.rate_works },
            product_id: Some(self.id),
            ..Default::default()
        }
    }
}
impl_record!(Product, "produits");

// MARK: - Pièces externes (supplier quotes, invoices…)

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum PieceKind {
    #[default]
    Devis,
    Facture,
    Autre,
}

impl PieceKind {
    pub const ALL: [PieceKind; 3] = [PieceKind::Devis, PieceKind::Facture, PieceKind::Autre];
    pub fn label(self) -> &'static str {
        match self {
            PieceKind::Devis => "Devis fournisseur",
            PieceKind::Facture => "Facture fournisseur",
            PieceKind::Autre => "Autre pièce",
        }
    }
}

/// A file from a supplier (their quote, their invoice, a photo…) attached to one of his
/// devis or factures. The metadata is a record like the others; the file itself lives
/// under `Pièces externes/` in the data folder, written once and never renamed.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Attachment {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    /// The devis or facture it belongs to. A facture also shows the pieces of the devis
    /// it was made from.
    pub doc_id: Option<Uuid>,
    pub supplier: String,
    pub title: String,
    pub kind: PieceKind,
    /// Amount of the supplier's document, HT, if he wants to track it.
    pub amount_ht: Option<f64>,
    pub date: NaiveDate,
    pub notes: String,
    pub original_name: String,
    /// Path of the stored file, relative to the data folder.
    pub rel_path: String,
    pub sha256: String,
    pub size: u64,
    pub created_at: DateTime<Utc>,
}

impl Default for Attachment {
    fn default() -> Self {
        Self {
            id: new_id(),
            updated_at: now(),
            deleted: false,
            doc_id: None,
            supplier: String::new(),
            title: String::new(),
            kind: PieceKind::Devis,
            amount_ht: None,
            date: today(),
            notes: String::new(),
            original_name: String::new(),
            rel_path: String::new(),
            sha256: String::new(),
            size: 0,
            created_at: now(),
        }
    }
}

impl Attachment {
    pub fn display_title(&self) -> String {
        let t = if self.title.trim().is_empty() { self.original_name.trim() } else { self.title.trim() };
        if t.is_empty() {
            "Pièce sans nom".into()
        } else {
            t.to_string()
        }
    }
    /// Lower-case file extension ("pdf", "jpg"…).
    pub fn ext(&self) -> String {
        std::path::Path::new(&self.rel_path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
    }
    /// First 8 characters of the id, also written in the file name so the file can be
    /// found again if it was moved or its name re-normalised by Google Drive.
    pub fn short_id(&self) -> String {
        self.id.simple().to_string()[..8].to_string()
    }
}
impl_record!(Attachment, "pieces");

// MARK: - Declarations (per year notes)

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Payment {
    pub id: Uuid,
    pub date: NaiveDate,
    pub label: String,
    pub amount: f64,
}

impl Default for Payment {
    fn default() -> Self {
        Self { id: new_id(), date: today(), label: String::new(), amount: 0.0 }
    }
}

/// What he ticked / paid for a given income year. Stored as `declarations/<year>.json`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeclarationYear {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
    pub year: i32,
    pub done: Vec<String>,
    /// URSSAF contributions already paid for this income year (provisional calls…).
    pub urssaf_payments: Vec<Payment>,
    /// Receipts cashed outside the app (sales not invoiced here), counted in the totals.
    pub extra_receipts: Vec<Payment>,
    pub notes: String,
}

impl Default for DeclarationYear {
    fn default() -> Self {
        Self {
            id: new_id(),
            updated_at: now(),
            deleted: false,
            year: today().year(),
            done: vec![],
            urssaf_payments: vec![],
            extra_receipts: vec![],
            notes: String::new(),
        }
    }
}
impl_record!(DeclarationYear, "declarations");

// MARK: - Profile & settings

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VatSettings {
    /// false = franchise en base (no TVA, mention art. 293 B).
    pub subject_to_vat: bool,
    /// Rate for the sale of an original work by its author.
    pub rate_works: f64,
    /// Rate for services (scénographie, conception…).
    pub rate_services: f64,
    /// Franchise thresholds for the sale of works and author's rights.
    pub works_threshold: f64,
    pub works_threshold_max: f64,
    /// Franchise thresholds for his other activities.
    pub other_threshold: f64,
    pub other_threshold_max: f64,
    pub franchise_mention: String,
}

impl Default for VatSettings {
    fn default() -> Self {
        Self {
            subject_to_vat: false,
            rate_works: 5.5,
            rate_services: 20.0,
            works_threshold: 50_000.0,
            works_threshold_max: 55_000.0,
            other_threshold: 35_000.0,
            other_threshold_max: 38_500.0,
            franchise_mention: "TVA non applicable, art. 293 B du Code général des impôts.".into(),
        }
    }
}

/// Social and tax parameters of the artiste-auteur status. Every value is editable in
/// "Mes infos → Taux" because they change every year.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TaxSettings {
    pub reference_year: i32,
    /// Micro-BNC: the tax office removes 34 % of the receipts.
    pub micro_bnc_allowance: f64,
    pub micro_bnc_allowance_min: f64,
    pub micro_bnc_threshold: f64,
    /// URSSAF adds 15 % to the BNC to get the social base.
    pub social_base_markup: f64,
    /// Plafond annuel de la Sécurité sociale.
    pub pass: f64,
    /// Rates in %, net of what the State pays for him.
    pub vieillesse_plafonnee: f64,
    pub vieillesse_deplafonnee: f64,
    pub csg: f64,
    pub crds: f64,
    pub cfp: f64,
    /// IRCEC retraite complémentaire (RAAP).
    pub raap_enabled: bool,
    pub raap_rate: f64,
    pub raap_reduced_rate: f64,
    pub raap_reduced_ceiling: f64,
    pub raap_affiliation_threshold: f64,
    /// His average tax rate (taux du prélèvement à la source, on his avis d'impôt).
    pub income_tax_rate: f64,
    /// Simple mode, percentages of the selling price HT.
    pub simple_mode: bool,
    pub simple_urssaf_rate: f64,
    pub simple_income_tax_rate: f64,
    /// When sold through a gallery, are the contributions computed on the full price
    /// (gallery acting on his behalf) or only on his share (gallery buying and reselling)?
    pub contributions_on_full_price: bool,
}

impl Default for TaxSettings {
    fn default() -> Self {
        Self {
            reference_year: 2026,
            micro_bnc_allowance: 34.0,
            micro_bnc_allowance_min: 305.0,
            micro_bnc_threshold: 83_600.0,
            social_base_markup: 15.0,
            pass: 48_060.0,
            vieillesse_plafonnee: 6.15,
            vieillesse_deplafonnee: 0.0,
            csg: 9.2,
            crds: 0.5,
            cfp: 0.35,
            raap_enabled: false,
            raap_rate: 8.0,
            raap_reduced_rate: 4.0,
            raap_reduced_ceiling: 32_076.0,
            raap_affiliation_threshold: 10_692.0,
            income_tax_rate: 8.0,
            simple_mode: true,
            simple_urssaf_rate: 21.1,
            simple_income_tax_rate: 8.0,
            contributions_on_full_price: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub updated_at: DateTime<Utc>,
    pub name: String,
    pub status_mention: String,
    pub siret: String,
    pub secu: String,
    pub phone: String,
    pub email: String,
    pub street: String,
    pub postal_code: String,
    pub city: String,
    pub bank: String,
    pub holder: String,
    pub iban: String,
    pub bic: String,
    pub late_penalty_mention: String,
    pub recovery_mention: String,
    /// Extra legal line, e.g. "Dispensé de précompte" — printed in the footer when filled.
    pub extra_mention: String,
    pub payment_days: i64,
    pub default_deposit_percent: f64,
    pub devis_intro: String,
    pub facture_intro: String,
    pub deposit_note: String,
    pub signature_b64: Option<String>,
    pub logo_b64: Option<String>,
    pub first_devis_seq: u32,
    pub first_facture_seq: u32,
    pub accent_hex: String,
    pub tagline: String,
    pub vat: VatSettings,
    pub tax: TaxSettings,
    /// Hourly rate suggested in the playground.
    pub default_hourly: f64,
    /// Yearly receipts goal shown in Progression (0 = none).
    pub revenue_goal: f64,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            updated_at: now(),
            name: String::new(),
            status_mention: "Artiste-auteur".into(),
            siret: String::new(),
            secu: String::new(),
            phone: String::new(),
            email: String::new(),
            street: String::new(),
            postal_code: String::new(),
            city: String::new(),
            bank: String::new(),
            holder: String::new(),
            iban: String::new(),
            bic: String::new(),
            late_penalty_mention: "En cas de retard de paiement, des pénalités égales à trois fois le taux d’intérêt légal seront exigibles (art. L441-10 du Code de commerce).".into(),
            recovery_mention: "Pour les clients professionnels, une indemnité forfaitaire de 40 € pour frais de recouvrement sera exigible (art. D441-5 du Code de commerce).".into(),
            extra_mention: String::new(),
            payment_days: 30,
            default_deposit_percent: 50.0,
            devis_intro: "Madame, Monsieur,\nJ’accuse bonne réception de votre demande de prix et vous en remercie. Veuillez trouver ci-dessous ma proposition pour la prestation suivante :".into(),
            facture_intro: "Madame, Monsieur,\nVeuillez trouver ci-dessous la facture correspondant à la prestation suivante :".into(),
            deposit_note: "En signant ce devis, vous vous engagez à verser un acompte de {pct}% du montant total".into(),
            signature_b64: None,
            logo_b64: None,
            first_devis_seq: 1,
            first_facture_seq: 1,
            accent_hex: "#8C6A3F".into(),
            tagline: String::new(),
            vat: VatSettings::default(),
            tax: TaxSettings::default(),
            default_hourly: 25.0,
            revenue_goal: 0.0,
        }
    }
}

pub const ACCENT_PRESETS: [(&str, &str); 5] = [
    ("Laiton", "#8C6A3F"),
    ("Encre", "#22344F"),
    ("Sauge", "#4C6656"),
    ("Bordeaux", "#7A2E3A"),
    ("Noir", "#1C1C1E"),
];

// MARK: - Helpers

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_matches_legacy_scheme() {
        let d = Document { year: 2026, seq: 20, ..Default::default() };
        assert_eq!(d.number(), "026020");
    }

    #[test]
    fn line_price_uses_details_then_quantity() {
        let mut l = LineItem { manual_price: 100.0, ..Default::default() };
        assert_eq!(l.price(), 100.0);
        l.quantity = 2.0;
        assert_eq!(l.price(), 200.0);
        l.details.push(LineDetail { amount: Some(30.0), ..Default::default() });
        l.details.push(LineDetail { amount: Some(20.0), ..Default::default() });
        assert_eq!(l.price(), 100.0);
    }

    #[test]
    fn totals_split_vat_by_rate() {
        let items = vec![
            LineItem { manual_price: 1000.0, vat_rate: 5.5, ..Default::default() },
            LineItem { manual_price: 200.0, vat_rate: 20.0, ..Default::default() },
        ];
        let t = Totals::compute(&items, true);
        assert_eq!(t.ht, 1200.0);
        assert_eq!(t.vat, 95.0);
        assert_eq!(t.ttc, 1295.0);
        let f = Totals::compute(&items, false);
        assert_eq!(f.ttc, 1200.0);
        assert!(f.vat_lines.is_empty());
    }

    #[test]
    fn old_files_without_new_fields_still_load() {
        let d: Document = serde_json::from_str(r#"{"kind":"facture","year":2026,"seq":3}"#).unwrap();
        assert_eq!(d.number(), "026003");
        assert_eq!(d.kind, DocKind::Facture);
    }
}
