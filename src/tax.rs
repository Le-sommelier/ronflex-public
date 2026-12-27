//! Yearly figures for the artiste-auteur declarations: receipts, micro-BNC, URSSAF
//! contributions, RAAP, income tax and TVA threshold, plus the step-by-step checklist.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use crate::model::{DeclarationYear, DocKind, Document, PaymentMethod, TaxSettings, VatSettings};

/// One line of the livre des recettes.
#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    pub date: NaiveDate,
    pub doc_id: Option<Uuid>,
    pub number: String,
    pub client: String,
    pub label: String,
    pub amount: f64,
    pub method: String,
}

/// Money actually cashed during `year`: paid invoices (minus the deposit already
/// received), deposits on their own date, plus receipts entered by hand.
pub fn receipts(
    docs: &[&Document],
    year: i32,
    vat: &VatSettings,
    client_name: &dyn Fn(Option<Uuid>) -> String,
    extra: Option<&DeclarationYear>,
) -> Vec<Receipt> {
    let mut out = vec![];
    let invoices: Vec<&&Document> = docs.iter().filter(|d| d.kind == DocKind::Facture && !d.deleted).collect();
    for d in &invoices {
        let total = d.totals(vat).ttc;
        let label = if d.prestation.trim().is_empty() { d.reference.clone() } else { d.prestation.clone() };
        // The deposit is its own receipt unless an earlier invoice from the same devis
        // (an "acompte" invoice) already accounts for it.
        let deposit_invoiced = d.source_devis_id.is_some()
            && invoices.iter().any(|o| {
                o.id != d.id && o.source_devis_id == d.source_devis_id && (o.date, o.seq) < (d.date, d.seq)
            });
        if d.deposit_paid > 0.0 && !deposit_invoiced {
            let date = d.deposit_date.unwrap_or(d.date);
            if date.year() == year {
                out.push(Receipt {
                    date,
                    doc_id: Some(d.id),
                    number: d.number(),
                    client: client_name(d.client_id),
                    label: format!("Acompte — {label}"),
                    amount: d.deposit_paid.min(total),
                    method: d.payment_method.label().into(),
                });
            }
        }
        if d.is_paid {
            let date = d.paid_date.unwrap_or(d.date);
            if date.year() == year {
                out.push(Receipt {
                    date,
                    doc_id: Some(d.id),
                    number: d.number(),
                    client: client_name(d.client_id),
                    label,
                    amount: (total - d.deposit_paid).max(0.0),
                    method: d.payment_method.label().into(),
                });
            }
        }
    }
    if let Some(e) = extra {
        for p in &e.extra_receipts {
            if p.date.year() == year {
                out.push(Receipt {
                    date: p.date,
                    doc_id: None,
                    number: "—".into(),
                    client: String::new(),
                    label: p.label.clone(),
                    amount: p.amount,
                    method: PaymentMethod::Autre.label().into(),
                });
            }
        }
    }
    out.retain(|r| r.amount.abs() > 1e-9);
    out.sort_by(|a, b| a.date.cmp(&b.date).then(a.number.cmp(&b.number)));
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contribution {
    pub label: &'static str,
    pub base: f64,
    pub rate: f64,
    pub amount: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct YearEstimate {
    pub receipts: f64,
    /// Receipts minus the 34 % micro-BNC allowance (what the tax office taxes).
    pub bnc: f64,
    /// BNC + 15 %: what URSSAF computes the contributions on.
    pub social_base: f64,
    pub contributions: Vec<Contribution>,
    pub urssaf_total: f64,
    pub raap_due: bool,
    pub raap: f64,
    pub raap_reduced: f64,
    pub income_tax: f64,
    pub over_micro_threshold: bool,
}

impl YearEstimate {
    /// What he should keep aside for this income year.
    pub fn to_set_aside(&self) -> f64 {
        self.urssaf_total + if self.raap_due { self.raap } else { 0.0 } + self.income_tax
    }
}

pub fn estimate(receipts: f64, t: &TaxSettings) -> YearEstimate {
    let allowance = (receipts * t.micro_bnc_allowance / 100.0).max(t.micro_bnc_allowance_min.min(receipts));
    let bnc = (receipts - allowance).max(0.0);
    let base = bnc * (1.0 + t.social_base_markup / 100.0);
    let capped = base.min(t.pass);
    let rows: [(&'static str, f64, f64); 5] = [
        ("Vieillesse plafonnée", capped, t.vieillesse_plafonnee),
        ("Vieillesse déplafonnée", base, t.vieillesse_deplafonnee),
        ("CSG", base, t.csg),
        ("CRDS", base, t.crds),
        ("Formation professionnelle (CFP)", base, t.cfp),
    ];
    let contributions: Vec<Contribution> = rows
        .iter()
        .map(|(label, b, r)| Contribution { label, base: *b, rate: *r, amount: b * r / 100.0 })
        .collect();
    let urssaf_total = contributions.iter().map(|c| c.amount).sum();
    let raap_due = t.raap_enabled || base >= t.raap_affiliation_threshold;
    YearEstimate {
        receipts,
        bnc,
        social_base: base,
        contributions,
        urssaf_total,
        raap_due,
        raap: base * t.raap_rate / 100.0,
        raap_reduced: if base <= t.raap_reduced_ceiling { base * t.raap_reduced_rate / 100.0 } else { base * t.raap_rate / 100.0 },
        income_tax: bnc * t.income_tax_rate / 100.0,
        over_micro_threshold: receipts > t.micro_bnc_threshold,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VatState {
    Franchise,
    /// Above the base threshold: TVA from 1st January next year.
    AboveBase,
    /// Above the higher threshold: TVA due from the day it was crossed.
    AboveMax,
    Subject,
}

pub fn vat_state(receipts: f64, v: &VatSettings) -> VatState {
    if v.subject_to_vat {
        VatState::Subject
    } else if receipts > v.works_threshold_max {
        VatState::AboveMax
    } else if receipts > v.works_threshold {
        VatState::AboveBase
    } else {
        VatState::Franchise
    }
}

/// One step of the declaration helper.
pub struct Step {
    pub key: &'static str,
    pub when: String,
    pub title: String,
    pub body: String,
    /// Figure to type in, with what to type it into.
    pub figure: Option<(String, f64)>,
    pub link: Option<&'static str>,
}

/// The yearly to-do for income year `year` (declared in `year + 1`).
pub fn steps(year: i32, est: &YearEstimate, v: &VatSettings) -> Vec<Step> {
    let next = year + 1;
    let mut s = vec![
        Step {
            key: "urssaf",
            when: format!("Avril → juin {next}"),
            title: format!("Déclarer ses revenus {year} à l’URSSAF artistes-auteurs"),
            body: format!(
                "Sur artistes-auteurs.urssaf.fr → « Déclarer mes revenus ». Choisir les revenus en BNC, régime micro-BNC (« déclaratif spécial »), et saisir le montant des recettes {year}. L’URSSAF applique elle-même l’abattement de 34 % puis la majoration de 15 % : ne pas les déduire à la main. En 2026 la fenêtre était du 27 avril au 19 juin."
            ),
            figure: Some(("Recettes BNC (micro) à déclarer".into(), est.receipts)),
            link: Some("https://artistes-auteurs.urssaf.fr"),
        },
        Step {
            key: "impots",
            when: format!("Avril → juin {next}"),
            title: format!("Déclarer ses revenus {year} aux impôts"),
            body: "Sur impots.gouv.fr, à l’étape 2 cocher « Revenus non commerciaux professionnels » pour ouvrir la 2042-C-PRO. Dans la rubrique « Régime déclaratif spécial ou micro BNC », mettre les recettes brutes en case 5HQ (5IQ si c’est le 2e déclarant). L’abattement de 34 % est appliqué automatiquement. Ne rien mettre en 5HY.".into(),
            figure: Some(("Case 5HQ — recettes brutes".into(), est.receipts)),
            link: Some("https://www.impots.gouv.fr"),
        },
        Step {
            key: "csg",
            when: format!("Avril → juin {next}"),
            title: "Déduire la CSG déductible (déclaration de revenus)".into(),
            body: "En micro-BNC, la CSG n’est pas déductible ligne par ligne : rien à faire. Si un jour il passe au régime de la déclaration contrôlée (2035), les cotisations sociales deviennent déductibles.".into(),
            figure: None,
            link: None,
        },
        Step {
            key: "echeancier",
            when: format!("À partir de fin juin {next}"),
            title: "Vérifier l’échéancier URSSAF".into(),
            body: format!(
                "Après la déclaration, l’URSSAF envoie l’échéancier : régularisation de {year} et cotisations provisionnelles. Les appels sont trimestriels (vers le 15 janvier, avril, juillet et octobre). Il est possible de demander une modulation si les revenus baissent. Montant estimé pour {year} ci-contre."
            ),
            figure: Some(("Cotisations URSSAF estimées".into(), est.urssaf_total)),
            link: Some("https://artistes-auteurs.urssaf.fr"),
        },
        Step {
            key: "raap",
            when: format!("Automne {next}"),
            title: "Retraite complémentaire IRCEC (RAAP)".into(),
            body: if est.raap_due {
                format!(
                    "Son assiette sociale dépasse le seuil d’affiliation : la cotisation RAAP (8 %, ou 4 % sur option si l’assiette reste sous le plafond du taux réduit) sera appelée par l’IRCEC. Estimation : {} à 8 %, {} au taux réduit.",
                    crate::fmt::euro(est.raap),
                    crate::fmt::euro(est.raap_reduced)
                )
            } else {
                "Sous le seuil d’affiliation : pas de cotisation RAAP obligatoire. Il peut cotiser volontairement s’il le souhaite.".into()
            },
            figure: if est.raap_due { Some(("RAAP estimée (8 %)".into(), est.raap)) } else { None },
            link: Some("https://www.ircec.fr"),
        },
    ];
    match vat_state(est.receipts, v) {
        VatState::Subject => s.push(Step {
            key: "tva",
            when: format!("Mai {next} (CA12) ou chaque mois (CA3)"),
            title: "Déclarer la TVA".into(),
            body: "Il est assujetti : déclarer la TVA collectée sur son espace professionnel impots.gouv.fr selon son régime (CA12 annuelle ou CA3).".into(),
            figure: None,
            link: Some("https://www.impots.gouv.fr/professionnel"),
        }),
        VatState::AboveBase | VatState::AboveMax => s.push(Step {
            key: "tva",
            when: "Dès maintenant".into(),
            title: "Seuil de franchise de TVA dépassé".into(),
            body: "Ses recettes dépassent le seuil de franchise en base des artistes-auteurs. Au-delà du seuil majoré la TVA est due dès le jour du dépassement, sinon à partir du 1er janvier suivant. Passer en « Assujetti à la TVA » dans Mes infos → TVA et se rapprocher du service des impôts des entreprises.".into(),
            figure: None,
            link: Some("https://www.impots.gouv.fr/professionnel"),
        }),
        VatState::Franchise => {}
    }
    if est.over_micro_threshold {
        s.push(Step {
            key: "micro",
            when: "Dès maintenant".into(),
            title: "Plafond du micro-BNC dépassé".into(),
            body: "Ses recettes dépassent le plafond du micro-BNC : il relève de la déclaration contrôlée (formulaire 2035, frais réels). En parler à un comptable ou à une AGA.".into(),
            figure: None,
            link: None,
        });
    }
    s.push(Step {
        key: "cfe",
        when: "Novembre / décembre".into(),
        title: "CFE".into(),
        body: "Les artistes-auteurs (peintres, sculpteurs, graveurs, dessinateurs…) vendant leurs œuvres sont exonérés de CFE. Rien à payer, mais garder l’exonération en tête si un avis arrive.".into(),
        figure: None,
        link: None,
    });
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Document;

    #[test]
    fn estimate_follows_micro_bnc_rules() {
        let t = TaxSettings { income_tax_rate: 0.0, ..Default::default() };
        let e = estimate(20_000.0, &t);
        assert!((e.bnc - 13_200.0).abs() < 1e-6);
        assert!((e.social_base - 15_180.0).abs() < 1e-6);
        assert!((e.urssaf_total - 15_180.0 * 0.162).abs() < 1e-6);
        assert!(e.raap_due);
    }

    #[test]
    fn small_receipts_use_the_minimum_allowance() {
        let e = estimate(500.0, &TaxSettings::default());
        assert!((e.bnc - 195.0).abs() < 1e-6);
        assert_eq!(estimate(100.0, &TaxSettings::default()).bnc, 0.0);
    }

    #[test]
    fn deposit_is_counted_once() {
        let vat = VatSettings::default();
        let devis_id = Uuid::new_v4();
        let line = crate::model::LineItem { manual_price: 1000.0, ..Default::default() };
        let acompte = Document {
            kind: DocKind::Facture,
            seq: 1,
            source_devis_id: Some(devis_id),
            items: vec![crate::model::LineItem { manual_price: 500.0, ..Default::default() }],
            is_paid: true,
            date: NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            paid_date: NaiveDate::from_ymd_opt(2026, 3, 5),
            ..Default::default()
        };
        let solde = Document {
            kind: DocKind::Facture,
            seq: 2,
            source_devis_id: Some(devis_id),
            items: vec![line.clone()],
            deposit_paid: 500.0,
            is_paid: true,
            date: NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
            paid_date: NaiveDate::from_ymd_opt(2026, 5, 10),
            ..Default::default()
        };
        let docs = vec![&acompte, &solde];
        let r = receipts(&docs, 2026, &vat, &|_| String::new(), None);
        assert_eq!(r.iter().map(|r| r.amount).sum::<f64>(), 1000.0);

        // Deposit received without its own invoice: counted on its date.
        let alone = Document { source_devis_id: None, deposit_date: NaiveDate::from_ymd_opt(2026, 4, 1), ..solde.clone() };
        let r = receipts(&[&alone], 2026, &vat, &|_| String::new(), None);
        assert_eq!(r.len(), 2);
        assert_eq!(r.iter().map(|r| r.amount).sum::<f64>(), 1000.0);
    }
}
