//! The application shell: menu bar, tool strip, status bar, quick actions (⌘K),
//! toasts, and the routing between screens.

pub mod atelier;
pub mod clients;
pub mod dashboard;
pub mod declarations;
pub mod documents;
pub mod preview;
pub mod pieces;
pub mod products;
pub mod progression;
pub mod settings;
pub mod setup;
pub mod theme;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, CornerRadius, Key, Layout, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;
use uuid::Uuid;

use crate::export::{self, MailKind};
use crate::model::*;
use crate::store::{Kind, LocalConfig, Store, ThemePref};
use theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Clients,
    Devis,
    Factures,
    Atelier,
    Produits,
    Progression,
    Declarations,
    Reglages,
}

impl Screen {
    pub const TOOLS: [Screen; 8] = [
        Screen::Dashboard,
        Screen::Clients,
        Screen::Devis,
        Screen::Factures,
        Screen::Atelier,
        Screen::Produits,
        Screen::Progression,
        Screen::Declarations,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Screen::Dashboard => "Tableau de bord",
            Screen::Clients => "Clients",
            Screen::Devis => "Devis",
            Screen::Factures => "Factures",
            Screen::Atelier => "Atelier des prix",
            Screen::Produits => "Produits",
            Screen::Progression => "Progression",
            Screen::Declarations => "Déclarations",
            Screen::Reglages => "Mes infos",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Screen::Dashboard => icon::SQUARES_FOUR,
            Screen::Clients => icon::USERS,
            Screen::Devis => icon::FILE_TEXT,
            Screen::Factures => icon::RECEIPT,
            Screen::Atelier => icon::FLASK,
            Screen::Produits => icon::PACKAGE,
            Screen::Progression => icon::CHART_LINE_UP,
            Screen::Declarations => icon::BANK,
            Screen::Reglages => icon::GEAR,
        }
    }
    fn shortcut(self) -> Option<usize> {
        Screen::TOOLS.iter().position(|s| *s == self).map(|i| i + 1)
    }
}

pub enum Action {
    Go(Screen),
    NewDocument(DocKind, Option<Uuid>),
    FactureFromDevis(Uuid),
    /// Link an existing facture to a devis (facture, devis).
    FillFactureFromDevis(Uuid, Uuid),
    /// Open the "facture à partir d'un devis" picker.
    PickDevisForFacture,
    OpenDoc(Uuid),
    DuplicateDoc(Uuid),
    NewClient,
    OpenClient(Uuid),
    NewProduct,
    OpenProduct(Uuid),
    ProductToAtelier(Uuid),
    ProductToNewDevis(Uuid),
    ExportPdf(Uuid),
    Email(Uuid, MailKind),
    MarkPaid(Uuid),
    AskDelete(Kind, Uuid, String),
    ExportReceipts(i32),
    ExportBackup,
    RestoreBackup,
    ImportLegacy(Option<PathBuf>),
    RevealData,
    ChangeFolder,
    Toast(String, bool),
    Palette,
    SetTheme(ThemePref),
}

pub struct Toast {
    text: String,
    error: bool,
    at: Instant,
}

pub struct Confirm {
    kind: Kind,
    id: Uuid,
    label: String,
}

#[derive(Default)]
pub struct Palette {
    open: bool,
    query: String,
    selected: usize,
    just_opened: bool,
}

pub struct Snapshot {
    pub dir: PathBuf,
    pub step: usize,
    pub frame: usize,
}

pub struct App {
    pub store: Option<Store>,
    pub config: LocalConfig,
    pub screen: Screen,
    pub setup: setup::State,
    pub clients: clients::State,
    pub docs: documents::State,
    pub atelier: atelier::State,
    pub products: products::State,
    pub progression: progression::State,
    pub decl: declarations::State,
    pub settings: settings::State,
    pub tex: preview::Textures,
    palette: Palette,
    toasts: Vec<Toast>,
    confirm: Option<Confirm>,
    pub actions: Vec<Action>,
    pub snapshot: Option<Snapshot>,
    backup_done: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, data_dir: Option<PathBuf>, snapshot: Option<PathBuf>) -> App {
        theme::install_fonts(&cc.egui_ctx);
        let config = LocalConfig::load();
        theme::set_light(theme::wants_light(config.theme, &cc.egui_ctx));
        theme::apply(&cc.egui_ctx);
        let dir = data_dir.or_else(|| config.data_dir.clone());
        let mut app = App {
            store: None,
            config,
            screen: Screen::Dashboard,
            setup: setup::State::default(),
            clients: Default::default(),
            docs: Default::default(),
            atelier: Default::default(),
            products: Default::default(),
            progression: Default::default(),
            decl: Default::default(),
            settings: Default::default(),
            tex: Default::default(),
            palette: Default::default(),
            toasts: vec![],
            confirm: None,
            actions: vec![],
            snapshot: snapshot.map(|dir| Snapshot { dir, step: 0, frame: 0 }),
            backup_done: false,
        };
        if let Some(dir) = dir {
            match Store::open(&dir) {
                Ok(s) => {
                    app.atelier.reset(&s);
                    if app.snapshot.is_some() {
                        if let Some(p) = s.live_products().next() {
                            app.atelier.load_product(p);
                        }
                    }
                    app.store = Some(s);
                }
                Err(e) => app.setup.error = Some(e),
            }
        }
        app
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), error: false, at: Instant::now() });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), error: true, at: Instant::now() });
    }

    /// Opens a data folder (after the setup or a folder change).
    pub fn open_folder(&mut self, dir: PathBuf) -> Result<(), String> {
        if let Some(s) = &mut self.store {
            s.flush();
        }
        let s = Store::open(&dir)?;
        self.config.data_dir = Some(dir);
        let _ = self.config.save();
        self.atelier.reset(&s);
        self.store = Some(s);
        self.screen = Screen::Dashboard;
        Ok(())
    }

    fn run_actions(&mut self, ctx: &egui::Context) {
        let actions: Vec<Action> = std::mem::take(&mut self.actions);
        for a in actions {
            self.run(a, ctx);
        }
    }

    fn run(&mut self, a: Action, _ctx: &egui::Context) {
        if let Action::Toast(t, err) = a {
            self.toasts.push(Toast { text: t, error: err, at: Instant::now() });
            return;
        }
        if let Action::SetTheme(t) = a {
            self.config.theme = t;
            let _ = self.config.save();
            return;
        }
        if let Action::Palette = a {
            self.palette.open = true;
            self.palette.just_opened = true;
            self.palette.query.clear();
            self.palette.selected = 0;
            return;
        }
        if let Action::ChangeFolder = a {
            if let Some(dir) = rfd::FileDialog::new().set_title("Choisir le dossier des données").pick_folder() {
                if let Err(e) = self.open_folder(dir) {
                    self.error(e);
                }
            }
            return;
        }
        let Some(store) = self.store.as_mut() else { return };
        match a {
            Action::Go(s) => self.screen = s,
            Action::NewDocument(kind, client) => {
                let mut d = store.new_document(kind);
                d.client_id = client;
                let id = store.add_document(d);
                self.docs.select(kind, id);
                self.screen = if kind == DocKind::Devis { Screen::Devis } else { Screen::Factures };
            }
            Action::FactureFromDevis(devis) => {
                if let Some(f) = store.facture_from_devis(devis) {
                    let n = f.number();
                    let id = store.add_document(f);
                    if let Some(d) = store.doc_mut(devis) {
                        if d.status != DevisStatus::Accepte {
                            d.status = DevisStatus::Accepte;
                            store.touch(Kind::Document, devis);
                        }
                    }
                    self.docs.select(DocKind::Facture, id);
                    self.screen = Screen::Factures;
                    self.toast(format!("Facture {n} créée à partir du devis"));
                }
            }
            Action::FillFactureFromDevis(fid, did) => {
                if store.fill_facture_from_devis(fid, did) {
                    let n = store.doc(did).map(|d| d.number()).unwrap_or_default();
                    self.toast(format!("Facture reliée au devis {n}"));
                }
            }
            Action::PickDevisForFacture => {
                self.screen = Screen::Factures;
                self.docs.open_picker(documents::Picker::NewFacture);
            }
            Action::OpenDoc(id) => {
                if let Some(d) = store.doc(id) {
                    let kind = d.kind;
                    self.docs.select(kind, id);
                    self.screen = if kind == DocKind::Devis { Screen::Devis } else { Screen::Factures };
                }
            }
            Action::DuplicateDoc(id) => {
                if let Some(src) = store.doc(id).cloned() {
                    let mut d = store.new_document(src.kind);
                    d.client_id = src.client_id;
                    d.reference = src.reference.clone();
                    d.prestation = src.prestation.clone();
                    d.intro = src.intro.clone();
                    d.items = src.items.iter().map(|it| LineItem { id: Uuid::new_v4(), ..it.clone() }).collect();
                    d.deposit_percent = src.deposit_percent;
                    let n = d.title();
                    let id = store.add_document(d);
                    self.docs.select(src.kind, id);
                    self.toast(format!("{n} créé (copie)"));
                }
            }
            Action::NewClient => {
                let id = store.add_client(Client::default());
                self.clients.selected = Some(id);
                self.clients.focus_name = true;
                self.screen = Screen::Clients;
            }
            Action::OpenClient(id) => {
                self.clients.selected = Some(id);
                self.screen = Screen::Clients;
            }
            Action::NewProduct => {
                self.atelier.reset(store);
                self.screen = Screen::Atelier;
            }
            Action::OpenProduct(id) => {
                self.products.selected = Some(id);
                self.screen = Screen::Produits;
            }
            Action::ProductToAtelier(id) => {
                if let Some(p) = store.products.iter().find(|p| p.id == id) {
                    self.atelier.load_product(p);
                    self.screen = Screen::Atelier;
                }
            }
            Action::ProductToNewDevis(pid) => {
                let mut d = store.new_document(DocKind::Devis);
                if let Some(p) = store.products.iter().find(|p| p.id == pid) {
                    d.items.push(p.to_line(&store.profile.vat));
                    if d.prestation.is_empty() {
                        d.prestation = p.name.clone();
                    }
                }
                let id = store.add_document(d);
                self.docs.select(DocKind::Devis, id);
                self.screen = Screen::Devis;
            }
            Action::ExportPdf(id) => {
                if let Some(d) = store.doc(id).cloned() {
                    match export::save_pdf(store, &d) {
                        Ok(p) => {
                            export::open(&p);
                            self.toast(format!("PDF enregistré dans {}", p.parent().map(|x| x.display().to_string()).unwrap_or_default()));
                        }
                        Err(e) => self.error(e),
                    }
                }
            }
            Action::Email(id, kind) => {
                if let Some(d) = store.doc(id).cloned() {
                    match export::email(store, &d, kind) {
                        Ok(()) => {
                            if d.kind == DocKind::Devis && d.status == DevisStatus::Brouillon {
                                if let Some(dm) = store.doc_mut(id) {
                                    dm.status = DevisStatus::Envoye;
                                }
                                store.touch(Kind::Document, id);
                            }
                            self.toast("Message prêt dans Mail");
                        }
                        Err(e) => self.error(e),
                    }
                }
            }
            Action::MarkPaid(id) => {
                if let Some(d) = store.doc_mut(id) {
                    d.is_paid = true;
                    d.paid_date = Some(today());
                    store.touch(Kind::Document, id);
                    self.toast("Facture marquée payée");
                }
            }
            Action::AskDelete(kind, id, label) => self.confirm = Some(Confirm { kind, id, label }),
            Action::ExportReceipts(year) => {
                let docs: Vec<&Document> = store.live_docs().collect();
                let r = crate::tax::receipts(&docs, year, &store.profile.vat, &|id| store.client_name(id), store.declaration(year));
                let csv = export::receipts_csv(&r, year);
                if let Some(path) = rfd::FileDialog::new().set_file_name(format!("Livre des recettes {year}.csv")).save_file() {
                    match std::fs::write(&path, csv) {
                        Ok(()) => {
                            export::reveal(&path);
                            self.toast("Livre des recettes exporté");
                        }
                        Err(e) => self.error(e.to_string()),
                    }
                }
            }
            Action::ExportBackup => {
                let name = format!("Ronflex - sauvegarde {}.json", today().format("%Y-%m-%d"));
                if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
                    match std::fs::write(&path, serde_json::to_vec_pretty(&store.bundle()).unwrap()) {
                        Ok(()) => self.toast("Sauvegarde exportée"),
                        Err(e) => self.error(e.to_string()),
                    }
                }
            }
            Action::RestoreBackup => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_directory(crate::store::support_dir().join("Sauvegardes"))
                    .add_filter("Sauvegarde", &["json"])
                    .pick_file()
                {
                    match crate::legacy::import_file(&path) {
                        Ok(b) => {
                            let n = store.merge_bundle(b, false);
                            self.toast(format!("{n} éléments restaurés"));
                        }
                        Err(e) => self.error(e),
                    }
                }
            }
            Action::ImportLegacy(path) => {
                let path = path.or_else(|| rfd::FileDialog::new().add_filter("data.json", &["json"]).pick_file());
                if let Some(path) = path {
                    match crate::legacy::import_file(&path) {
                        Ok(mut b) => {
                            // Example materials only if the library is empty.
                            if !store.materials.is_empty() {
                                b.materials.clear();
                            }
                            let replace = store.profile.name.trim().is_empty();
                            let n = store.merge_bundle(b, replace);
                            self.toast(format!("Import terminé : {n} éléments"));
                        }
                        Err(e) => self.error(e),
                    }
                }
            }
            Action::RevealData => export::reveal(&store.dir.join("profil.json")),
            Action::Toast(..) | Action::Palette | Action::ChangeFolder | Action::SetTheme(_) => {}
        }
    }

    // MARK: - Shell

    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu")
            .frame(egui::Frame::new().fill(chrome()).inner_margin(Margin::symmetric(8, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}  Ronflex", icon::PAINT_BRUSH)).color(brass()).strong());
                    ui.add_space(10.0);
                    egui::menu::bar(ui, |ui| {
                        ui.menu_button("Fichier", |ui| {
                            ui.set_min_width(240.0);
                            if ui.button(format!("{}  Nouveau devis        ⌘N", icon::FILE_PLUS)).clicked() {
                                self.actions.push(Action::NewDocument(DocKind::Devis, None));
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Nouvelle facture   ⇧⌘N", icon::RECEIPT)).clicked() {
                                self.actions.push(Action::NewDocument(DocKind::Facture, None));
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Facture à partir d’un devis…", icon::FILE_TEXT)).clicked() {
                                self.actions.push(Action::PickDevisForFacture);
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Nouveau client", icon::USER_PLUS)).clicked() {
                                self.actions.push(Action::NewClient);
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Nouveau produit", icon::FLASK)).clicked() {
                                self.actions.push(Action::NewProduct);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button(format!("{}  Exporter le livre des recettes…", icon::DOWNLOAD_SIMPLE)).clicked() {
                                self.actions.push(Action::ExportReceipts(self.decl.year()));
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Exporter une sauvegarde…", icon::DOWNLOAD_SIMPLE)).clicked() {
                                self.actions.push(Action::ExportBackup);
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Restaurer une sauvegarde…", icon::ARROW_COUNTER_CLOCKWISE)).clicked() {
                                self.actions.push(Action::RestoreBackup);
                                ui.close_menu();
                            }
                            if ui.button(format!("{}  Importer depuis « Devis & Factures »…", icon::UPLOAD_SIMPLE)).clicked() {
                                self.actions.push(Action::ImportLegacy(None));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button(format!("{}  Afficher le dossier des données", icon::FOLDER_OPEN)).clicked() {
                                self.actions.push(Action::RevealData);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Affichage", |ui| {
                            ui.set_min_width(220.0);
                            for s in Screen::TOOLS.iter().chain([Screen::Reglages].iter()) {
                                let sc = s.shortcut().map(|n| format!("   ⌘{n}")).unwrap_or_default();
                                if ui.button(format!("{}  {}{sc}", s.icon(), s.label())).clicked() {
                                    self.screen = *s;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            for t in ThemePref::ALL {
                                let ic = match t {
                                    ThemePref::Sombre => icon::MOON,
                                    ThemePref::Clair => icon::SUN,
                                    ThemePref::Systeme => icon::LAPTOP,
                                };
                                if ui.radio(self.config.theme == t, format!("{ic}  Thème {}", t.label().to_lowercase())).clicked() {
                                    self.actions.push(Action::SetTheme(t));
                                    ui.close_menu();
                                }
                            }
                        });
                        if ui.button("Actions rapides  ⌘K").clicked() {
                            self.actions.push(Action::Palette);
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(10.0);
                        if let Some(s) = &self.store {
                            sync_badge(ui, s);
                        }
                    });
                });
            });
    }

    fn tool_strip(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("tools")
            .exact_width(52.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(strip()).inner_margin(Margin::symmetric(6, 10)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    for s in Screen::TOOLS {
                        tool_button(ui, s, &mut self.screen);
                        if s == Screen::Factures || s == Screen::Produits {
                            ui.add_space(4.0);
                            let r = ui.allocate_exact_size(Vec2::new(28.0, 1.0), Sense::hover()).0;
                            ui.painter().rect_filled(r, CornerRadius::ZERO, border());
                            ui.add_space(4.0);
                        }
                    }
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        tool_button(ui, Screen::Reglages, &mut self.screen);
                        let r = ui
                            .add(egui::Button::new(RichText::new(icon::LIGHTNING).size(18.0).color(brass())).frame(false).min_size(Vec2::splat(38.0)))
                            .on_hover_text("Actions rapides (⌘K)");
                        if r.clicked() {
                            self.actions.push(Action::Palette);
                        }
                    });
                });
            });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.store else { return };
        egui::TopBottomPanel::bottom("status")
            .exact_height(24.0)
            .frame(egui::Frame::new().fill(chrome()).inner_margin(Margin::symmetric(10, 3)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(format!("{} {}", icon::FOLDER_OPEN, s.dir.display())).size(10.5).color(faint()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let n_docs = s.live_docs().count();
                        let n_cl = s.live_clients().count();
                        let n_pr = s.live_products().count();
                        ui.label(
                            RichText::new(format!("{n_cl} clients · {n_docs} documents · {n_pr} produits"))
                                .size(10.5)
                                .color(faint()),
                        );
                        if let Some(e) = &s.error {
                            ui.label(RichText::new(format!("{} {e}", icon::WARNING)).size(10.5).color(red()));
                        }
                    });
                });
            });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        if !cmd {
            return;
        }
        let pressed = |k: Key| ctx.input_mut(|i| i.consume_key(i.modifiers, k));
        if pressed(Key::K) {
            self.actions.push(Action::Palette);
        }
        if pressed(Key::N) {
            let kind = if shift { DocKind::Facture } else { DocKind::Devis };
            self.actions.push(Action::NewDocument(kind, None));
        }
        if pressed(Key::S) {
            if let Some(s) = &mut self.store {
                s.flush();
                self.toast("Enregistré");
            }
        }
        if pressed(Key::E) {
            if let Some(id) = self.docs.current(self.screen) {
                self.actions.push(Action::ExportPdf(id));
            }
        }
        let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
        for (i, k) in keys.iter().enumerate() {
            if pressed(*k) {
                self.screen = Screen::TOOLS[i];
            }
        }
        if pressed(Key::Comma) {
            self.screen = Screen::Reglages;
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(if t.error { 8 } else { 4 }));
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -36.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                for t in &self.toasts {
                    egui::Frame::new()
                        .fill(if t.error { toast_err_bg() } else { toast_bg() })
                        .stroke(Stroke::new(1.0_f32, if t.error { red() } else { border() }))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width().min(380.0));
                            let ic = if t.error { icon::WARNING } else { icon::CHECK_CIRCLE };
                            ui.label(RichText::new(format!("{ic}  {}", t.text)).color(if t.error { toast_err_text() } else { fg() }));
                        });
                    ui.add_space(6.0);
                }
            });
    }

    fn confirm_ui(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let mut close = false;
        let mut delete = false;
        egui::Modal::new(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(format!("{}  Supprimer {} ?", icon::TRASH, c.label)).size(15.0).strong());
            ui.add_space(4.0);
            ui.label(RichText::new("La suppression est synchronisée sur l’autre Mac. Une sauvegarde quotidienne reste disponible (Fichier → Restaurer).").color(muted()));
            if c.kind == Kind::Document && c.label.contains("facture") {
                ui.add_space(4.0);
                ui.label(RichText::new("Une facture déjà envoyée ne doit pas être supprimée (les numéros doivent se suivre) : en cas d’erreur, fais plutôt une facture d’avoir.").color(orange()));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if danger(ui, "Supprimer").clicked() {
                    delete = true;
                }
                if ghost(ui, "Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    close = true;
                }
            });
        });
        if delete {
            let (kind, id) = (c.kind, c.id);
            if let Some(s) = &mut self.store {
                s.delete(kind, id);
            }
            self.docs.forget(id);
            if self.clients.selected == Some(id) {
                self.clients.selected = None;
            }
            if self.products.selected == Some(id) {
                self.products.selected = None;
            }
            self.confirm = None;
        } else if close {
            self.confirm = None;
        }
    }
}

fn tool_button(ui: &mut egui::Ui, s: Screen, current: &mut Screen) {
    let selected = *current == s;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let bg = if selected {
        accent_dim()
    } else if resp.hovered() {
        hover_strong()
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(rect.left() - 6.0, rect.top() + 8.0), Vec2::new(3.0, 22.0)),
            CornerRadius::same(2),
            accent(),
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        s.icon(),
        egui::FontId::proportional(19.0),
        if selected { on_selected() } else { muted() },
    );
    let tip = match s.shortcut() {
        Some(n) => format!("{}   ⌘{n}", s.label()),
        None => s.label().to_string(),
    };
    if resp.on_hover_text(tip).clicked() {
        *current = s;
    }
    ui.add_space(4.0);
}

fn sync_badge(ui: &mut egui::Ui, s: &Store) {
    let (text, color, tip) = if s.error.is_some() {
        (format!("{} Problème d’enregistrement", icon::WARNING), red(), s.error.clone().unwrap_or_default())
    } else if s.has_pending() {
        (format!("{} Enregistrement…", icon::CLOUD_ARROW_UP), orange(), "Les modifications partent vers Google Drive".into())
    } else {
        let at = s.last_sync.map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default();
        (format!("{} Synchronisé", icon::CLOUD_CHECK), green(), format!("Dossier vérifié à {at}\n{}", s.dir.display()))
    };
    ui.label(RichText::new(text).size(11.0).color(color)).on_hover_text(tip);
    if !s.others.is_empty() {
        let names: Vec<String> = s.others.iter().map(|o| o.device.clone()).collect();
        ui.label(RichText::new(format!("{} aussi ouvert sur {}", icon::LINK, names.join(", "))).size(11.0).color(muted()));
    }
}

// MARK: - Quick actions palette

struct Entry {
    icon: &'static str,
    label: String,
    hint: String,
    action: fn(&App, Uuid) -> Action,
    id: Uuid,
}

fn palette_entries(app: &App) -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    let fixed: [(&str, &str, &str, fn(&App, Uuid) -> Action); 14] = [
        (icon::CHART_LINE_UP, "Ma progression (revenus par mois / année)", "⌘7", |_, _| Action::Go(Screen::Progression)),
        (icon::FILE_PLUS, "Nouveau devis", "⌘N", |_, _| Action::NewDocument(DocKind::Devis, None)),
        (icon::RECEIPT, "Nouvelle facture", "⇧⌘N", |_, _| Action::NewDocument(DocKind::Facture, None)),
        (icon::FILE_TEXT, "Facture à partir d’un devis…", "", |_, _| Action::PickDevisForFacture),
        (icon::USER_PLUS, "Nouveau client", "", |_, _| Action::NewClient),
        (icon::FLASK, "Calculer un prix (Atelier)", "", |_, _| Action::NewProduct),
        (icon::SQUARES_FOUR, "Tableau de bord", "⌘1", |_, _| Action::Go(Screen::Dashboard)),
        (icon::BANK, "Préparer mes déclarations URSSAF / impôts", "⌘8", |_, _| Action::Go(Screen::Declarations)),
        (icon::DOWNLOAD_SIMPLE, "Exporter le livre des recettes", "", |a, _| Action::ExportReceipts(a.decl.year())),
        (icon::PACKAGE, "Produits", "⌘6", |_, _| Action::Go(Screen::Produits)),
        (icon::GEAR, "Mes infos", "⌘,", |_, _| Action::Go(Screen::Reglages)),
        (icon::DOWNLOAD_SIMPLE, "Exporter une sauvegarde", "", |_, _| Action::ExportBackup),
        (icon::UPLOAD_SIMPLE, "Importer depuis « Devis & Factures »", "", |_, _| Action::ImportLegacy(None)),
        (icon::FOLDER_OPEN, "Afficher le dossier des données", "", |_, _| Action::RevealData),
    ];
    for (ic, l, h, a) in fixed {
        v.push(Entry { icon: ic, label: l.into(), hint: h.into(), action: a, id: Uuid::nil() });
    }
    if theme::is_light() {
        v.push(Entry { icon: icon::MOON, label: "Passer en thème sombre".into(), hint: String::new(), action: |_, _| Action::SetTheme(ThemePref::Sombre), id: Uuid::nil() });
    } else {
        v.push(Entry { icon: icon::SUN, label: "Passer en thème clair".into(), hint: String::new(), action: |_, _| Action::SetTheme(ThemePref::Clair), id: Uuid::nil() });
    }
    if let Some(s) = &app.store {
        let vat = &s.profile.vat;
        for d in s.live_docs().filter(|d| d.kind == DocKind::Facture && !d.is_paid) {
            v.push(Entry {
                icon: icon::CHECK_CIRCLE,
                label: format!("Marquer payée : facture {} — {}", d.number(), s.client_name(d.client_id)),
                hint: crate::fmt::euro(d.amount_due(vat)),
                action: |_, id| Action::MarkPaid(id),
                id: d.id,
            });
        }
        let invoiced: Vec<Uuid> = s.live_docs().filter_map(|d| d.source_devis_id).collect();
        for d in s.live_docs().filter(|d| d.kind == DocKind::Devis && d.status != DevisStatus::Refuse && !invoiced.contains(&d.id)) {
            v.push(Entry {
                icon: icon::RECEIPT,
                label: format!("Facturer le devis {} — {}", d.number(), s.client_name(d.client_id)),
                hint: String::new(),
                action: |_, id| Action::FactureFromDevis(id),
                id: d.id,
            });
        }
        let mut docs: Vec<&Document> = s.live_docs().collect();
        docs.sort_by(|a, b| b.date.cmp(&a.date).then(b.seq.cmp(&a.seq)));
        for d in docs {
            v.push(Entry {
                icon: if d.kind == DocKind::Devis { icon::FILE_TEXT } else { icon::RECEIPT },
                label: format!("{} — {} {}", d.title(), s.client_name(d.client_id), d.reference),
                hint: crate::fmt::euro(d.totals(vat).ttc),
                action: |_, id| Action::OpenDoc(id),
                id: d.id,
            });
        }
        for c in s.live_clients() {
            v.push(Entry { icon: icon::USERS, label: c.display_name().to_string(), hint: "Client".into(), action: |_, id| Action::OpenClient(id), id: c.id });
        }
        for p in s.live_products() {
            v.push(Entry {
                icon: icon::PACKAGE,
                label: p.display_name().to_string(),
                hint: crate::fmt::euro(p.price_ht),
                action: |_, id| Action::OpenProduct(id),
                id: p.id,
            });
            v.push(Entry {
                icon: icon::FILE_PLUS,
                label: format!("Nouveau devis avec « {} »", p.display_name()),
                hint: String::new(),
                action: |_, id| Action::ProductToNewDevis(id),
                id: p.id,
            });
        }
    }
    v
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'ù' | 'û' => 'u',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

pub fn matches(hay: &str, query: &str) -> bool {
    let h = normalize(hay);
    normalize(query).split_whitespace().all(|w| h.contains(w))
}

impl App {
    fn palette_ui(&mut self, ctx: &egui::Context) {
        if !self.palette.open {
            return;
        }
        let entries = palette_entries(self);
        let q = self.palette.query.clone();
        let filtered: Vec<&Entry> = entries.iter().filter(|e| q.is_empty() || matches(&format!("{} {}", e.label, e.hint), &q)).take(12).collect();
        let mut run: Option<Action> = None;
        let mut close = false;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("palette"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(screen.center().x - 280.0, screen.top() + 90.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(popover())
                    .stroke(Stroke::new(1.0_f32, border()))
                    .corner_radius(CornerRadius::same(10))
                    .shadow(egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(160) })
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(560.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::MAGNIFYING_GLASS).size(16.0).color(muted()));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.palette.query)
                                    .hint_text("Que veux-tu faire ? (facture, client, produit, URSSAF…)")
                                    .frame(false)
                                    .font(egui::FontId::proportional(15.0))
                                    .desired_width(ui.available_width()),
                            );
                            if self.palette.just_opened {
                                r.request_focus();
                                self.palette.just_opened = false;
                            }
                            if r.changed() {
                                self.palette.selected = 0;
                            }
                        });
                        ui.separator();
                        let n = filtered.len();
                        if ui.input(|i| i.key_pressed(Key::ArrowDown)) && n > 0 {
                            self.palette.selected = (self.palette.selected + 1) % n;
                        }
                        if ui.input(|i| i.key_pressed(Key::ArrowUp)) && n > 0 {
                            self.palette.selected = (self.palette.selected + n - 1) % n;
                        }
                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        for (i, e) in filtered.iter().enumerate() {
                            let sel = i == self.palette.selected;
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                            if sel || resp.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(5), if sel { accent_dim() } else { hover_strong() });
                            }
                            ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), egui::Align2::LEFT_CENTER, e.icon, egui::FontId::proportional(15.0), if sel { on_selected() } else { muted() });
                            let label: String = if e.label.chars().count() > 62 { e.label.chars().take(60).collect::<String>() + "…" } else { e.label.clone() };
                            ui.painter().text(rect.left_center() + Vec2::new(34.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), fg());
                            ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), egui::Align2::RIGHT_CENTER, &e.hint, egui::FontId::proportional(11.5), faint());
                            if resp.clicked() || (sel && enter) {
                                run = Some((e.action)(self, e.id));
                            }
                        }
                        if filtered.is_empty() {
                            ui.label(RichText::new("Aucun résultat").color(faint()));
                        }
                    });
            });
        if ctx.input(|i| i.pointer.any_click()) && !ctx.is_pointer_over_area() {
            close = true;
        }
        if let Some(a) = run {
            self.actions.push(a);
            close = true;
        }
        if close {
            self.palette.open = false;
        }
    }

    fn snapshot_step(&mut self, ctx: &egui::Context) {
        let Some(snap) = &mut self.snapshot else { return };
        let plan: [Screen; 9] = [
            Screen::Dashboard,
            Screen::Clients,
            Screen::Devis,
            Screen::Factures,
            Screen::Atelier,
            Screen::Produits,
            Screen::Progression,
            Screen::Declarations,
            Screen::Reglages,
        ];
        let screenshot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        if let Some(img) = screenshot {
            let name = format!("{:02}-{}.png", snap.step, plan[snap.step.min(plan.len() - 1)].label());
            let path = snap.dir.join(name);
            let [w, h] = img.size;
            let mut buf = image::RgbaImage::new(w as u32, h as u32);
            for (i, p) in img.pixels.iter().enumerate() {
                buf.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba(p.to_array()));
            }
            let _ = buf.save(path);
            snap.step += 1;
            snap.frame = 0;
            if snap.step >= plan.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.screen = plan[snap.step.min(plan.len() - 1)];
        snap.frame += 1;
        if snap.frame == 12 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let light = theme::wants_light(self.config.theme, ctx);
        if light != theme::is_light() {
            theme::set_light(light);
            theme::apply(ctx);
        }
        self.snapshot_step(ctx);
        if self.store.is_none() {
            setup::show(self, ctx);
            self.run_actions(ctx);
            self.toasts_ui(ctx);
            return;
        }
        if let Some(s) = &mut self.store {
            s.tick();
            if !self.backup_done && self.snapshot.is_none() {
                s.daily_backup();
                self.backup_done = true;
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        self.shortcuts(ctx);
        self.menu_bar(ctx);
        self.status_bar(ctx);
        self.tool_strip(ctx);
        match self.screen {
            Screen::Dashboard => dashboard::show(self, ctx),
            Screen::Clients => clients::show(self, ctx),
            Screen::Devis => documents::show(self, ctx, DocKind::Devis),
            Screen::Factures => documents::show(self, ctx, DocKind::Facture),
            Screen::Atelier => atelier::show(self, ctx),
            Screen::Produits => products::show(self, ctx),
            Screen::Progression => progression::show(self, ctx),
            Screen::Declarations => declarations::show(self, ctx),
            Screen::Reglages => settings::show(self, ctx),
        }
        self.palette_ui(ctx);
        self.confirm_ui(ctx);
        self.toasts_ui(ctx);
        self.run_actions(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(s) = &mut self.store {
            s.flush();
        }
    }
}

/// The contextual options bar under the menu (like Photoshop's), shared by screens.
pub fn options_bar(ctx: &egui::Context, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::TopBottomPanel::top("options")
        .exact_height(40.0)
        .frame(egui::Frame::new().fill(options_bg()).inner_margin(Margin::symmetric(14, 6)).stroke(Stroke::new(1.0_f32, border())))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(title).font(egui::FontId::new(15.0, title_family())).color(fg()));
                ui.add_space(12.0);
                let r = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover()).0;
                ui.painter().rect_filled(r, CornerRadius::ZERO, border());
                ui.add_space(8.0);
                add(ui);
            });
        });
}
