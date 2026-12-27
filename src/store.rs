//! Storage and sync.
//!
//! The data folder (on Google Drive) holds one JSON file per record:
//!
//! ```text
//! Ronflex/
//!   profil.json
//!   clients/<id>.json   documents/<id>.json   produits/<id>.json
//!   matieres/<id>.json  declarations/<id>.json
//!   appareils/<mac>.json       ← "who else has the app open"
//!   PDF/                       ← exported devis and factures
//! ```
//!
//! Each Mac writes only the records it changed and polls the folder every two seconds.
//! When the same record changed on both Macs, the most recent edit wins; deletions are
//! kept as tombstones so they propagate. Google Drive's conflict copies ("x (1).json")
//! are merged by the id stored inside the file, then removed.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Datelike, Local, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::*;

const POLL_EVERY: Duration = Duration::from_secs(2);
const SAVE_AFTER: Duration = Duration::from_millis(700);
const PRESENCE_EVERY: Duration = Duration::from_secs(45);

// MARK: - Local config (per Mac)

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalConfig {
    pub data_dir: Option<PathBuf>,
    /// Interface theme on this Mac (each Mac keeps its own).
    pub theme: ThemePref,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    Sombre,
    Clair,
    Systeme,
}

impl ThemePref {
    pub const ALL: [ThemePref; 3] = [ThemePref::Sombre, ThemePref::Clair, ThemePref::Systeme];
    pub fn label(self) -> &'static str {
        match self {
            ThemePref::Sombre => "Sombre",
            ThemePref::Clair => "Clair",
            ThemePref::Systeme => "Comme le Mac",
        }
    }
}

pub fn support_dir() -> PathBuf {
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/tmp"));
    home.join("Library/Application Support/Ronflex")
}

impl LocalConfig {
    fn path() -> PathBuf {
        support_dir().join("config.json")
    }
    pub fn load() -> LocalConfig {
        fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(support_dir())?;
        write_atomic(&Self::path(), &serde_json::to_vec_pretty(self).unwrap())
    }
}

/// Google Drive folders mounted by "Google Drive pour ordinateur".
pub fn google_drive_roots() -> Vec<PathBuf> {
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    let mut out = vec![];
    if let Ok(entries) = fs::read_dir(home.join("Library/CloudStorage")) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("GoogleDrive") {
                continue;
            }
            for sub in ["Mon Drive", "My Drive"] {
                let p = e.path().join(sub);
                if p.is_dir() {
                    out.push(p);
                }
            }
        }
    }
    out
}

pub fn device_name() -> String {
    std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Mac".into())
}

// MARK: - Files

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.tmp", path.file_name().unwrap().to_string_lossy()));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|it| {
            it.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().map(|e| e == "json").unwrap_or(false)
                        && !p.file_name().unwrap().to_string_lossy().starts_with('.')
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

// MARK: - Bundle (backups, export, import)

/// Everything in one JSON: used for daily backups and "Exporter une sauvegarde".
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bundle {
    pub format: String,
    pub saved_at: Option<DateTime<Utc>>,
    pub profile: Profile,
    pub clients: Vec<Client>,
    pub documents: Vec<Document>,
    pub products: Vec<Product>,
    pub materials: Vec<Material>,
    pub declarations: Vec<DeclarationYear>,
    /// Metadata only: the files stay in `Pièces externes/`.
    pub attachments: Vec<Attachment>,
}

// MARK: - Store

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Client,
    Document,
    Product,
    Material,
    Declaration,
    Attachment,
}

#[derive(Clone, Debug)]
pub struct Presence {
    pub device: String,
}

pub struct Store {
    pub dir: PathBuf,
    pub profile: Profile,
    pub clients: Vec<Client>,
    pub documents: Vec<Document>,
    pub products: Vec<Product>,
    pub materials: Vec<Material>,
    pub declarations: Vec<DeclarationYear>,
    pub attachments: Vec<Attachment>,

    pub device: String,
    pub others: Vec<Presence>,
    pub last_sync: Option<DateTime<Local>>,
    pub error: Option<String>,
    /// Bumped whenever another Mac's change is merged in.
    pub remote_revision: u64,

    dirty: HashSet<(Kind, Uuid)>,
    profile_dirty: bool,
    last_change: Instant,
    seen: HashMap<PathBuf, (SystemTime, u64)>,
    last_poll: Instant,
    last_presence: Option<Instant>,
}

#[derive(Serialize, Deserialize)]
struct PresenceFile {
    device: String,
    at: DateTime<Utc>,
}

macro_rules! with_vec {
    ($self:ident, $kind:expr, |$v:ident| $body:expr) => {
        match $kind {
            Kind::Client => {
                let $v = &mut $self.clients;
                $body
            }
            Kind::Document => {
                let $v = &mut $self.documents;
                $body
            }
            Kind::Product => {
                let $v = &mut $self.products;
                $body
            }
            Kind::Material => {
                let $v = &mut $self.materials;
                $body
            }
            Kind::Declaration => {
                let $v = &mut $self.declarations;
                $body
            }
            Kind::Attachment => {
                let $v = &mut $self.attachments;
                $body
            }
        }
    };
}

fn folder(kind: Kind) -> &'static str {
    match kind {
        Kind::Client => Client::FOLDER,
        Kind::Document => Document::FOLDER,
        Kind::Product => Product::FOLDER,
        Kind::Material => Material::FOLDER,
        Kind::Declaration => DeclarationYear::FOLDER,
        Kind::Attachment => Attachment::FOLDER,
    }
}

const KINDS: [Kind; 6] = [Kind::Client, Kind::Document, Kind::Product, Kind::Material, Kind::Declaration, Kind::Attachment];

/// Merge `incoming` into `vec`; returns true when something changed.
fn merge_one<T: Record>(vec: &mut Vec<T>, incoming: T) -> bool {
    match vec.iter_mut().find(|r| r.id() == incoming.id()) {
        Some(existing) => {
            if incoming.updated_at() > existing.updated_at() {
                *existing = incoming;
                true
            } else {
                false
            }
        }
        None => {
            vec.push(incoming);
            true
        }
    }
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store, String> {
        fs::create_dir_all(dir).map_err(|e| format!("Impossible de créer le dossier {} : {e}", dir.display()))?;
        for k in KINDS {
            fs::create_dir_all(dir.join(folder(k))).map_err(|e| e.to_string())?;
        }
        let mut s = Store {
            dir: dir.to_path_buf(),
            profile: Profile::default(),
            clients: vec![],
            documents: vec![],
            products: vec![],
            materials: vec![],
            declarations: vec![],
            attachments: vec![],
            device: device_name(),
            others: vec![],
            last_sync: None,
            error: None,
            remote_revision: 0,
            dirty: HashSet::new(),
            profile_dirty: false,
            last_change: Instant::now(),
            seen: HashMap::new(),
            last_poll: Instant::now(),
            last_presence: None,
        };
        s.scan(true);
        s.last_sync = Some(Local::now());
        Ok(s)
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty() && self.documents.is_empty() && self.products.is_empty() && self.profile.name.is_empty()
    }

    fn profile_path(&self) -> PathBuf {
        self.dir.join("profil.json")
    }

    fn record_path(&self, kind: Kind, id: Uuid) -> PathBuf {
        self.dir.join(folder(kind)).join(format!("{id}.json"))
    }

    pub fn pdf_dir(&self) -> PathBuf {
        self.dir.join("PDF")
    }

    // MARK: Reading

    /// Reads every file whose size or date changed since last time.
    fn scan(&mut self, initial: bool) -> bool {
        let mut changed = false;
        let pp = self.profile_path();
        if let Some(st) = stamp(&pp) {
            if self.seen.get(&pp) != Some(&st) {
                self.seen.insert(pp.clone(), st);
                match fs::read(&pp).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Profile>(&b).map_err(|e| e.to_string())) {
                    Ok(p) => {
                        if initial || (p.updated_at > self.profile.updated_at && !self.profile_dirty) {
                            self.profile = p;
                            changed = true;
                        }
                    }
                    Err(e) => self.error = Some(format!("profil.json illisible : {e}")),
                }
            }
        }
        for kind in KINDS {
            changed |= self.scan_kind(kind);
        }
        changed
    }

    fn scan_kind(&mut self, kind: Kind) -> bool {
        let dir = self.dir.join(folder(kind));
        let mut changed = false;
        for path in json_files(&dir) {
            let Some(st) = stamp(&path) else { continue };
            if self.seen.get(&path) == Some(&st) {
                continue;
            }
            self.seen.insert(path.clone(), st);
            let Ok(bytes) = fs::read(&path) else { continue };
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let parsed: Result<(Uuid, bool), String> = with_vec!(self, kind, |v| parse_merge(v, &bytes, &self.dirty, kind));
            match parsed {
                Ok((id, did)) => {
                    changed |= did;
                    if stem != id.to_string() {
                        // A Google Drive conflict copy: fold it into the canonical file.
                        let _ = fs::remove_file(&path);
                        self.seen.remove(&path);
                        self.dirty.insert((kind, id));
                    }
                }
                Err(e) => {
                    self.error = Some(format!("Fichier illisible {} : {e}", path.display()));
                }
            }
        }
        changed
    }

    /// Call every frame: saves pending edits and picks up the other Mac's changes.
    pub fn tick(&mut self) {
        if (!self.dirty.is_empty() || self.profile_dirty) && self.last_change.elapsed() >= SAVE_AFTER {
            self.flush();
        }
        if self.last_poll.elapsed() >= POLL_EVERY {
            self.last_poll = Instant::now();
            if self.scan(false) {
                self.remote_revision += 1;
            }
            self.last_sync = Some(Local::now());
            if self.last_presence.map(|t| t.elapsed() >= PRESENCE_EVERY).unwrap_or(true) {
                self.last_presence = Some(Instant::now());
                self.update_presence();
            }
        }
    }

    fn update_presence(&mut self) {
        let dir = self.dir.join("appareils");
        let me = PresenceFile { device: self.device.clone(), at: Utc::now() };
        let safe: String = self.device.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let _ = write_atomic(&dir.join(format!("{safe}.json")), &serde_json::to_vec(&me).unwrap());
        self.others = json_files(&dir)
            .into_iter()
            .filter_map(|p| fs::read(p).ok())
            .filter_map(|b| serde_json::from_slice::<PresenceFile>(&b).ok())
            .filter(|p| p.device != self.device && (Utc::now() - p.at).num_seconds() < 150)
            .map(|p| Presence { device: p.device })
            .collect();
    }

    // MARK: Writing

    /// Mark a record as changed: it gets a fresh timestamp and is saved shortly after.
    pub fn touch(&mut self, kind: Kind, id: Uuid) {
        let t = now();
        with_vec!(self, kind, |v| {
            if let Some(r) = v.iter_mut().find(|r| r.id() == id) {
                r.set_updated_at(t);
            }
        });
        self.dirty.insert((kind, id));
        self.last_change = Instant::now();
    }

    pub fn touch_profile(&mut self) {
        self.profile.updated_at = now();
        self.profile_dirty = true;
        self.last_change = Instant::now();
    }

    pub fn has_pending(&self) -> bool {
        !self.dirty.is_empty() || self.profile_dirty
    }

    /// Writes every pending change now.
    pub fn flush(&mut self) {
        let mut errors = vec![];
        if self.profile_dirty {
            let p = self.profile_path();
            match write_atomic(&p, &serde_json::to_vec_pretty(&self.profile).unwrap()) {
                Ok(()) => {
                    if let Some(st) = stamp(&p) {
                        self.seen.insert(p, st);
                    }
                    self.profile_dirty = false;
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        let pending: Vec<(Kind, Uuid)> = self.dirty.drain().collect();
        for (kind, id) in pending {
            let bytes: Option<Vec<u8>> = with_vec!(self, kind, |v| v
                .iter()
                .find(|r| r.id() == id)
                .map(|r| serde_json::to_vec_pretty(r).unwrap()));
            let Some(bytes) = bytes else { continue };
            let path = self.record_path(kind, id);
            match write_atomic(&path, &bytes) {
                Ok(()) => {
                    if let Some(st) = stamp(&path) {
                        self.seen.insert(path, st);
                    }
                }
                Err(e) => {
                    errors.push(e.to_string());
                    self.dirty.insert((kind, id));
                }
            }
        }
        self.error = if errors.is_empty() {
            None
        } else {
            Some(format!("Enregistrement impossible : {}", errors.join(", ")))
        };
    }

    // MARK: Records

    pub fn add_client(&mut self, c: Client) -> Uuid {
        let id = c.id;
        self.clients.push(c);
        self.touch(Kind::Client, id);
        id
    }

    pub fn add_document(&mut self, d: Document) -> Uuid {
        let id = d.id;
        self.documents.push(d);
        self.touch(Kind::Document, id);
        id
    }

    pub fn add_product(&mut self, p: Product) -> Uuid {
        let id = p.id;
        self.products.push(p);
        self.touch(Kind::Product, id);
        id
    }

    pub fn add_material(&mut self, m: Material) -> Uuid {
        let id = m.id;
        self.materials.push(m);
        self.touch(Kind::Material, id);
        id
    }

    pub fn delete(&mut self, kind: Kind, id: Uuid) {
        with_vec!(self, kind, |v| {
            if let Some(r) = v.iter_mut().find(|r| r.id() == id) {
                r.set_deleted(true);
            }
        });
        self.touch(kind, id);
    }

    pub fn client(&self, id: Option<Uuid>) -> Option<&Client> {
        id.and_then(|id| self.clients.iter().find(|c| c.id == id && !c.deleted))
    }

    pub fn client_name(&self, id: Option<Uuid>) -> String {
        self.client(id).map(|c| c.display_name().to_string()).unwrap_or_else(|| "—".into())
    }

    pub fn doc(&self, id: Uuid) -> Option<&Document> {
        self.documents.iter().find(|d| d.id == id)
    }

    pub fn doc_mut(&mut self, id: Uuid) -> Option<&mut Document> {
        self.documents.iter_mut().find(|d| d.id == id)
    }

    pub fn live_docs(&self) -> impl Iterator<Item = &Document> {
        self.documents.iter().filter(|d| !d.deleted)
    }

    pub fn live_clients(&self) -> impl Iterator<Item = &Client> {
        self.clients.iter().filter(|d| !d.deleted)
    }

    pub fn live_products(&self) -> impl Iterator<Item = &Product> {
        self.products.iter().filter(|d| !d.deleted)
    }

    pub fn live_materials(&self) -> impl Iterator<Item = &Material> {
        self.materials.iter().filter(|d| !d.deleted)
    }

    pub fn declaration_id(year: i32) -> Uuid {
        Uuid::from_u128(0xDEC1_A000_0000_0000_0000_0000_0000_0000u128 + year as u128)
    }

    pub fn declaration(&self, year: i32) -> Option<&DeclarationYear> {
        let id = Self::declaration_id(year);
        self.declarations.iter().find(|d| d.id == id && !d.deleted)
    }

    // MARK: Numbering

    pub fn next_seq(&self, kind: DocKind, year: i32) -> u32 {
        let max = self.live_docs().filter(|d| d.kind == kind && d.year == year).map(|d| d.seq).max();
        let first = match kind {
            DocKind::Devis => self.profile.first_devis_seq,
            DocKind::Facture => self.profile.first_facture_seq,
        };
        match max {
            Some(m) => (m + 1).max(first),
            None => first.max(1),
        }
    }

    /// Numbers used twice (possible if both Macs created a document while offline).
    pub fn duplicate_numbers(&self) -> Vec<(DocKind, String)> {
        let mut seen: HashMap<(DocKind, String), usize> = HashMap::new();
        for d in self.live_docs() {
            *seen.entry((d.kind, d.number())).or_default() += 1;
        }
        let mut v: Vec<(DocKind, String)> = seen.into_iter().filter(|(_, n)| *n > 1).map(|(k, _)| k).collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    }

    /// A new devis or facture with the next number and the profile's defaults.
    pub fn new_document(&self, kind: DocKind) -> Document {
        let mut d = Document { kind, ..Default::default() };
        d.seq = self.next_seq(kind, d.year);
        d.deposit_percent = if kind == DocKind::Devis { self.profile.default_deposit_percent } else { 0.0 };
        d.intro = match kind {
            DocKind::Devis => self.profile.devis_intro.clone(),
            DocKind::Facture => self.profile.facture_intro.clone(),
        };
        d.due_date = d.date + chrono::Duration::days(self.profile.payment_days);
        d
    }

    /// A facture that takes everything from a devis; the devis is left untouched.
    pub fn facture_from_devis(&self, devis_id: Uuid) -> Option<Document> {
        let devis = self.doc(devis_id)?.clone();
        let mut f = self.new_document(DocKind::Facture);
        f.client_id = devis.client_id;
        f.reference = devis.reference.clone();
        f.prestation = devis.prestation.clone();
        f.items = devis.items.clone();
        for it in &mut f.items {
            it.id = Uuid::new_v4();
        }
        f.source_devis_id = Some(devis.id);
        // A deposit already invoiced through an earlier facture of the same devis is
        // deducted; otherwise the deposit percentage of the devis is proposed.
        let earlier: f64 = self
            .live_docs()
            .filter(|d| d.kind == DocKind::Facture && d.source_devis_id == Some(devis.id))
            .map(|d| d.totals(&self.profile.vat).ttc)
            .sum();
        f.deposit_paid = if earlier > 0.0 { earlier } else { devis.deposit_amount(&self.profile.vat) };
        Some(f)
    }

    /// Links an existing facture to a devis. What the facture doesn't have yet (client,
    /// reference, prestation, articles, deposit) is taken from the devis; what it already
    /// has is kept. Returns false when either document is missing.
    pub fn fill_facture_from_devis(&mut self, facture_id: Uuid, devis_id: Uuid) -> bool {
        let Some(template) = self.facture_from_devis(devis_id) else { return false };
        let Some(f) = self.doc_mut(facture_id) else { return false };
        if f.kind != DocKind::Facture {
            return false;
        }
        f.source_devis_id = Some(devis_id);
        if f.client_id.is_none() {
            f.client_id = template.client_id;
        }
        if f.reference.trim().is_empty() {
            f.reference = template.reference;
        }
        if f.prestation.trim().is_empty() {
            f.prestation = template.prestation;
        }
        if f.items.is_empty() {
            f.items = template.items;
            if f.deposit_paid == 0.0 {
                f.deposit_paid = template.deposit_paid;
            }
        }
        self.touch(Kind::Document, facture_id);
        true
    }

    /// Factures made from a devis.
    pub fn factures_of(&self, devis_id: Uuid) -> Vec<&Document> {
        let mut v: Vec<&Document> = self.live_docs().filter(|d| d.kind == DocKind::Facture && d.source_devis_id == Some(devis_id)).collect();
        v.sort_by_key(|d| (d.year, d.seq));
        v
    }

    // MARK: Bundles

    pub fn bundle(&self) -> Bundle {
        Bundle {
            format: "ronflex-1".into(),
            saved_at: Some(Utc::now()),
            profile: self.profile.clone(),
            clients: self.clients.clone(),
            documents: self.documents.clone(),
            products: self.products.clone(),
            materials: self.materials.clone(),
            declarations: self.declarations.clone(),
            attachments: self.attachments.clone(),
        }
    }

    /// Merges a bundle in (newer record wins), then saves everything it brought.
    pub fn merge_bundle(&mut self, b: Bundle, replace_profile: bool) -> usize {
        let mut n = 0;
        if replace_profile {
            self.profile = b.profile;
            self.touch_profile();
        }
        macro_rules! merge {
            ($field:ident, $kind:expr) => {
                for r in b.$field {
                    let id = r.id();
                    if merge_one(&mut self.$field, r) {
                        self.dirty.insert(($kind, id));
                        n += 1;
                    }
                }
            };
        }
        merge!(clients, Kind::Client);
        merge!(documents, Kind::Document);
        merge!(products, Kind::Product);
        merge!(materials, Kind::Material);
        merge!(declarations, Kind::Declaration);
        merge!(attachments, Kind::Attachment);
        self.flush();
        n
    }

    /// One local copy per day, kept 60 days, outside Google Drive.
    pub fn daily_backup(&self) {
        let dir = support_dir().join("Sauvegardes");
        let today = Local::now().date_naive();
        let path = dir.join(format!("ronflex-{}.json", today.format("%Y-%m-%d")));
        if path.exists() || self.is_empty() {
            return;
        }
        let _ = write_atomic(&path, &serde_json::to_vec(&self.bundle()).unwrap());
        let mut files = json_files(&dir);
        files.sort();
        while files.len() > 60 {
            let _ = fs::remove_file(files.remove(0));
        }
    }

    pub fn years_with_activity(&self) -> Vec<i32> {
        let mut years: Vec<i32> = self.live_docs().map(|d| d.year).collect();
        for d in self.live_docs() {
            if let Some(p) = d.paid_date {
                years.push(p.year());
            }
        }
        years.push(today().year());
        years.sort();
        years.dedup();
        years.reverse();
        years
    }
}

fn parse_merge<T: Record>(vec: &mut Vec<T>, bytes: &[u8], dirty: &HashSet<(Kind, Uuid)>, kind: Kind) -> Result<(Uuid, bool), String> {
    let rec: T = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let id = rec.id();
    if dirty.contains(&(kind, id)) {
        // Local edit pending: it is newer and will be written right after.
        return Ok((id, false));
    }
    Ok((id, merge_one(vec, rec)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("ronflex-test-{name}-{}", Uuid::new_v4()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn two_macs_see_each_others_changes() {
        let dir = tmp("sync");
        let mut a = Store::open(&dir).unwrap();
        let mut b = Store::open(&dir).unwrap();

        let id = a.add_client(Client { name: "Galerie A".into(), ..Default::default() });
        a.flush();
        b.scan(false);
        assert_eq!(b.client(Some(id)).unwrap().name, "Galerie A");

        // B edits later: A picks it up.
        std::thread::sleep(Duration::from_millis(20));
        b.clients[0].name = "Galerie B".into();
        b.touch(Kind::Client, id);
        b.flush();
        a.scan(false);
        assert_eq!(a.client(Some(id)).unwrap().name, "Galerie B");

        // Deletion propagates as a tombstone.
        std::thread::sleep(Duration::from_millis(20));
        a.delete(Kind::Client, id);
        a.flush();
        b.scan(false);
        assert!(b.client(Some(id)).is_none());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn older_remote_version_does_not_win() {
        let dir = tmp("older");
        let mut a = Store::open(&dir).unwrap();
        let id = a.add_client(Client { name: "Nouveau".into(), ..Default::default() });
        a.flush();
        // Simulate a stale copy arriving from Drive.
        let mut stale = a.clients[0].clone();
        stale.name = "Ancien".into();
        stale.updated_at = stale.updated_at - chrono::Duration::hours(1);
        fs::write(dir.join("clients").join(format!("{id} (1).json")), serde_json::to_vec(&stale).unwrap()).unwrap();
        a.scan(false);
        assert_eq!(a.client(Some(id)).unwrap().name, "Nouveau");
        assert!(!dir.join("clients").join(format!("{id} (1).json")).exists());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn numbering_continues_and_respects_first_seq() {
        let dir = tmp("num");
        let mut s = Store::open(&dir).unwrap();
        s.profile.first_facture_seq = 5;
        let y = today().year();
        assert_eq!(s.next_seq(DocKind::Facture, y), 5);
        let mut d = s.new_document(DocKind::Facture);
        assert_eq!(d.seq, 5);
        d.year = y;
        s.add_document(d);
        assert_eq!(s.next_seq(DocKind::Facture, y), 6);
        assert_eq!(s.next_seq(DocKind::Devis, y), 1);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn blank_facture_can_be_linked_to_an_existing_devis() {
        let dir = tmp("fill");
        let mut s = Store::open(&dir).unwrap();
        let cid = s.add_client(Client { name: "Galerie".into(), ..Default::default() });
        let mut devis = s.new_document(DocKind::Devis);
        devis.client_id = Some(cid);
        devis.reference = "Socles".into();
        devis.deposit_percent = 30.0;
        devis.items.push(LineItem { manual_price: 1000.0, ..Default::default() });
        let did = s.add_document(devis);
        let mut f = s.new_document(DocKind::Facture);
        f.reference = "Ma référence".into();
        let fid = s.add_document(f);
        assert!(s.fill_facture_from_devis(fid, did));
        let f = s.doc(fid).unwrap();
        assert_eq!(f.source_devis_id, Some(did));
        assert_eq!(f.client_id, Some(cid));
        assert_eq!(f.reference, "Ma référence", "what the facture had is kept");
        assert_eq!(f.items.len(), 1);
        assert_eq!(f.deposit_paid, 300.0);
        assert_eq!(s.factures_of(did).len(), 1);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn facture_from_devis_copies_and_proposes_deposit() {
        let dir = tmp("fromdevis");
        let mut s = Store::open(&dir).unwrap();
        let mut devis = s.new_document(DocKind::Devis);
        devis.deposit_percent = 50.0;
        devis.items.push(LineItem { manual_price: 1000.0, ..Default::default() });
        let id = s.add_document(devis);
        let f = s.facture_from_devis(id).unwrap();
        assert_eq!(f.kind, DocKind::Facture);
        assert_eq!(f.deposit_paid, 500.0);
        assert_eq!(f.source_devis_id, Some(id));
        fs::remove_dir_all(dir).ok();
    }
}
