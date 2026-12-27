//! Background preview of pièces externes: finds the file (it may still be downloading
//! from Google Drive), renders its pages to PNG in a local cache, and hands textures to
//! the UI. Nothing here touches Drive files on the UI thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use uuid::Uuid;

use crate::attachments;
use crate::model::Attachment;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Pending,
    /// Metadata is here but not the file: Google Drive is still syncing it.
    Missing,
    Ready { path: PathBuf, pages: Vec<PathBuf> },
    /// The file is here but can't be previewed (Word, Excel…): open it in its app.
    NoPreview { path: PathBuf },
    Error(String),
}

struct Job {
    dir: PathBuf,
    att: Attachment,
}

pub struct Pieces {
    status: Arc<Mutex<HashMap<Uuid, (Status, Instant)>>>,
    tx: Sender<Job>,
    textures: HashMap<(Uuid, usize), (egui::TextureHandle, [usize; 2])>,
}

impl Default for Pieces {
    fn default() -> Self {
        let status: Arc<Mutex<HashMap<Uuid, (Status, Instant)>>> = Default::default();
        let (tx, rx) = channel::<Job>();
        let st = status.clone();
        std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                let s = render(&job.dir, &job.att);
                st.lock().unwrap().insert(job.att.id, (s, Instant::now()));
            }
        });
        Pieces { status, tx, textures: HashMap::new() }
    }
}

impl Pieces {
    /// Current status, asking the worker when unknown or when a missing file should be
    /// looked for again.
    pub fn status(&self, dir: &Path, att: &Attachment) -> Status {
        let mut map = self.status.lock().unwrap();
        let retry = match map.get(&att.id) {
            None => true,
            Some((Status::Missing, at)) => at.elapsed() > Duration::from_secs(4),
            Some((Status::Error(_), at)) => at.elapsed() > Duration::from_secs(30),
            _ => false,
        };
        if retry {
            map.insert(att.id, (Status::Pending, Instant::now()));
            let _ = self.tx.send(Job { dir: dir.to_path_buf(), att: att.clone() });
            return Status::Pending;
        }
        map.get(&att.id).map(|(s, _)| s.clone()).unwrap_or(Status::Pending)
    }

    /// Forget what is known about a piece (after it was edited or moved).
    pub fn refresh(&mut self, id: Uuid) {
        self.status.lock().unwrap().remove(&id);
        self.textures.retain(|(i, _), _| *i != id);
    }

    /// Texture of one rendered page, loaded once.
    pub fn texture(&mut self, ctx: &egui::Context, id: Uuid, page: usize, png: &Path) -> Option<(egui::TextureId, [usize; 2])> {
        if let Some((t, size)) = self.textures.get(&(id, page)) {
            return Some((t.id(), *size));
        }
        let img = image::open(png).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let t = ctx.load_texture(format!("piece-{id}-{page}"), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR);
        let tid = t.id();
        self.textures.insert((id, page), (t, size));
        Some((tid, size))
    }
}

fn cache_dir(att: &Attachment) -> PathBuf {
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/tmp"));
    let key = if att.sha256.is_empty() { att.id.to_string() } else { att.sha256.clone() };
    home.join("Library/Caches/Ronflex/previews").join(key)
}

fn pages_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|it| it.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "png").unwrap_or(false)).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The PDF renderer shipped next to the app's binary (see scripts/build-pdfpages.sh).
fn pdf_helper() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join("ronflex-pdfpages");
    p.is_file().then_some(p)
}

fn render(dir: &Path, att: &Attachment) -> Status {
    let Some(path) = attachments::locate(dir, att) else { return Status::Missing };
    let out = cache_dir(att);
    let done = out.join(".ok");
    if done.is_file() {
        let pages = pages_in(&out);
        return if pages.is_empty() { Status::NoPreview { path } } else { Status::Ready { path, pages } };
    }
    let _ = std::fs::remove_dir_all(&out);
    if let Err(e) = std::fs::create_dir_all(&out) {
        return Status::Error(e.to_string());
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ok = match ext.as_str() {
        "pdf" => match pdf_helper() {
            Some(h) => Command::new(h).arg(&path).arg(&out).arg("1400").output().map(|o| o.status.success()).unwrap_or(false),
            // Without the helper (dev build): first page through Quick Look.
            None => Command::new("qlmanage").args(["-t", "-s", "1400", "-o"]).arg(&out).arg(&path).output().map(|o| o.status.success()).unwrap_or(false),
        },
        "png" | "jpg" | "jpeg" | "gif" | "webp" => match image::open(&path) {
            Ok(img) => img.thumbnail(1800, 1800).save(out.join("page-001.png")).is_ok(),
            Err(_) => false,
        },
        "heic" | "tif" | "tiff" => Command::new("sips")
            .args(["-s", "format", "png", "-Z", "1800"])
            .arg(&path)
            .arg("--out")
            .arg(out.join("page-001.png"))
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false),
        _ => true,
    };
    if !ok {
        return Status::Error("Aperçu impossible pour ce fichier".into());
    }
    let _ = std::fs::write(&done, b"");
    let pages = pages_in(&out);
    if pages.is_empty() {
        Status::NoPreview { path }
    } else {
        Status::Ready { path, pages }
    }
}
