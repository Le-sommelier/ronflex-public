//! French formatting: "4 450 €", "12,5", "08/10/2026".

use chrono::{Datelike, NaiveDate};

const NNBSP: char = '\u{00A0}';

/// "4 450", "1 234,5", "12,25" — up to 2 decimals, French separators.
pub fn number(v: f64) -> String {
    group(v, false)
}

/// Always two decimals: "1 234,50".
pub fn number2(v: f64) -> String {
    group(v, true)
}

fn group(v: f64, fixed: bool) -> String {
    let neg = v < -0.0049;
    let cents = (v.abs() * 100.0).round() as i64;
    let int = cents / 100;
    let frac = cents % 100;
    let digits = int.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(NNBSP);
        }
        out.push(c);
    }
    if fixed || frac != 0 {
        if !fixed && frac % 10 == 0 {
            out.push_str(&format!(",{}", frac / 10));
        } else {
            out.push_str(&format!(",{frac:02}"));
        }
    }
    if neg {
        format!("−{out}")
    } else {
        out
    }
}

/// "4 450 €"
pub fn euro(v: f64) -> String {
    format!("{}\u{00A0}€", number(v))
}

/// "4 450,00 €"
pub fn euro2(v: f64) -> String {
    format!("{}\u{00A0}€", number2(v))
}

/// "6610,50" for a CSV opened in a French Excel.
pub fn plain(v: f64) -> String {
    format!("{v:.2}").replace('.', ",")
}

pub fn percent(v: f64) -> String {
    format!("{}\u{00A0}%", number(v))
}

pub fn date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub const MONTHS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];
pub const MONTHS_SHORT: [&str; 12] =
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// "8 octobre 2026"
pub fn date_long(d: NaiveDate) -> String {
    format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year())
}

/// Parses "08/10/2026", "8/10/26" or "2026-10-08".
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d);
    }
    let parts: Vec<&str> = s.split(['/', '.', '-']).collect();
    if parts.len() != 3 {
        return None;
    }
    let day: u32 = parts[0].trim().parse().ok()?;
    let month: u32 = parts[1].trim().parse().ok()?;
    let mut year: i32 = parts[2].trim().parse().ok()?;
    if year < 100 {
        year += 2000;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

/// Parses "1 234,50", "1234.5", "12 €".
pub fn parse_number(s: &str) -> Option<f64> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '%' && *c != NNBSP && *c != '\u{00A0}')
        .map(|c| if c == ',' { '.' } else { c })
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse().ok()
}

/// "12345678900011" → "123 456 789 00011"
pub fn siret(raw: &str) -> String {
    let d: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() != 14 {
        return raw.to_string();
    }
    format!("{} {} {} {}", &d[0..3], &d[3..6], &d[6..9], &d[9..14])
}

/// "FR7630006000..." → "FR76 3000 6000 ..."
pub fn iban(raw: &str) -> String {
    let c: String = raw.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    c.as_bytes().chunks(4).map(|ch| String::from_utf8_lossy(ch).to_string()).collect::<Vec<_>>().join(" ")
}

/// IBAN checksum (mod 97).
pub fn iban_is_valid(raw: &str) -> bool {
    let c: String = raw.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    if c.len() < 15 || !c.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        return false;
    }
    let rearranged = format!("{}{}", &c[4..], &c[..4]);
    let mut rem: u64 = 0;
    for ch in rearranged.chars() {
        let v = if ch.is_ascii_digit() { ch as u64 - '0' as u64 } else { ch as u64 - 'A' as u64 + 10 };
        rem = if v >= 10 { (rem * 100 + v) % 97 } else { (rem * 10 + v) % 97 };
    }
    rem == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_look_french() {
        assert_eq!(number(4450.0), "4\u{00A0}450");
        assert_eq!(number(1234.5), "1\u{00A0}234,5");
        assert_eq!(number(12.25), "12,25");
        assert_eq!(number2(3.0), "3,00");
        assert_eq!(number(-1200.0), "−1\u{00A0}200");
        assert_eq!(plain(6610.5), "6610,50");
    }

    #[test]
    fn parsing_is_forgiving() {
        assert_eq!(parse_number("1 234,50 €"), Some(1234.5));
        assert_eq!(parse_number("12.5"), Some(12.5));
        assert_eq!(parse_date("8/10/26"), NaiveDate::from_ymd_opt(2026, 10, 8));
        assert_eq!(parse_date("2026-10-08"), NaiveDate::from_ymd_opt(2026, 10, 8));
    }

    #[test]
    fn iban_checksum() {
        assert!(iban_is_valid("FR76 3000 6000 0112 3456 7890 189"));
        assert!(!iban_is_valid("FR76 3000 6000 0112 3456 7890 188"));
        assert_eq!(siret("12345678900011"), "123 456 789 00011");
    }
}
