//! Helpers: money, dates and CSV.

use crate::exchange::main_currency;
use chrono::{Datelike, Local, NaiveDate};

pub const MONTHS: [&str; 12] = [
    "Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro",
    "Outubro", "Novembro", "Dezembro",
];

pub const MONTHS_SHORT: [&str; 12] = [
    "Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez",
];

pub type YearMonth = (i32, u32);

/// Writes `amount` (an integer with `decimals` places) as "R$ 1.234,56".
pub fn group_layers(amount: i128, decimals: u32, symbol: &str) -> String {
    let (abs, one) = (amount.unsigned_abs(), 10u128.pow(decimals));
    let whole_part = (abs / one).to_string();
    let mut s = String::new();
    for (i, ch) in whole_part.chars().enumerate() {
        if i > 0 && (whole_part.len() - i) % 3 == 0 {
            s.push('.');
        }
        s.push(ch);
    }
    if decimals > 0 {
        s.push_str(&format!(",{:0width$}", abs % one, width = decimals as usize));
    }
    format!("{}{symbol} {s}", if amount < 0 { "-" } else { "" })
}

/// Formats cents in the main currency: "R$ 1.234,56".
pub fn format_money(cents: i64) -> String {
    let m = main_currency();
    if m.decimals == 0 {
        group_layers((cents as f64 / 100.0).round() as i128, 0, m.symbol)
    } else {
        group_layers(cents as i128, 2, m.symbol)
    }
}

/// "R$ 1.234,56" or "− R$ 1.234,56" (typographic minus sign).
pub fn money_text(cents: i64) -> String {
    if cents < 0 {
        format!("\u{2212} {}", format_money(-cents))
    } else {
        format_money(cents)
    }
}

/// Without the cents, for big numbers in little space: "R$ 1.235".
pub fn whole_money_text(cents: i64) -> String {
    if cents.abs() < 100 {
        return if cents == 0 { format!("{} 0", main_currency().symbol) } else { format_money(cents) };
    }
    group_layers((cents as f64 / 100.0).round() as i128, 0, main_currency().symbol)
}

/// Always signed: "+ R$ 1.500,00" / "− R$ 140,00".
pub fn signed_money_text(cents: i64) -> String {
    if cents < 0 {
        format!("\u{2212} {}", format_money(-cents))
    } else {
        format!("+ {}", format_money(cents))
    }
}

/// Short format for chart axes: "R$ 850", "R$ 2,5 mil".
pub fn format_money_short(cents: i64) -> String {
    let in_reais = cents as f64 / 100.0;
    let fmt = |v: f64, suf: &str| {
        let s = if (v - v.round()).abs() < 0.05 { format!("{:.0}", v) } else { format!("{:.1}", v) };
        format!("{} {} {}", main_currency().symbol, s.replace('.', ","), suf)
    };
    if in_reais.abs() >= 1_000_000.0 {
        fmt(in_reais / 1_000_000.0, "mi")
    } else if in_reais.abs() >= 1_000.0 {
        fmt(in_reais / 1_000.0, "mil")
    } else {
        format!("{} {:.0}", main_currency().symbol, in_reais)
    }
}

/// Plain amount for CSV: "-1234,56".
pub fn format_plain(cents: i64) -> String {
    let neg = cents < 0;
    let abs = cents.unsigned_abs();
    format!("{}{},{:02}", if neg { "-" } else { "" }, abs / 100, abs % 100)
}

/// Reads amounts such as "1.234,56", "1234,56", "1234.56", "R$ 50", "-12,3".
pub fn parse_money(input: &str) -> Option<i64> {
    let mut s: String = input
        .replace(main_currency().symbol, "")
        .replace("R$", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let neg = s.starts_with('-');
    if neg {
        s.remove(0);
    }
    if s.starts_with('+') {
        s.remove(0);
    }
    if s.is_empty() {
        return None;
    }
    let (int_part, frac_part) = if let Some(pos) = s.rfind(',') {
        (s[..pos].replace('.', ""), s[pos + 1..].to_string())
    } else if let Some(pos) = s.rfind('.') {
        let after = &s[pos + 1..];
        if after.len() == 3 {
            // "1.500" in Brazil is one thousand five hundred
            (s.replace('.', ""), String::new())
        } else {
            (s[..pos].replace('.', ""), after.to_string())
        }
    } else {
        (s.clone(), String::new())
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.chars().all(|c| c.is_ascii_digit())
        || !frac_part.chars().all(|c| c.is_ascii_digit())
        || frac_part.len() > 2
    {
        return None;
    }
    let i: i64 = if int_part.is_empty() { 0 } else { int_part.parse().ok()? };
    let f: i64 = match frac_part.len() {
        0 => 0,
        1 => frac_part.parse::<i64>().ok()? * 10,
        _ => frac_part.parse().ok()?,
    };
    let v = i.checked_mul(100)?.checked_add(f)?;
    Some(if neg { -v } else { v })
}

/// Reads a number with any number of decimals: "1.234,56", "0,00345", "0.5", "US$ 10".
pub fn parse_decimal(s: &str) -> Option<f64> {
    let s: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-')).collect();
    let s = match s.rsplit_once('.') {
        _ if s.contains(',') => s.replace('.', "").replace(',', "."),
        // "1.500" is one thousand five hundred, but "0.125" is not
        Some((i, f)) if f.len() == 3 && i.trim_start_matches('-') != "0" => s.replace('.', ""),
        _ => s,
    };
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Accepts "13/12/2026", "13/12/26", "13/12", "2026-12-13".
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.split_whitespace().next()?;
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d);
    }
    let parts: Vec<&str> = s.split(['/', '-', '.']).collect();
    let today = Local::now().date_naive();
    let (d, m, y): (u32, u32, i32) = match parts.as_slice() {
        [d, m] => (d.parse().ok()?, m.parse().ok()?, today.year()),
        [d, m, y] => {
            let y: i32 = y.parse().ok()?;
            (d.parse().ok()?, m.parse().ok()?, if y < 100 { 2000 + y } else { y })
        }
        _ => return None,
    };
    NaiveDate::from_ymd_opt(y, m, d)
}

pub fn format_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn add_months((y, m): YearMonth, delta: i32) -> YearMonth {
    let total = y * 12 + (m as i32 - 1) + delta;
    (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32)
}

pub fn days_in_month(ym: YearMonth) -> u32 {
    let next = add_months(ym, 1);
    let a = NaiveDate::from_ymd_opt(ym.0, ym.1, 1).unwrap();
    let b = NaiveDate::from_ymd_opt(next.0, next.1, 1).unwrap();
    (b - a).num_days() as u32
}

pub fn last_day(ym: YearMonth) -> NaiveDate {
    NaiveDate::from_ymd_opt(ym.0, ym.1, days_in_month(ym)).unwrap()
}

pub fn add_months_date(d: NaiveDate, delta: i32) -> NaiveDate {
    let ym = add_months((d.year(), d.month()), delta);
    let day = d.day().min(days_in_month(ym));
    NaiveDate::from_ymd_opt(ym.0, ym.1, day).unwrap()
}

pub fn month_label(ym: YearMonth) -> String {
    format!("{} de {}", MONTHS[(ym.1 - 1) as usize], ym.0)
}

/// Rounds up to a "nice" value for the axis (in cents).
pub fn nice_ceil(cents: i64) -> i64 {
    let v = (cents as f64 / 100.0).max(1.0);
    let mag = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if m * mag >= v {
            return (m * mag * 100.0).round() as i64;
        }
    }
    (10.0 * mag * 100.0).round() as i64
}

/// Splits a CSV line, respecting quotes.
pub fn parse_csv_line(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == sep {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out
}

pub fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money() {
        assert_eq!(parse_money("1.234,56"), Some(123456));
        assert_eq!(parse_money("1234,5"), Some(123450));
        assert_eq!(parse_money("12.50"), Some(1250));
        assert_eq!(parse_money("1.500"), Some(150000));
        assert_eq!(parse_money("R$ 50"), Some(5000));
        assert_eq!(parse_money("-12,30"), Some(-1230));
        assert_eq!(parse_money("abc"), None);
        assert_eq!(format_money(123456), "R$ 1.234,56");
        assert_eq!(format_money(-5), "-R$ 0,05");
        assert_eq!(format_money(100000000), "R$ 1.000.000,00");
    }

    #[test]
    fn fraction() {
        for (t, v) in [("1.234,56", 1234.56), ("0,00345", 0.00345), ("0.125", 0.125), ("1.500", 1500.0), ("12.5", 12.5), ("US$ 10", 10.0), ("-3", -3.0)] {
            assert_eq!(parse_decimal(t), Some(v), "{t}");
        }
        for bad in ["", "abc", "1,2,3", "-"] {
            assert_eq!(parse_decimal(bad), None, "{bad}");
        }
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("13/12/2026"), NaiveDate::from_ymd_opt(2026, 12, 13));
        assert_eq!(parse_date("13/12/26"), NaiveDate::from_ymd_opt(2026, 12, 13));
        assert_eq!(parse_date("2026-12-13"), NaiveDate::from_ymd_opt(2026, 12, 13));
        assert_eq!(parse_date("31/02/2026"), None);
        assert_eq!(add_months((2026, 12), 1), (2027, 1));
        assert_eq!(add_months((2026, 1), -1), (2025, 12));
        assert_eq!(
            add_months_date(NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(), 1),
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
        );
    }

    #[test]
    fn csv() {
        assert_eq!(parse_csv_line("a;\"b;c\";\"d\"\"e\"", ';'), vec!["a", "b;c", "d\"e"]);
    }
}
