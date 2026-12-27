//! Ronflex — devis, factures, clients, prix et déclarations pour un artiste-auteur.

mod attachments;
mod export;
mod fmt;
mod fonts;
mod layout;
mod legacy;
mod model;
mod pdf;
mod pricing;
mod stats;
mod store;
mod tax;
mod ui;

use std::path::PathBuf;

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() -> eframe::Result<()> {
    // Command-line tools used for checks (they only act when the arguments are given).
    let data_dir = arg("--data-dir").map(PathBuf::from);
    if let (Some(dir), Some(number), Some(out)) = (data_dir.clone(), arg("--export-pdf"), arg("--to")) {
        let s = store::Store::open(&dir).expect("dossier illisible");
        let d = s.live_docs().find(|d| d.number() == number).expect("document introuvable").clone();
        std::fs::write(&out, pdf::document_pdf(&s, &d)).expect("écriture impossible");
        return Ok(());
    }
    if let (Some(dir), Some(file)) = (data_dir.clone(), arg("--import")) {
        // Fills a data folder from an old data.json, plus the example materials and example product.
        let mut s = store::Store::open(&dir).expect("dossier illisible");
        let mut b = legacy::import_file(std::path::Path::new(&file)).expect("import impossible");
        let seed = legacy::seed();
        b.products = seed.products;
        b.materials = seed.materials;
        let n = s.merge_bundle(b, true);
        println!("{n} éléments importés dans {}", dir.display());
        return Ok(());
    }
    let snapshot = arg("--snapshot-dir").map(PathBuf::from);

    let icon = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok().map(|i| {
        let i = i.to_rgba8();
        let (w, h) = i.dimensions();
        eframe::egui::IconData { rgba: i.into_raw(), width: w, height: h }
    });
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Ronflex")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1100.0, 680.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, persist_window: snapshot.is_none(), ..Default::default() };
    eframe::run_native("Ronflex", options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, data_dir, snapshot)))))
}
