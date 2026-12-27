//! The price playground engine: from a selling price to what he really keeps, and back.
//!
//! Per piece, everything is proportional to the price, so the reverse problem
//! ("what price gives me X € net?") has a closed form.

use crate::model::{PriceInputs, SaleChannel, TaxSettings};

/// Share of each euro of receipts that goes to URSSAF, the RAAP and income tax.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub urssaf: f64,
    pub raap: f64,
    pub income_tax: f64,
}

impl Rates {
    pub fn total(&self) -> f64 {
        self.urssaf + self.raap + self.income_tax
    }

    pub fn from_settings(t: &TaxSettings) -> Rates {
        if t.simple_mode {
            return Rates {
                urssaf: t.simple_urssaf_rate / 100.0,
                raap: 0.0,
                income_tax: t.simple_income_tax_rate / 100.0,
            };
        }
        Self::detailed(t)
    }

    /// Official 2026 mechanics for a micro-BNC artiste-auteur:
    /// BNC = receipts − 34 %, social base = BNC + 15 %, contributions on that base,
    /// income tax at his average rate on the BNC.
    pub fn detailed(t: &TaxSettings) -> Rates {
        let bnc = 1.0 - t.micro_bnc_allowance / 100.0;
        let base = bnc * (1.0 + t.social_base_markup / 100.0);
        let social = (t.vieillesse_plafonnee + t.vieillesse_deplafonnee + t.csg + t.crds + t.cfp) / 100.0;
        let raap = if t.raap_enabled { t.raap_rate / 100.0 } else { 0.0 };
        Rates { urssaf: base * social, raap: base * raap, income_tax: bnc * t.income_tax_rate / 100.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Breakdown {
    pub price_ht: f64,
    pub vat: f64,
    pub price_ttc: f64,
    pub gallery: f64,
    /// What he actually receives for the sale (price minus the gallery's commission).
    pub receipts: f64,
    /// Amount the contributions and the tax are computed on.
    pub contribution_base: f64,
    pub urssaf: f64,
    pub raap: f64,
    pub income_tax: f64,
    pub materials: f64,
    pub other_costs: f64,
    /// What stays in his pocket once everything is paid.
    pub net: f64,
    /// Price − materials − gallery, the "Marge brute".
    pub gross_margin: f64,
    pub hourly_net: Option<f64>,
}

impl Breakdown {
    pub fn net_ratio(&self) -> f64 {
        if self.price_ht > 0.0 {
            self.net / self.price_ht
        } else {
            0.0
        }
    }
}

fn gallery_share(i: &PriceInputs) -> f64 {
    match i.channel {
        SaleChannel::Direct => 0.0,
        SaleChannel::Galerie => (i.gallery_percent / 100.0).clamp(0.0, 0.99),
    }
}

pub fn breakdown(i: &PriceInputs, price_ht: f64, tax: &TaxSettings, subject_to_vat: bool) -> Breakdown {
    let r = Rates::from_settings(tax);
    let g = gallery_share(i);
    let gallery = price_ht * g;
    let receipts = price_ht - gallery;
    let base = if tax.contributions_on_full_price { price_ht } else { receipts };
    let urssaf = base * r.urssaf;
    let raap = base * r.raap;
    let income_tax = base * r.income_tax;
    let materials = i.materials_cost();
    let other_costs = i.other_costs;
    let net = receipts - urssaf - raap - income_tax - materials - other_costs;
    let vat = if subject_to_vat { price_ht * i.vat_rate / 100.0 } else { 0.0 };
    Breakdown {
        price_ht,
        vat,
        price_ttc: price_ht + vat,
        gallery,
        receipts,
        contribution_base: base,
        urssaf,
        raap,
        income_tax,
        materials,
        other_costs,
        net,
        gross_margin: price_ht - materials - gallery,
        hourly_net: if i.hours > 0.0 { Some(net / i.hours) } else { None },
    }
}

/// Price HT that leaves exactly `target_net` € in his pocket. None when impossible
/// (commission + charges ≥ 100 %).
pub fn price_for_net(i: &PriceInputs, target_net: f64, tax: &TaxSettings) -> Option<f64> {
    let r = Rates::from_settings(tax).total();
    let g = gallery_share(i);
    let keep = if tax.contributions_on_full_price { 1.0 - g - r } else { (1.0 - g) * (1.0 - r) };
    if keep <= 0.0 {
        return None;
    }
    Some(((target_net + i.direct_costs()) / keep).max(0.0))
}

/// Price that pays his time at his target hourly rate.
pub fn price_for_time(i: &PriceInputs, tax: &TaxSettings) -> Option<f64> {
    price_for_net(i, i.hours * i.target_hourly, tax)
}

/// Price under which he loses money.
pub fn break_even(i: &PriceInputs, tax: &TaxSettings) -> Option<f64> {
    price_for_net(i, 0.0, tax)
}

/// Rounds up to a "clean" price: 10 € under 500, 50 € under 2 000, 100 € above.
pub fn nice_price(p: f64) -> f64 {
    let step = if p < 100.0 {
        5.0
    } else if p < 500.0 {
        10.0
    } else if p < 2000.0 {
        50.0
    } else {
        100.0
    };
    (p / step).ceil() * step
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MaterialLine;

    fn gallery_sale() -> PriceInputs {
        // 60 € of materials, sold 800 € HT through a gallery (35 %).
        PriceInputs {
            materials: vec![MaterialLine { name: "Matières".into(), quantity: 1.0, unit_cost: 60.0, ..Default::default() }],
            channel: SaleChannel::Galerie,
            gallery_percent: 35.0,
            price_ht: 800.0,
            ..Default::default()
        }
    }

    #[test]
    fn simple_mode_on_a_gallery_sale() {
        let tax = TaxSettings::default();
        let b = breakdown(&gallery_sale(), 800.0, &tax, false);
        assert!((b.gallery - 280.0).abs() < 1e-9);
        assert!((b.urssaf - 168.8).abs() < 1e-9);
        assert!((b.income_tax - 64.0).abs() < 1e-9);
        assert!((b.gross_margin - 460.0).abs() < 1e-9);
        assert!((b.net - 227.2).abs() < 1e-9);
    }

    #[test]
    fn reverse_price_round_trips() {
        let tax = TaxSettings { simple_mode: false, ..Default::default() };
        for channel in [SaleChannel::Direct, SaleChannel::Galerie] {
            for full in [true, false] {
                let tax = TaxSettings { contributions_on_full_price: full, ..tax.clone() };
                let i = PriceInputs { channel, ..gallery_sale() };
                let p = price_for_net(&i, 400.0, &tax).unwrap();
                let b = breakdown(&i, p, &tax, false);
                assert!((b.net - 400.0).abs() < 1e-6, "{channel:?} {full}: {}", b.net);
            }
        }
    }

    #[test]
    fn detailed_rates_follow_2026_rules() {
        let t = TaxSettings { simple_mode: false, income_tax_rate: 0.0, ..Default::default() };
        let r = Rates::detailed(&t);
        // 0.66 × 1.15 × 16.2 % ≈ 12.3 % of the receipts.
        assert!((r.urssaf - 0.66 * 1.15 * 0.162).abs() < 1e-9);
        assert_eq!(r.raap, 0.0);
    }

    #[test]
    fn impossible_price_is_none() {
        let tax = TaxSettings::default();
        let i = PriceInputs { channel: SaleChannel::Galerie, gallery_percent: 90.0, ..Default::default() };
        assert!(price_for_net(&i, 100.0, &tax).is_none());
    }

    #[test]
    fn nice_price_rounds_up() {
        assert_eq!(nice_price(643.2), 650.0);
        assert_eq!(nice_price(81.0), 85.0);
        assert_eq!(nice_price(2410.0), 2500.0);
    }
}
