//! Devis and factures: list on the left, the live A4 page in the middle (the "artboard"),
//! the properties inspector on the right.

use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as icon;
use uuid::Uuid;

use super::theme::*;
use super::{matches, options_bar, Action, App, Screen};
use super::pieces::{Pieces, Status};
use crate::attachments;
use crate::export::{self, MailKind};
use crate::fmt;
use crate::layout;
use crate::model::*;
use crate::pdf::Images;
use crate::store::{Kind, Store};

#[derive(Default)]
pub struct State {
    selected_devis: Option<Uuid>,
    selected_facture: Option<Uuid>,
    search: String,
    filter: usize,
    zoom: f32,
    product_search: String,
    open_items: HashSet<Uuid>,
    images: Option<(u64, Images)>,
    /// Piece shown on the artboard instead of the document (per document).
    view: Option<(Uuid, Uuid)>,
    editing_piece: Option<Attachment>,
    picker: Option<Picker>,
    picker_search: String,
    pending_save: Option<Attachment>,
    pub pieces: Pieces,
}

/// What choosing a devis in the picker does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// Create a new facture from it.
    NewFacture,
    /// Link this existing facture to it.
    Fill(Uuid),
}

/// Changes to pieces requested by the inspector, applied once it is done.
enum PieceOp {
    Add(Vec<PathBuf>),
    Trash(Uuid),
    Save(Attachment),
}

impl State {
    pub fn select(&mut self, kind: DocKind, id: Uuid) {
        match kind {
            DocKind::Devis => self.selected_devis = Some(id),
            DocKind::Facture => self.selected_facture = Some(id),
        }
    }
    fn selected(&self, kind: DocKind) -> Option<Uuid> {
        match kind {
            DocKind::Devis => self.selected_devis,
            DocKind::Facture => self.selected_facture,
        }
    }
    pub fn current(&self, screen: Screen) -> Option<Uuid> {
        match screen {
            Screen::Devis => self.selected_devis,
            Screen::Factures => self.selected_facture,
            _ => None,
        }
    }
    pub fn open_picker(&mut self, p: Picker) {
        self.picker = Some(p);
        self.picker_search.clear();
    }

    pub fn forget(&mut self, id: Uuid) {
        if self.selected_devis == Some(id) {
            self.selected_devis = None;
        }
        if self.selected_facture == Some(id) {
            self.selected_facture = None;
        }
    }
    fn images(&mut self, p: &Profile) -> &Images {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        p.signature_b64.as_ref().map(|s| (s.len(), s.get(..64).map(|x| x.to_string()))).hash(&mut h);
        p.logo_b64.as_ref().map(|s| (s.len(), s.get(..64).map(|x| x.to_string()))).hash(&mut h);
        let key = h.finish();
        if self.images.as_ref().map(|(k, _)| *k != key).unwrap_or(true) {
            self.images = Some((key, Images::from_profile(p)));
        }
        &self.images.as_ref().unwrap().1
    }
}

pub fn status_of(d: &Document) -> (&'static str, Color32) {
    match d.kind {
        DocKind::Devis => match d.status {
            DevisStatus::Brouillon => ("Brouillon", muted()),
            DevisStatus::Envoye => ("Envoyé", accent()),
            DevisStatus::Accepte => ("Accepté", green()),
            DevisStatus::Refuse => ("Refusé", red()),
        },
        DocKind::Facture => {
            if d.is_paid {
                ("Payée", green())
            } else if d.is_overdue(today()) {
                ("En retard", red())
            } else {
                ("À encaisser", orange())
            }
        }
    }
}

fn filters(kind: DocKind) -> &'static [&'static str] {
    match kind {
        DocKind::Devis => &["Tous", "Brouillons", "Envoyés", "Acceptés", "Refusés"],
        DocKind::Facture => &["Toutes", "À encaisser", "En retard", "Payées"],
    }
}

fn keep(d: &Document, kind: DocKind, filter: usize) -> bool {
    match (kind, filter) {
        (_, 0) => true,
        (DocKind::Devis, 1) => d.status == DevisStatus::Brouillon,
        (DocKind::Devis, 2) => d.status == DevisStatus::Envoye,
        (DocKind::Devis, 3) => d.status == DevisStatus::Accepte,
        (DocKind::Devis, 4) => d.status == DevisStatus::Refuse,
        (DocKind::Facture, 1) => !d.is_paid,
        (DocKind::Facture, 2) => d.is_overdue(today()),
        (DocKind::Facture, 3) => d.is_paid,
        _ => true,
    }
}

pub fn show(app: &mut App, ctx: &egui::Context, kind: DocKind) {
    let App { store, docs: st, tex, actions, .. } = app;
    let store = store.as_mut().unwrap();
    let mut ops: Vec<PieceOp> = vec![];
    if let Some(a) = st.pending_save.take() {
        ops.push(PieceOp::Save(a));
    }

    let mut list: Vec<&Document> = store
        .live_docs()
        .filter(|d| d.kind == kind)
        .filter(|d| keep(d, kind, st.filter))
        .filter(|d| {
            st.search.is_empty()
                || matches(&format!("{} {} {} {}", d.number(), store.client_name(d.client_id), d.reference, d.prestation), &st.search)
        })
        .collect();
    list.sort_by(|a, b| (b.year, b.seq).cmp(&(a.year, a.seq)));
    let ids: Vec<Uuid> = list.iter().map(|d| d.id).collect();

    let valid = st.selected(kind).filter(|id| store.doc(*id).map(|d| !d.deleted && d.kind == kind).unwrap_or(false));
    let sel = valid.or_else(|| ids.first().copied());
    if let Some(id) = sel {
        st.select(kind, id);
    }

    // Options bar.
    let title = if kind == DocKind::Devis { "Devis" } else { "Factures" };
    options_bar(ctx, title, |ui| {
        match kind {
            DocKind::Devis => {
                if primary(ui, format!("{}  Nouveau devis", icon::PLUS)).clicked() {
                    actions.push(Action::NewDocument(kind, None));
                }
            }
            DocKind::Facture => {
                let r = primary(ui, format!("{}  Nouvelle facture  {}", icon::PLUS, icon::CARET_DOWN));
                let popup = ui.make_persistent_id("new_facture_menu");
                if r.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup));
                }
                egui::popup::popup_below_widget(ui, popup, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.set_min_width(240.0);
                    if ui.button(format!("{}  À partir d’un devis…", icon::FILE_TEXT)).clicked() {
                        st.picker = Some(Picker::NewFacture);
                        st.picker_search.clear();
                    }
                    if ui.button(format!("{}  Facture vierge", icon::FILE_PLUS)).clicked() {
                        actions.push(Action::NewDocument(DocKind::Facture, None));
                    }
                });
            }
        }
        let Some(id) = sel else { return };
        let Some(d) = store.doc(id) else { return };
        ui.add_space(6.0);
        if ghost(ui, format!("{}  Exporter le PDF", icon::FILE_PDF)).on_hover_text("⌘E — enregistré aussi dans le dossier PDF sur Google Drive").clicked() {
            actions.push(Action::ExportPdf(id));
        }
        if ghost(ui, format!("{}  Envoyer", icon::PAPER_PLANE_TILT)).on_hover_text("Ouvre un message dans Mail avec le PDF en pièce jointe").clicked() {
            actions.push(Action::Email(id, MailKind::Send));
        }
        match kind {
            DocKind::Devis => {
                if ghost(ui, format!("{}  Créer la facture", icon::RECEIPT)).clicked() {
                    actions.push(Action::FactureFromDevis(id));
                }
            }
            DocKind::Facture => {
                if !d.is_paid {
                    if ghost(ui, format!("{}  Marquer payée", icon::CHECK_CIRCLE)).clicked() {
                        actions.push(Action::MarkPaid(id));
                    }
                    if d.is_overdue(today()) && ghost(ui, format!("{}  Relancer", icon::BELL)).clicked() {
                        actions.push(Action::Email(id, MailKind::Reminder));
                    }
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, icon::TRASH, "Supprimer").clicked() {
                actions.push(Action::AskDelete(
                    Kind::Document,
                    id,
                    match d.kind {
                        DocKind::Devis => format!("le devis {}", d.number()),
                        DocKind::Facture => format!("la facture {}", d.number()),
                    },
                ));
            }
            if icon_button(ui, icon::COPY, "Dupliquer").clicked() {
                actions.push(Action::DuplicateDoc(id));
            }
        });
    });

    // Left: list.
    egui::SidePanel::left("doc_list")
        .default_width(300.0)
        .width_range(240.0..=420.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, &format!("{} · {}", title, ids.len()));
            egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::MAGNIFYING_GLASS).color(faint()));
                    ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Rechercher…").desired_width(ui.available_width()));
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for (i, f) in filters(kind).iter().enumerate() {
                        if ui.selectable_label(st.filter == i, RichText::new(*f).size(11.0)).clicked() {
                            st.filter = i;
                        }
                    }
                });
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for d in &list {
                    if doc_row(ui, store, d, sel == Some(d.id)).clicked() {
                        st.select(kind, d.id);
                    }
                }
                if list.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(if kind == DocKind::Devis { "Aucun devis" } else { "Aucune facture" }).color(faint()));
                    });
                }
            });
        });

    let Some(id) = sel else {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas())).show(ctx, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(format!("{}\n\nCrée ton premier {} avec ⌘N", icon::FILE_TEXT, kind.label().to_lowercase())).size(15.0).color(faint()));
            });
        });
        return;
    };

    // Right: inspector.
    let mut doc = store.doc(id).cloned().unwrap();
    let mut changed = false;
    let mut new_client = false;
    egui::SidePanel::right("inspector")
        .default_width(410.0)
        .width_range(340.0..=560.0)
        .frame(egui::Frame::new().fill(panel()).inner_margin(Margin::ZERO))
        .show(ctx, |ui| {
            panel_header(ui, "Propriétés");
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                    changed |= inspector(ui, store, &mut doc, st, &mut new_client, actions, &mut ops);
                });
            });
        });
    if new_client {
        let cid = store.add_client(Client::default());
        doc.client_id = Some(cid);
        changed = true;
        actions.push(Action::OpenClient(cid));
    }
    if changed {
        if let Some(d) = store.doc_mut(id) {
            *d = doc.clone();
        }
        store.touch(Kind::Document, id);
    }

    // Files dropped on the window are attached to the document on screen.
    let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    if !dropped.is_empty() {
        ops.push(PieceOp::Add(dropped));
    }
    apply_ops(ops, store, st, id, actions);

    // Centre: the page, or one of the pieces.
    let pieces: Vec<Attachment> = attachments::for_doc(store, &doc).into_iter().map(|(a, _)| a.clone()).collect();
    if st.view.map(|(d, p)| d != id || !pieces.iter().any(|a| a.id == p)).unwrap_or(false) {
        st.view = None;
    }
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    egui::CentralPanel::default().frame(egui::Frame::new().fill(canvas())).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let tabs_w = (ui.available_width() - 230.0).max(120.0);
            egui::ScrollArea::horizontal().id_salt("doc_tabs").max_width(tabs_w).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let own = format!("{}  {} {}", icon::FILE_TEXT, doc.kind.label(), doc.number());
                    if ui.selectable_label(st.view.is_none(), RichText::new(own).size(11.5)).clicked() {
                        st.view = None;
                    }
                    for a in &pieces {
                        let mut t = a.display_title();
                        if t.chars().count() > 24 {
                            t = t.chars().take(23).collect::<String>() + "…";
                        }
                        let label = if a.supplier.trim().is_empty() { t } else { format!("{} · {t}", a.supplier.trim()) };
                        let sel = st.view.map(|(_, p)| p == a.id).unwrap_or(false);
                        if ui.selectable_label(sel, RichText::new(format!("{}  {label}", piece_icon(a))).size(11.5)).on_hover_text(a.kind.label()).clicked() {
                            st.view = Some((id, a.id));
                        }
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if ui.selectable_label(st.zoom <= 0.0, "Ajuster").clicked() {
                    st.zoom = 0.0;
                }
                if ui.selectable_label((st.zoom - 1.0).abs() < 0.01, "100 %").clicked() {
                    st.zoom = 1.0;
                }
                if icon_button(ui, icon::MAGNIFYING_GLASS_PLUS, "Zoom +").clicked() {
                    st.zoom = if st.zoom <= 0.0 { 1.2 } else { (st.zoom * 1.2).min(3.0) };
                }
                if icon_button(ui, icon::MAGNIFYING_GLASS_MINUS, "Zoom −").clicked() {
                    st.zoom = if st.zoom <= 0.0 { 0.8 } else { (st.zoom / 1.2).max(0.4) };
                }
            });
        });
        if hovering {
            let r = ui.available_rect_before_wrap().shrink(16.0);
            ui.painter().rect_filled(r, CornerRadius::same(10), accent().gamma_multiply(0.12));
            ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(2.0_f32, accent()), egui::StrokeKind::Inside);
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}  Dépose ici pour joindre au {} {}", icon::PAPERCLIP, doc.kind.label().to_lowercase(), doc.number()),
                egui::FontId::proportional(18.0),
                accent(),
            );
            return;
        }
        if let Some((_, pid)) = st.view {
            if let Some(a) = pieces.iter().find(|a| a.id == pid) {
                piece_view(ui, store, st, a);
                return;
            }
        }
        let profile = store.profile.clone();
        let zoom = st.zoom;
        let images = st.images(&profile);
        let ctxl = layout::Ctx {
            doc: &doc,
            client: store.client(doc.client_id),
            profile: &profile,
            source_devis_number: doc.source_devis_id.and_then(|i| store.doc(i)).map(|d| d.number()),
            signature_size: images.size(layout::Img::Signature),
            logo_size: images.size(layout::Img::Logo),
        };
        let pages = layout::pages(&ctxl);
        super::preview::pages_view(ui, &pages, images, tex, zoom);
    });

    if st.editing_piece.is_some() {
        piece_editor(ctx, store, st);
    }
    if st.picker.is_some() {
        devis_picker(ctx, store, st, actions);
    }
}

fn doc_row(ui: &mut egui::Ui, store: &Store, d: &Document, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, CornerRadius::ZERO, accent_dim());
        p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), CornerRadius::ZERO, accent());
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::ZERO, hover());
    }
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0_f32, border_soft()));
    let l = rect.left() + 12.0;
    let r = rect.right() - 12.0;
    p.text(egui::pos2(l, rect.top() + 9.0), egui::Align2::LEFT_TOP, format!("N° {}", d.number()), egui::FontId::proportional(12.5), fg());
    let total = d.totals(&store.profile.vat).ttc;
    p.text(egui::pos2(r, rect.top() + 9.0), egui::Align2::RIGHT_TOP, fmt::euro(total), egui::FontId::monospace(12.0), fg());
    let mut sub = store.client_name(d.client_id);
    let extra = if d.reference.trim().is_empty() { d.prestation.trim() } else { d.reference.trim() };
    if !extra.is_empty() {
        sub = format!("{sub} · {extra}");
    }
    let max_chars = ((rect.width() - 110.0) / 6.2) as usize;
    if sub.chars().count() > max_chars {
        sub = sub.chars().take(max_chars.saturating_sub(1)).collect::<String>() + "…";
    }
    p.text(egui::pos2(l, rect.top() + 29.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.0), muted());
    let (mut label, mut color) = status_of(d);
    if d.kind == DocKind::Devis && !store.factures_of(d.id).is_empty() {
        (label, color) = ("Facturé", green());
    }
    let n_pieces = store.attachments.iter().filter(|a| !a.deleted && a.doc_id == Some(d.id)).count();
    if n_pieces > 0 {
        p.text(
            egui::pos2(r - 96.0, rect.top() + 30.0),
            egui::Align2::RIGHT_TOP,
            format!("{} {n_pieces}", icon::PAPERCLIP),
            egui::FontId::proportional(10.5),
            faint(),
        );
    }
    let galley = p.layout_no_wrap(label.into(), egui::FontId::proportional(10.0), color);
    let pr = egui::Rect::from_min_size(egui::pos2(r - galley.size().x - 12.0, rect.top() + 28.0), galley.size() + Vec2::new(12.0, 4.0));
    p.rect_filled(pr, CornerRadius::same(8), color.gamma_multiply(0.16));
    p.galley(pr.min + Vec2::new(6.0, 2.0), galley, color);
    resp
}

fn presets() -> Vec<(&'static str, LineItem)> {
    let item = |title: &str, details: &[&str], note: &str| LineItem {
        title: title.into(),
        details: details.iter().map(|d| LineDetail { label: (*d).into(), amount: None, ..Default::default() }).collect(),
        note: note.into(),
        ..Default::default()
    };
    vec![
        ("Œuvre originale", item("Œuvre originale", &["Technique", "Dimensions"], "")),
        ("Main d’oeuvre", item("Main d’oeuvre", &["conception, plans techniques", "réalisation en atelier", "pose & démontage"], "")),
        ("Matériaux", item("Matériaux", &[""], "(montant assuré dans les délais de validité du devis fournisseur)")),
        ("Consommable", item("Consommable", &["Visserie & quincaillerie", "Peintures, enduits & vernis", "Outillage & consommables"], "(montant sujet à réajustements)")),
        ("Transport", item("Transport", &[], "(optionnel)")),
        ("Ligne libre", item("", &[], "")),
    ]
}

fn inspector(
    ui: &mut egui::Ui,
    store: &Store,
    d: &mut Document,
    st: &mut State,
    new_client: &mut bool,
    actions: &mut Vec<Action>,
    ops: &mut Vec<PieceOp>,
) -> bool {
    let mut ch = false;
    let vat = store.profile.vat.clone();

    // Number & status.
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} N°", d.kind.label())).size(18.0).font(egui::FontId::new(18.0, title_family())));
        ui.label(RichText::new(format!("{:03}", d.year.rem_euclid(1000))).size(18.0).color(muted()));
        let r = ui.add(egui::DragValue::new(&mut d.seq).range(1..=999).custom_formatter(|v, _| format!("{:03}", v as u32)));
        ch |= r.changed();
        r.on_hover_text("Numéro dans l’année. Les factures doivent se suivre sans trou.");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (l, c) = status_of(d);
            pill(ui, l, c);
        });
    });
    if store.duplicate_numbers().iter().any(|(k, n)| *k == d.kind && *n == d.number()) {
        ui.label(RichText::new(format!("{} Ce numéro existe deux fois (créé sur les deux Mac en même temps ?). Change-le ici.", icon::WARNING)).color(orange()).size(11.0));
    }
    ui.add_space(4.0);

    match d.kind {
        DocKind::Devis => {
            label(ui, "Statut");
            ui.horizontal(|ui| {
                for s in DevisStatus::ALL {
                    if ui.selectable_label(d.status == s, s.label()).clicked() {
                        d.status = s;
                        ch = true;
                    }
                }
            });
        }
        DocKind::Facture => {
            subtle_frame(ui, |ui| {
                ui.horizontal(|ui| {
                    if toggle(ui, &mut d.is_paid).changed() {
                        ch = true;
                        if d.is_paid && d.paid_date.is_none() {
                            d.paid_date = Some(today());
                        }
                    }
                    ui.label(if d.is_paid { RichText::new("Payée").color(green()).strong() } else { RichText::new("Pas encore payée").color(muted()) });
                });
                if d.is_paid {
                    ui.horizontal(|ui| {
                        label(ui, "Le");
                        let mut pd = d.paid_date.unwrap_or_else(today);
                        if date(ui, ("paid", d.id), &mut pd) {
                            d.paid_date = Some(pd);
                            ch = true;
                        }
                        egui::ComboBox::from_id_salt(("pm", d.id)).width(110.0).selected_text(d.payment_method.label()).show_ui(ui, |ui| {
                            for m in PaymentMethod::ALL {
                                ch |= ui.selectable_value(&mut d.payment_method, m, m.label()).changed();
                            }
                        });
                    });
                }
            });
        }
    }

    section(ui, "Client");
    let current = store.client(d.client_id).map(|c| c.display_name().to_string()).unwrap_or_else(|| "Choisir un client…".into());
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("client", d.id)).width(ui.available_width() - 34.0).selected_text(current).height(360.0).show_ui(ui, |ui| {
            if ui.button(format!("{}  Nouveau client…", icon::USER_PLUS)).clicked() {
                *new_client = true;
            }
            ui.separator();
            let mut cl: Vec<&Client> = store.live_clients().collect();
            cl.sort_by_key(|c| c.display_name().to_lowercase());
            for c in cl {
                if ui.selectable_label(d.client_id == Some(c.id), c.display_name()).clicked() {
                    d.client_id = Some(c.id);
                    ch = true;
                }
            }
        });
        if let Some(cid) = d.client_id {
            if icon_button(ui, icon::ARROW_SQUARE_OUT, "Ouvrir la fiche client").clicked() {
                actions.push(Action::OpenClient(cid));
            }
        }
    });

    match d.kind {
        DocKind::Facture => {
            section(ui, "Devis d’origine");
            match d.source_devis_id.and_then(|i| store.doc(i)) {
                Some(src) => {
                    ui.horizontal(|ui| {
                        if ui.link(format!("{}  Devis N° {} · {}", icon::FILE_TEXT, src.number(), fmt::euro(src.totals(&store.profile.vat).ttc))).clicked() {
                            actions.push(Action::OpenDoc(src.id));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Changer…").clicked() {
                                st.open_picker(Picker::Fill(d.id));
                            }
                        });
                    });
                }
                None => {
                    ui.horizontal(|ui| {
                        if ghost(ui, format!("{}  Reprendre un devis existant…", icon::FILE_TEXT)).on_hover_text("Relie cette facture à un devis et reprend son client, sa référence et ses articles s’ils sont vides").clicked() {
                            st.open_picker(Picker::Fill(d.id));
                        }
                    });
                }
            }
        }
        DocKind::Devis => {
            let fs = store.factures_of(d.id);
            section(ui, "Factures de ce devis");
            for f in &fs {
                let (l, c) = status_of(f);
                ui.horizontal(|ui| {
                    if ui.link(format!("{}  Facture N° {} · {}", icon::RECEIPT, f.number(), fmt::euro(f.totals(&store.profile.vat).ttc))).clicked() {
                        actions.push(Action::OpenDoc(f.id));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| pill(ui, l, c));
                });
            }
            let label = if fs.is_empty() { "Créer la facture de ce devis" } else { "Créer une autre facture (solde…)" };
            if ghost(ui, format!("{}  {label}", icon::RECEIPT)).clicked() {
                actions.push(Action::FactureFromDevis(d.id));
            }
        }
    }

    pieces_section(ui, store, d, st, ops, actions);

    section(ui, "Dates");
    egui::Grid::new(("dates", d.id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new(if d.kind == DocKind::Devis { "Date" } else { "Émise le" }).color(muted()));
        ui.horizontal(|ui| {
            if date(ui, ("date", d.id), &mut d.date) {
                ch = true;
                if d.kind == DocKind::Facture {
                    d.due_date = d.date + chrono::Duration::days(store.profile.payment_days);
                }
            }
            if ui.small_button("Aujourd’hui").clicked() {
                d.date = today();
                ch = true;
            }
        });
        ui.end_row();
        match d.kind {
            DocKind::Devis => {
                ui.label(RichText::new("Validité").color(muted()));
                ch |= ui.add(egui::DragValue::new(&mut d.validity_days).range(0..=365).suffix(" jours")).changed();
                ui.end_row();
            }
            DocKind::Facture => {
                ui.label(RichText::new("Échéance").color(muted()));
                ui.horizontal(|ui| {
                    ch |= date(ui, ("due", d.id), &mut d.due_date);
                    for days in [30, 45] {
                        if ui.small_button(format!("+{days} j")).clicked() {
                            d.due_date = d.date + chrono::Duration::days(days);
                            ch = true;
                        }
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Prestation").color(muted()));
                ch |= ui.add(egui::TextEdit::singleline(&mut d.service_period).hint_text("ex. du 5 au 9 octobre 2026")).changed();
                ui.end_row();
            }
        }
    });

    section(ui, "Objet");
    ch |= text_field(ui, "Référence", &mut d.reference);
    ch |= text_field(ui, "Prestation (en gras dans l’introduction)", &mut d.prestation);
    egui::CollapsingHeader::new(RichText::new("Texte d’introduction").color(muted()).size(11.5)).id_salt(("intro", d.id)).show(ui, |ui| {
        ch |= ui.add(egui::TextEdit::multiline(&mut d.intro).desired_rows(3).desired_width(ui.available_width())).changed();
    });

    section(ui, "Articles");
    ch |= items_editor(ui, d, store, st, &vat);

    ui.horizontal_wrapped(|ui| {
        ui.menu_button(format!("{}  Ajouter un produit", icon::PACKAGE), |ui| {
            ui.set_min_width(300.0);
            ui.add(egui::TextEdit::singleline(&mut st.product_search).hint_text("Rechercher un produit…"));
            ui.separator();
            let mut prods: Vec<&Product> = store.live_products().filter(|p| st.product_search.is_empty() || matches(&format!("{} {}", p.name, p.category), &st.product_search)).collect();
            prods.sort_by_key(|p| p.display_name().to_lowercase());
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for p in prods {
                    let resp = ui.add(egui::Button::new(format!("{}   {}", p.display_name(), fmt::euro(p.price_ht))).frame(false));
                    if resp.clicked() {
                        let line = p.to_line(&vat);
                        st.open_items.insert(line.id);
                        d.items.push(line);
                        if d.prestation.trim().is_empty() {
                            d.prestation = p.name.clone();
                        }
                        ch = true;
                        ui.close_menu();
                    }
                }
            });
            if store.live_products().next().is_none() {
                ui.label(RichText::new("Pas encore de produit : crée-en un dans l’Atelier des prix.").color(faint()));
            }
        });
        ui.menu_button(format!("{}  Ajouter un bloc", icon::PLUS), |ui| {
            for (name, item) in presets() {
                if ui.button(name).clicked() {
                    let mut it = item.clone();
                    it.id = Uuid::new_v4();
                    it.vat_rate = if name == "Œuvre originale" { vat.rate_works } else { vat.rate_services };
                    st.open_items.insert(it.id);
                    d.items.push(it);
                    ch = true;
                    ui.close_menu();
                }
            }
        });
    });

    section(ui, "Acompte");
    match d.kind {
        DocKind::Devis => {
            ui.horizontal(|ui| {
                ch |= percent(ui, &mut d.deposit_percent).changed();
                ui.label(RichText::new(format!("soit {}", fmt::euro(d.deposit_amount(&vat)))).color(muted()));
            });
        }
        DocKind::Facture => {
            egui::Grid::new(("dep", d.id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new("Déjà versé").color(muted()));
                ch |= money(ui, &mut d.deposit_paid).changed();
                ui.end_row();
                if d.deposit_paid > 0.0 {
                    ui.label(RichText::new("Reçu le").color(muted()));
                    let mut dd = d.deposit_date.unwrap_or(d.date);
                    if date(ui, ("depdate", d.id), &mut dd) {
                        d.deposit_date = Some(dd);
                        ch = true;
                    }
                    ui.end_row();
                }
            });
            ui.label(RichText::new("L’acompte compte dans les recettes à la date où il a été reçu, sauf s’il a fait l’objet de sa propre facture.").size(10.5).color(faint()));
        }
    }

    section(ui, "Totaux");
    let t = d.totals(&vat);
    subtle_frame(ui, |ui| {
        egui::Grid::new(("tot", d.id)).num_columns(2).spacing([20.0, 4.0]).show(ui, |ui| {
            if vat.subject_to_vat {
                ui.label(RichText::new("Total HT").color(muted()));
                ui.label(money_text(t.ht));
                ui.end_row();
                for (r, _, a) in &t.vat_lines {
                    ui.label(RichText::new(format!("TVA {}", fmt::percent(*r))).color(muted()));
                    ui.label(money_text(*a));
                    ui.end_row();
                }
            }
            ui.label(RichText::new(if vat.subject_to_vat { "Total TTC" } else { "Total" }).color(muted()));
            ui.label(RichText::new(fmt::euro(t.ttc)).strong().color(fg()));
            ui.end_row();
            if d.kind == DocKind::Facture && d.deposit_paid > 0.0 {
                ui.label(RichText::new("Reste à payer").color(muted()));
                ui.label(RichText::new(fmt::euro(d.amount_due(&vat))).strong().color(brass()));
                ui.end_row();
            }
        });
    });

    section(ui, "Notes internes (jamais imprimées)");
    ch |= ui.add(egui::TextEdit::multiline(&mut d.internal_notes).desired_rows(2).desired_width(ui.available_width())).changed();
    ui.add_space(20.0);
    ch
}

fn items_editor(ui: &mut egui::Ui, d: &mut Document, store: &Store, st: &mut State, vat: &VatSettings) -> bool {
    let mut ch = false;
    let mut remove = None;
    let mut swap = None;
    let mut duplicate = None;
    let n = d.items.len();
    for i in 0..n {
        let it = &mut d.items[i];
        let open = st.open_items.contains(&it.id);
        egui::Frame::new()
            .fill(panel_alt())
            .stroke(Stroke::new(1.0_f32, if open { open_border() } else { border_soft() }))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let caret = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
                    if ui.add(egui::Button::new(RichText::new(caret).color(muted())).frame(false)).clicked() {
                        if open {
                            st.open_items.remove(&it.id);
                        } else {
                            st.open_items.insert(it.id);
                        }
                    }
                    let title = if it.title.trim().is_empty() { "Article sans titre" } else { it.title.trim() };
                    let resp = ui.add(egui::Label::new(RichText::new(title).strong()).sense(Sense::click()).truncate());
                    if resp.clicked() {
                        if open {
                            st.open_items.remove(&it.id);
                        } else {
                            st.open_items.insert(it.id);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(fmt::euro(it.price())).monospace().color(fg()));
                        if it.product_id.is_some() {
                            ui.label(RichText::new(icon::PACKAGE).color(brass())).on_hover_text("Créé depuis un produit — tout reste modifiable");
                        }
                    });
                });
                if !open {
                    return;
                }
                ui.add_space(4.0);
                ch |= ui.add(egui::TextEdit::singleline(&mut it.title).hint_text("Titre de l’article").desired_width(ui.available_width())).changed();
                ui.horizontal(|ui| {
                    if it.is_computed() {
                        ui.label(RichText::new(format!("Prix unitaire {}", fmt::euro(it.unit_price()))).color(muted()).size(11.0))
                            .on_hover_text("Somme des montants des détails");
                    } else {
                        ui.label(RichText::new("Prix").color(muted()));
                        ch |= money(ui, &mut it.manual_price).changed();
                    }
                    ui.label(RichText::new("Qté").color(muted()));
                    ch |= ui.add(egui::DragValue::new(&mut it.quantity).speed(0.1).range(0.0..=10_000.0).max_decimals(2)).changed();
                    if vat.subject_to_vat {
                        egui::ComboBox::from_id_salt(("vat", it.id)).width(70.0).selected_text(fmt::percent(it.vat_rate)).show_ui(ui, |ui| {
                            for r in [vat.rate_works, 10.0, vat.rate_services, 0.0] {
                                ch |= ui.selectable_value(&mut it.vat_rate, r, fmt::percent(r)).changed();
                            }
                        });
                    }
                });
                // Details.
                let mut remove_detail = None;
                for (j, det) in it.details.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ch |= ui.add(egui::TextEdit::singleline(&mut det.label).hint_text("détail").desired_width(ui.available_width() - 120.0)).changed();
                        let mut has = det.amount.is_some();
                        let mut v = det.amount.unwrap_or(0.0);
                        if has {
                            if money(ui, &mut v).changed() {
                                det.amount = Some(v);
                                ch = true;
                            }
                        }
                        if ui.add(egui::Button::new(RichText::new(if has { "€" } else { "+€" }).size(10.5).color(muted())).frame(false)).on_hover_text(if has { "Retirer le montant" } else { "Ajouter un montant à ce détail" }).clicked() {
                            has = !has;
                            det.amount = if has { Some(0.0) } else { None };
                            ch = true;
                        }
                        if ui.add(egui::Button::new(RichText::new(icon::X).color(faint())).frame(false)).clicked() {
                            remove_detail = Some(j);
                        }
                    });
                }
                if let Some(j) = remove_detail {
                    it.details.remove(j);
                    ch = true;
                }
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    if ui.small_button(format!("{} détail", icon::PLUS)).clicked() {
                        it.details.push(LineDetail::default());
                        ch = true;
                    }
                });
                ch |= ui.add(egui::TextEdit::singleline(&mut it.note).hint_text("Remarque en italique (facultatif)").desired_width(ui.available_width())).changed();
                ui.horizontal(|ui| {
                    if let Some(pid) = it.product_id {
                        if let Some(p) = store.products.iter().find(|p| p.id == pid && !p.deleted) {
                            if ui.small_button(format!("{} Recharger le prix du produit ({})", icon::ARROWS_CLOCKWISE, fmt::euro(p.price_ht))).clicked() {
                                it.manual_price = p.price_ht;
                                it.details.iter_mut().for_each(|d| d.amount = None);
                                ch = true;
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, icon::TRASH, "Retirer l’article").clicked() {
                            remove = Some(i);
                        }
                        if icon_button(ui, icon::COPY, "Dupliquer").clicked() {
                            duplicate = Some(i);
                        }
                        if i + 1 < n && icon_button(ui, icon::ARROW_DOWN, "Descendre").clicked() {
                            swap = Some((i, i + 1));
                        }
                        if i > 0 && icon_button(ui, icon::ARROW_UP, "Monter").clicked() {
                            swap = Some((i, i - 1));
                        }
                    });
                });
            });
        ui.add_space(4.0);
    }
    if let Some(i) = remove {
        d.items.remove(i);
        ch = true;
    }
    if let Some((a, b)) = swap {
        d.items.swap(a, b);
        ch = true;
    }
    if let Some(i) = duplicate {
        let mut it = d.items[i].clone();
        it.id = Uuid::new_v4();
        d.items.insert(i + 1, it);
        ch = true;
    }
    if d.items.is_empty() {
        ui.label(RichText::new("Aucun article. Ajoute un produit ou un bloc ci-dessous.").color(faint()));
    }
    ch
}

// MARK: - Pièces externes

fn piece_icon(a: &Attachment) -> &'static str {
    match a.ext().as_str() {
        "pdf" => icon::FILE_PDF,
        "png" | "jpg" | "jpeg" | "heic" | "webp" | "gif" | "tif" | "tiff" => icon::IMAGE,
        _ => icon::FILE,
    }
}

fn apply_ops(ops: Vec<PieceOp>, store: &mut Store, st: &mut State, doc_id: Uuid, actions: &mut Vec<Action>) {
    for op in ops {
        match op {
            PieceOp::Add(paths) => {
                let mut last = None;
                let mut added = 0;
                for p in paths {
                    match attachments::attach(store, &p, Some(doc_id)) {
                        Ok(attachments::Attached::Added(id)) => {
                            added += 1;
                            last = Some(id);
                        }
                        Ok(attachments::Attached::AlreadyThere(id)) => {
                            last = Some(id);
                            actions.push(Action::Toast("Ce fichier est déjà joint à ce document".into(), false));
                        }
                        Err(e) => actions.push(Action::Toast(e, true)),
                    }
                }
                if let Some(id) = last {
                    st.view = Some((doc_id, id));
                    if added == 1 {
                        // Ask for the supplier and the amount right away.
                        st.editing_piece = store.attachments.iter().find(|a| a.id == id).cloned();
                    }
                }
                if added > 1 {
                    actions.push(Action::Toast(format!("{added} pièces jointes"), false));
                }
            }
            PieceOp::Trash(id) => {
                match attachments::trash(store, id) {
                    Ok(()) => actions.push(Action::Toast("Pièce mise dans « Pièces externes/_Corbeille »".into(), false)),
                    Err(e) => actions.push(Action::Toast(e, true)),
                }
                st.pieces.refresh(id);
            }
            PieceOp::Save(a) => {
                let id = a.id;
                if let Some(x) = store.attachments.iter_mut().find(|x| x.id == id) {
                    *x = a;
                }
                store.touch(Kind::Attachment, id);
            }
        }
    }
}

fn pick_files() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Joindre des pièces (devis ou factures de prestataires)")
        .add_filter("PDF et images", &attachments::EXTENSIONS)
        .add_filter("Tous les fichiers", &["*"])
        .pick_files()
        .unwrap_or_default()
}

fn pieces_section(ui: &mut egui::Ui, store: &Store, d: &Document, st: &mut State, ops: &mut Vec<PieceOp>, actions: &mut Vec<Action>) {
    section(ui, "Pièces externes (prestataires)");
    let pieces = attachments::for_doc(store, d);
    if pieces.is_empty() {
        ui.label(RichText::new("Devis ou factures de tes fournisseurs pour ce travail. Ils restent internes : rien n’apparaît sur le PDF.").size(10.5).color(faint()));
    }
    let src_number = d.source_devis_id.and_then(|i| store.doc(i)).map(|x| x.number());
    for (a, inherited) in &pieces {
        let status = st.pieces.status(&store.dir, a);
        let selected = st.view.map(|(_, p)| p == a.id).unwrap_or(false);
        egui::Frame::new()
            .fill(if selected { accent_dim() } else { panel_alt() })
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::Label::new(RichText::new(piece_icon(a)).size(16.0).color(muted())).sense(Sense::click()));
                    let resp = ui
                        .vertical(|ui| {
                            let mut t = a.display_title();
                            if t.chars().count() > 34 {
                                t = t.chars().take(33).collect::<String>() + "…";
                            }
                            let r1 = ui.add(egui::Label::new(RichText::new(t).strong()).sense(Sense::click()));
                            let mut sub = vec![if a.supplier.trim().is_empty() { "fournisseur ?".to_string() } else { a.supplier.trim().to_string() }];
                            sub.push(a.kind.label().to_lowercase());
                            if let Some(v) = a.amount_ht {
                                sub.push(format!("{} HT", fmt::euro(v)));
                            }
                            ui.label(RichText::new(sub.join(" · ")).size(10.5).color(muted()));
                            if *inherited {
                                // Managed on the devis: deleting it from here would also remove it there.
                                if ui.link(RichText::new(format!("du devis N° {} — modifier sur le devis", src_number.clone().unwrap_or_default())).size(10.0)).clicked() {
                                    if let Some(src) = d.source_devis_id {
                                        actions.push(Action::OpenDoc(src));
                                    }
                                }
                            }
                            match &status {
                                Status::Missing => {
                                    ui.label(RichText::new(format!("{} en cours de synchronisation Google Drive…", icon::CLOUD_ARROW_DOWN)).size(10.0).color(orange()));
                                }
                                Status::Error(e) => {
                                    ui.label(RichText::new(e).size(10.0).color(red()));
                                }
                                _ => {}
                            }
                            r1
                        })
                        .inner;
                    if r.clicked() || resp.clicked() {
                        st.view = Some((d.id, a.id));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if !*inherited {
                            if icon_button(ui, icon::TRASH, "Supprimer (le fichier va dans la corbeille des pièces)").clicked() {
                                ops.push(PieceOp::Trash(a.id));
                            }
                            if icon_button(ui, icon::PENCIL_SIMPLE, "Fournisseur, montant, type…").clicked() {
                                st.editing_piece = Some((*a).clone());
                            }
                        }
                        let path = match &status {
                            Status::Ready { path, .. } | Status::NoPreview { path } => Some(path.clone()),
                            _ => None,
                        };
                        if let Some(p) = path {
                            if icon_button(ui, icon::FOLDER_OPEN, "Afficher dans le Finder").clicked() {
                                export::reveal(&p);
                            }
                            if icon_button(ui, icon::ARROW_SQUARE_OUT, "Ouvrir dans Aperçu").clicked() {
                                export::open(&p);
                            }
                        }
                    });
                });
            });
        ui.add_space(4.0);
    }
    ui.horizontal(|ui| {
        if ghost(ui, format!("{}  Joindre une pièce…", icon::PAPERCLIP)).clicked() {
            let files = pick_files();
            if !files.is_empty() {
                ops.push(PieceOp::Add(files));
            }
        }
        ui.label(RichText::new("ou glisse les fichiers sur la fenêtre").size(10.5).color(faint()));
    });
    if let Some(cost) = attachments::supplier_cost(&pieces) {
        let ht = d.totals(&store.profile.vat).ht;
        subtle_frame(ui, |ui| {
            egui::Grid::new(("cost", d.id)).num_columns(2).spacing([20.0, 4.0]).show(ui, |ui| {
                ui.label(RichText::new("Coût prestataires (HT)").color(muted()));
                ui.label(money_text(cost));
                ui.end_row();
                ui.label(RichText::new("Ce qu’il te reste (HT)").strong());
                ui.label(RichText::new(fmt::euro(ht - cost)).strong().color(amount_color(ht - cost)));
                ui.end_row();
            });
            ui.label(RichText::new("Factures fournisseurs si présentes, sinon leurs devis. Usage interne uniquement.").size(10.0).color(faint()));
        });
    }
}

/// A supplier's piece on the artboard: its pages, or how to open it.
fn piece_view(ui: &mut egui::Ui, store: &Store, st: &mut State, a: &Attachment) {
    let status = st.pieces.status(&store.dir, a);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(10.0);
        let who = if a.supplier.trim().is_empty() { "Fournisseur non renseigné".to_string() } else { a.supplier.trim().to_string() };
        ui.label(RichText::new(format!("{} · {}", who, a.kind.label())).color(muted()));
        if let Some(v) = a.amount_ht {
            ui.label(RichText::new(format!("{} HT", fmt::euro(v))).strong());
        }
        ui.label(RichText::new(format!("ajoutée le {}", fmt::date(a.date))).color(faint()));
        if let Status::Ready { path, .. } | Status::NoPreview { path } = &status {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if ui.small_button(format!("{} Afficher dans le Finder", icon::FOLDER_OPEN)).clicked() {
                    export::reveal(path);
                }
                if ui.small_button(format!("{} Ouvrir dans Aperçu", icon::ARROW_SQUARE_OUT)).clicked() {
                    export::open(path);
                }
            });
        }
    });
    let center_msg = |ui: &mut egui::Ui, ic: &str, text: &str| {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(format!("{ic}\n\n{text}")).size(14.0).color(faint()));
        });
    };
    match status {
        Status::Pending => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            center_msg(ui, icon::HOURGLASS, "Préparation de l’aperçu…");
        }
        Status::Missing => {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            center_msg(ui, icon::CLOUD_ARROW_DOWN, "Le fichier arrive depuis Google Drive.\nL’aperçu s’affichera dès qu’il sera téléchargé sur ce Mac.");
        }
        Status::Error(e) => center_msg(ui, icon::WARNING, &e),
        Status::NoPreview { .. } => center_msg(ui, icon::FILE, "Pas d’aperçu pour ce type de fichier.\nUtilise « Ouvrir dans Aperçu » ci-dessus."),
        Status::Ready { pages, .. } => {
            let zoom = st.zoom;
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let avail = ui.available_width();
                ui.add_space(20.0);
                for (i, png) in pages.iter().enumerate() {
                    let Some((tid, [w, h])) = st.pieces.texture(ui.ctx(), a.id, i, png) else { continue };
                    // Same scale as the document preview: "Ajuster" fits the width, 100 % = A4 at 595 pt.
                    let scale = if zoom <= 0.0 { ((avail - 80.0) / w as f32).max(0.05) } else { zoom * 595.0 / w as f32 };
                    let size = Vec2::new(w as f32 * scale, h as f32 * scale);
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        for k in 1..=6 {
                            ui.painter().rect_filled(rect.expand(k as f32).translate(Vec2::new(0.0, 2.0)), CornerRadius::same(2), Color32::from_black_alpha((24 - k * 3) as u8));
                        }
                        ui.painter().image(tid, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    });
                    ui.add_space(24.0);
                }
            });
        }
    }
}

fn piece_editor(ctx: &egui::Context, store: &Store, st: &mut State) {
    let Some(a) = st.editing_piece.as_mut() else { return };
    let mut save = false;
    let mut close = false;
    let suppliers = attachments::suppliers(store);
    egui::Modal::new(egui::Id::new("piece_editor")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new(format!("{}  Pièce externe", icon::PAPERCLIP)).size(16.0).strong());
        ui.label(RichText::new(&a.original_name).color(faint()));
        ui.add_space(6.0);
        label(ui, "Fournisseur / prestataire");
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut a.supplier).hint_text("Bois & Co, Fonderie Martin…").desired_width(ui.available_width() - 34.0));
            if a.supplier.is_empty() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            if !suppliers.is_empty() {
                ui.menu_button(icon::CARET_DOWN, |ui| {
                    for sname in &suppliers {
                        if ui.button(sname).clicked() {
                            a.supplier = sname.clone();
                            ui.close_menu();
                        }
                    }
                });
            }
        });
        text_field(ui, "Intitulé", &mut a.title);
        label(ui, "Type");
        ui.horizontal(|ui| {
            for k in PieceKind::ALL {
                if ui.selectable_label(a.kind == k, k.label()).clicked() {
                    a.kind = k;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                label(ui, "Montant HT (facultatif)");
                ui.horizontal(|ui| {
                    let mut has = a.amount_ht.is_some();
                    if ui.checkbox(&mut has, "").changed() {
                        a.amount_ht = if has { Some(0.0) } else { None };
                    }
                    if let Some(v) = a.amount_ht.as_mut() {
                        money(ui, v);
                    }
                });
            });
            ui.add_space(20.0);
            ui.vertical(|ui| {
                label(ui, "Date du document");
                date(ui, ("piece-date", a.id), &mut a.date);
            });
        });
        text_area(ui, "Notes", &mut a.notes, 2);
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{} Rangé dans {}", icon::FOLDER_OPEN, std::path::Path::new(&a.rel_path).parent().map(|p| p.display().to_string()).unwrap_or_default())).size(10.5).color(faint()));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if primary(ui, "Enregistrer").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command) {
                save = true;
            }
            if ghost(ui, "Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        });
    });
    if save {
        // Saved through the regular path (touch + sync) by the next frame's ops.
        let a = st.editing_piece.take().unwrap();
        st.pending_save = Some(a);
    } else if close {
        st.editing_piece = None;
    }
}

/// Choose a devis: to create a facture from it, or to link an existing facture to it.
fn devis_picker(ctx: &egui::Context, store: &Store, st: &mut State, actions: &mut Vec<Action>) {
    let Some(mode) = st.picker else { return };
    let mut close = false;
    let vat = store.profile.vat.clone();
    egui::Modal::new(egui::Id::new("devis_picker")).show(ctx, |ui| {
        ui.set_width(620.0);
        ui.label(
            RichText::new(match mode {
                Picker::NewFacture => format!("{}  Nouvelle facture à partir d’un devis", icon::RECEIPT),
                Picker::Fill(_) => format!("{}  Relier cette facture à un devis", icon::LINK),
            })
            .size(16.0)
            .strong(),
        );
        ui.label(
            RichText::new(match mode {
                Picker::NewFacture => "Client, référence, prestation, articles et pièces externes sont repris. L’acompte du devis est déduit. Le devis n’est pas modifié.",
                Picker::Fill(_) => "La facture garde ce qu’elle contient déjà ; ce qui est vide (client, référence, articles) est repris du devis.",
            })
            .color(muted()),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::MAGNIFYING_GLASS).color(faint()));
            let r = ui.add(egui::TextEdit::singleline(&mut st.picker_search).hint_text("N°, client, référence…").desired_width(ui.available_width()));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
        });
        ui.add_space(4.0);
        let mut list: Vec<&Document> = store
            .live_docs()
            .filter(|d| d.kind == DocKind::Devis)
            .filter(|d| st.picker_search.is_empty() || matches(&format!("{} {} {} {}", d.number(), store.client_name(d.client_id), d.reference, d.prestation), &st.picker_search))
            .collect();
        list.sort_by(|a, b| (b.year, b.seq).cmp(&(a.year, a.seq)));
        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            for d in list {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(5), hover_strong());
                }
                let p = ui.painter();
                p.text(rect.left_top() + Vec2::new(10.0, 6.0), egui::Align2::LEFT_TOP, format!("Devis N° {} · {}", d.number(), store.client_name(d.client_id)), egui::FontId::proportional(13.0), fg());
                let mut sub = format!("{} · {}", fmt::date(d.date), if d.reference.trim().is_empty() { d.prestation.trim() } else { d.reference.trim() });
                if sub.chars().count() > 70 {
                    sub = sub.chars().take(69).collect::<String>() + "…";
                }
                p.text(rect.left_top() + Vec2::new(10.0, 24.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.0), muted());
                p.text(rect.right_top() + Vec2::new(-10.0, 6.0), egui::Align2::RIGHT_TOP, fmt::euro(d.totals(&vat).ttc), egui::FontId::monospace(12.5), fg());
                let n = store.factures_of(d.id).len();
                let (l, c) = if n > 0 { (format!("déjà facturé ({n})"), green()) } else { let (l, c) = status_of(d); (l.to_string(), c) };
                p.text(rect.right_top() + Vec2::new(-10.0, 25.0), egui::Align2::RIGHT_TOP, l, egui::FontId::proportional(10.5), c);
                if resp.clicked() {
                    actions.push(match mode {
                        Picker::NewFacture => Action::FactureFromDevis(d.id),
                        Picker::Fill(fid) => Action::FillFactureFromDevis(fid, d.id),
                    });
                    close = true;
                }
            }
        });
        ui.add_space(8.0);
        if ghost(ui, "Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
    });
    if close {
        st.picker = None;
    }
}
