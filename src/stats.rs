//! Revenue over time: money cashed (or invoiced) per month, grouped by month, quarter
//! or year, compared with the year before.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};

use crate::model::{DocKind, Document};
use crate::store::Store;

/// (year, month 1–12) → amount.
pub type Monthly = BTreeMap<(i32, u32), f64>;

/// Money actually cashed, month by month, over every year with activity.
pub fn receipts_by_month(store: &Store) -> Monthly {
    let docs: Vec<&Document> = store.live_docs().collect();
    let mut years = store.years_with_activity();
    years.extend(store.declarations.iter().filter(|d| !d.deleted).map(|d| d.year));
    years.sort();
    years.dedup();
    let mut m = Monthly::new();
    for y in years {
        for r in crate::tax::receipts(&docs, y, &store.profile.vat, &|id| store.client_name(id), store.declaration(y)) {
            *m.entry((r.date.year(), r.date.month())).or_default() += r.amount;
        }
    }
    m
}

/// Amounts invoiced (factures issued, paid or not), by issue date.
pub fn invoiced_by_month(store: &Store) -> Monthly {
    let mut m = Monthly::new();
    for d in store.live_docs().filter(|d| d.kind == DocKind::Facture) {
        *m.entry((d.date.year(), d.date.month())).or_default() += d.totals(&store.profile.vat).ttc;
    }
    m
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Granularity {
    Mois,
    Trimestre,
    Annee,
}

impl Granularity {
    pub const ALL: [Granularity; 3] = [Granularity::Mois, Granularity::Trimestre, Granularity::Annee];
    pub fn label(self) -> &'static str {
        match self {
            Granularity::Mois => "Mois",
            Granularity::Trimestre => "Trimestres",
            Granularity::Annee => "Années",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub label: String,
    pub short: String,
    pub value: f64,
    /// Same period one year earlier (months and quarters only).
    pub previous: Option<f64>,
}

pub fn sum_range(m: &Monthly, from: (i32, u32), to: (i32, u32)) -> f64 {
    m.range(from..=to).map(|(_, v)| v).sum()
}

fn add_months((y, mo): (i32, u32), delta: i32) -> (i32, u32) {
    let idx = y * 12 + mo as i32 - 1 + delta;
    (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as u32)
}

pub fn first_month(m: &Monthly) -> Option<(i32, u32)> {
    m.iter().find(|(_, v)| v.abs() > 1e-9).map(|(k, _)| *k)
}

/// The last `count` periods ending with the one that contains `today`
/// (`None` = everything since the first month with money).
pub fn periods(m: &Monthly, g: Granularity, today: NaiveDate, count: Option<usize>) -> Vec<Period> {
    let end = (today.year(), today.month());
    let first = first_month(m).unwrap_or(end);
    let mut out = vec![];
    match g {
        Granularity::Mois => {
            let span = ((end.0 - first.0) * 12 + end.1 as i32 - first.1 as i32 + 1).max(1) as usize;
            let n = count.unwrap_or(span).max(1);
            for k in (0..n).rev() {
                let p = add_months(end, -(k as i32));
                out.push(Period {
                    label: format!("{} {}", crate::fmt::MONTHS[p.1 as usize - 1], p.0),
                    short: if p.1 == 1 || k == n - 1 { format!("{} {}", crate::fmt::MONTHS_SHORT[p.1 as usize - 1], p.0 % 100) } else { crate::fmt::MONTHS_SHORT[p.1 as usize - 1].to_string() },
                    value: m.get(&p).copied().unwrap_or(0.0),
                    previous: Some(m.get(&(p.0 - 1, p.1)).copied().unwrap_or(0.0)),
                });
            }
        }
        Granularity::Trimestre => {
            let q_end = (end.0, (end.1 - 1) / 3);
            let q_first = (first.0, (first.1 - 1) / 3);
            let span = ((q_end.0 - q_first.0) * 4 + q_end.1 as i32 - q_first.1 as i32 + 1).max(1) as usize;
            let n = count.unwrap_or(span).max(1);
            for k in (0..n).rev() {
                let idx = q_end.0 * 4 + q_end.1 as i32 - k as i32;
                let (y, q) = (idx.div_euclid(4), idx.rem_euclid(4) as u32);
                let sum = |yy: i32| sum_range(m, (yy, q * 3 + 1), (yy, q * 3 + 3));
                out.push(Period { label: format!("T{} {y}", q + 1), short: format!("T{} {}", q + 1, y % 100), value: sum(y), previous: Some(sum(y - 1)) });
            }
        }
        Granularity::Annee => {
            let from = count.map(|c| end.0 - c as i32 + 1).unwrap_or(first.0).min(end.0);
            for y in from..=end.0 {
                out.push(Period { label: y.to_string(), short: y.to_string(), value: sum_range(m, (y, 1), (y, 12)), previous: None });
            }
        }
    }
    out
}

/// Growth in % from `before` to `now`; None when there is nothing to compare with.
pub fn growth(now: f64, before: f64) -> Option<f64> {
    (before > 0.0).then(|| (now - before) / before * 100.0)
}

/// Running total month by month for one year.
pub fn cumulative(m: &Monthly, year: i32) -> [f64; 12] {
    let mut out = [0.0; 12];
    let mut acc = 0.0;
    for (i, slot) in out.iter_mut().enumerate() {
        acc += m.get(&(year, i as u32 + 1)).copied().unwrap_or(0.0);
        *slot = acc;
    }
    out
}

/// Total of the 12 months ending with `end` (included).
pub fn trailing_12(m: &Monthly, end: (i32, u32)) -> f64 {
    sum_range(m, add_months(end, -11), end)
}

pub fn shift(end: (i32, u32), months: i32) -> (i32, u32) {
    add_months(end, months)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Monthly {
        let mut m = Monthly::new();
        m.insert((2025, 3), 1000.0);
        m.insert((2025, 11), 500.0);
        m.insert((2026, 2), 2000.0);
        m.insert((2026, 10), 300.0);
        m
    }

    #[test]
    fn months_compare_with_last_year() {
        let p = periods(&sample(), Granularity::Mois, NaiveDate::from_ymd_opt(2026, 10, 14).unwrap(), Some(12));
        assert_eq!(p.len(), 12);
        assert_eq!(p.last().unwrap().value, 300.0);
        let mar = p.iter().find(|x| x.label == "mars 2026").unwrap();
        assert_eq!(mar.value, 0.0);
        assert_eq!(mar.previous, Some(1000.0));
    }

    #[test]
    fn quarters_and_years_add_up() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 14).unwrap();
        let q = periods(&sample(), Granularity::Trimestre, today, None);
        assert_eq!(q.first().unwrap().label, "T1 2025");
        assert_eq!(q.last().unwrap().label, "T4 2026");
        assert_eq!(q.iter().map(|p| p.value).sum::<f64>(), 3800.0);
        let y = periods(&sample(), Granularity::Annee, today, None);
        assert_eq!(y.iter().map(|p| (p.label.as_str(), p.value)).collect::<Vec<_>>(), vec![("2025", 1500.0), ("2026", 2300.0)]);
    }

    #[test]
    fn rolling_and_growth() {
        let m = sample();
        assert_eq!(trailing_12(&m, (2026, 10)), 2800.0);
        assert_eq!(trailing_12(&m, (2025, 10)), 1000.0);
        assert_eq!(growth(2800.0, 1000.0), Some(180.0));
        assert_eq!(growth(10.0, 0.0), None);
        assert_eq!(cumulative(&m, 2026)[9], 2300.0);
        assert_eq!(shift((2026, 1), -1), (2025, 12));
    }
}
