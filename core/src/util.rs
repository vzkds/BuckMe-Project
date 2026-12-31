//! Helpers: money, dates and CSV.

use crate::exchange::{main_currency, Currency};
use crate::i18n::{capitalized, date_format, fill, formats};
use chrono::{Datelike, Local, NaiveDate};

pub type YearMonth = (i32, u32);

/// "January", to start a line.
pub fn month_name(month: u32) -> String {
    capitalized(month_in_text(month))
}

/// "January" or "janeiro", for the middle of a sentence.
pub fn month_in_text(month: u32) -> &'static str {
    &formats().months[(month - 1) as usize]
}

pub fn month_short(month: u32) -> &'static str {
    &formats().months_short[(month - 1) as usize]
}

/// Puts the symbol of the currency where the language wants it.
fn with_symbol(negative: bool, number: &str, symbol: &str) -> String {
    let pattern = &formats().money;
    // "$5", but "CHF 5"
    let glued = pattern.contains("{symbol}{amount}") && symbol.ends_with(|c: char| c.is_ascii_alphabetic());
    let symbol = if glued { format!("{symbol} ") } else { symbol.to_string() };
    format!("{}{}", if negative { "-" } else { "" }, fill(pattern, &[("symbol", &symbol), ("amount", &number)]))
}

/// Writes `amount` (an integer with `decimals` places) as "$1,234.56".
pub fn write_amount(amount: i128, decimals: u32, symbol: &str) -> String {
    let f = formats();
    let (abs, one) = (amount.unsigned_abs(), 10u128.pow(decimals));
    let whole_part = (abs / one).to_string();
    let mut s = String::new();
    for (i, ch) in whole_part.chars().enumerate() {
        if i > 0 && (whole_part.len() - i) % 3 == 0 {
            s.push(f.group);
        }
        s.push(ch);
    }
    if decimals > 0 {
        s.push_str(&format!("{}{:0width$}", f.decimal, abs % one, width = decimals as usize));
    }
    with_symbol(amount < 0, &s, symbol)
}

/// Formats cents in the main currency: "$1,234.56".
pub fn format_money(cents: i64) -> String {
    let m = main_currency();
    if m.decimals == 0 {
        write_amount((cents as f64 / 100.0).round() as i128, 0, m.symbol())
    } else {
        write_amount(cents as i128, 2, m.symbol())
    }
}

/// "$1,234.56" or "− $1,234.56" (typographic minus sign).
pub fn money_text(cents: i64) -> String {
    if cents < 0 {
        format!("\u{2212} {}", format_money(-cents))
    } else {
        format_money(cents)
    }
}

/// Without the cents, for big numbers in little space: "$1,235".
pub fn whole_money_text(cents: i64) -> String {
    if cents != 0 && cents.abs() < 100 {
        return format_money(cents);
    }
    write_amount((cents as f64 / 100.0).round() as i128, 0, main_currency().symbol())
}

/// Always signed: "+ $1,500.00" / "− $140.00".
pub fn signed_money_text(cents: i64) -> String {
    if cents < 0 {
        format!("\u{2212} {}", format_money(-cents))
    } else {
        format!("+ {}", format_money(cents))
    }
}

/// Short format for chart axes: "$850", "$2.5K".
pub fn format_money_short(cents: i64) -> String {
    let (f, units) = (formats(), cents as f64 / 100.0);
    let short = |v: f64, pattern: &str| {
        let v = v.abs();
        let n = if (v - v.round()).abs() < 0.05 { format!("{v:.0}") } else { format!("{v:.1}").replace('.', &f.decimal.to_string()) };
        with_symbol(cents < 0, &fill(pattern, &[("n", &n)]), main_currency().symbol())
    };
    if units.abs() >= 1_000_000.0 {
        short(units / 1_000_000.0, &f.million)
    } else if units.abs() >= 1_000.0 {
        short(units / 1_000.0, &f.thousand)
    } else {
        write_amount(units.round() as i128, 0, main_currency().symbol())
    }
}

/// Plain amount for CSV: "-1234.56", with the decimal mark of the language.
pub fn format_plain(cents: i64) -> String {
    let abs = cents.unsigned_abs();
    format!("{}{}{}{:02}", if cents < 0 { "-" } else { "" }, abs / 100, formats().decimal, abs % 100)
}

/// An amount without the currency, for a text field.
pub fn amount_for_field(m: &Currency, amount: f64) -> String {
    m.write(amount).replace(m.symbol(), "").trim().to_string()
}

/// Splits "1,234.56" into ("1234", "56"), whatever the marks. When only the position could
/// tell ("1,500"), the current language decides.
fn split_number(s: &str) -> Option<(String, String)> {
    let digits = |s: &str| s.chars().filter(|c| !matches!(c, ',' | '.')).collect::<String>();
    let Some(at) = s.rfind([',', '.']) else { return Some((s.into(), String::new())) };
    let (before, mark, after) = (&s[..at], s[at..].chars().next()?, &s[at + 1..]);
    let other = if mark == ',' { '.' } else { ',' };
    let groups = |t: &str| t.split([',', '.']).skip(1).all(|g| g.len() == 3);
    if before.contains(mark) {
        // twice the same mark: it can only separate thousands
        return (groups(s) && !before.contains(other)).then(|| (digits(s), String::new()));
    }
    let zero = matches!(before, "" | "0");
    if after.len() == 3 && !zero && !before.contains(other) && mark != formats().decimal {
        return Some((digits(s), String::new()));
    }
    groups(before).then(|| (digits(before), after.to_string()))
}

/// Reads amounts such as "1,234.56", "1.234,56", "1234.56", "R$ 50" and "-12.3".
pub fn parse_money(input: &str) -> Option<i64> {
    let s: String = input
        .replace(main_currency().symbol(), "")
        .replace("R$", "")
        .replace('\u{2212}', "-")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '$' && *c != '\u{20ac}')
        .collect();
    let (negative, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(&s)),
    };
    let (whole, cents) = split_number(s)?;
    let only_digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && cents.is_empty()) || !only_digits(&whole) || !only_digits(&cents) || cents.len() > 2 {
        return None;
    }
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let cents: i64 = if cents.is_empty() { 0 } else { format!("{cents:0<2}").parse().ok()? };
    let v = whole.checked_mul(100)?.checked_add(cents)?;
    Some(if negative { -v } else { v })
}

/// Reads a number with any number of decimals: "1,234.56", "0.00345", "$10".
pub fn parse_decimal(s: &str) -> Option<f64> {
    let s: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-')).collect();
    let (sign, s) = s.strip_prefix('-').map_or(("", s.as_str()), |r| ("-", r));
    let (whole, decimals) = split_number(s)?;
    if whole.is_empty() && decimals.is_empty() {
        return None;
    }
    format!("{sign}0{whole}.{decimals}0").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// What comes first in a numeric date.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DateOrder {
    Day,
    Month,
    Year,
}

impl DateOrder {
    pub fn current() -> Self {
        match date_format().as_bytes()[1] {
            b'm' => DateOrder::Month,
            b'd' => DateOrder::Day,
            _ => DateOrder::Year,
        }
    }

    /// The order of the dates of a file: a number above 12 cannot be a month.
    pub fn of<'a>(dates: impl Iterator<Item = &'a str>) -> Self {
        for d in dates {
            let mut n = d.split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>().unwrap_or(0));
            match (n.next(), n.next()) {
                (Some(13..=31), _) => return DateOrder::Day,
                (Some(1..=12), Some(13..=31)) => return DateOrder::Month,
                _ => {}
            }
        }
        Self::current()
    }
}

/// Accepts "2026-12-13" and the order of the language: "12/13/2026", "12/13/26" and "12/13".
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    parse_date_in(s, DateOrder::current())
}

pub fn parse_date_in(s: &str, order: DateOrder) -> Option<NaiveDate> {
    let s = s.split_whitespace().next()?;
    let parts: Vec<&str> = s.split(['/', '-', '.']).filter(|p| !p.is_empty()).collect();
    let n = |i: usize| parts[i].parse::<u32>().ok();
    let full_year = |i: usize| {
        let y = n(i)? as i32;
        Some(if parts[i].len() <= 2 { 2000 + y } else { y })
    };
    let (y, m, d) = match (parts.len(), order) {
        (3, _) if parts[0].len() == 4 => (full_year(0)?, n(1)?, n(2)?),
        (3, DateOrder::Year) => (full_year(0)?, n(1)?, n(2)?),
        (3, DateOrder::Month) => (full_year(2)?, n(0)?, n(1)?),
        (3, DateOrder::Day) => (full_year(2)?, n(1)?, n(0)?),
        (2, DateOrder::Day) => (Local::now().year(), n(1)?, n(0)?),
        (2, _) => (Local::now().year(), n(0)?, n(1)?),
        _ => return None,
    };
    NaiveDate::from_ymd_opt(y, m, d)
}

pub fn format_date(d: NaiveDate) -> String {
    d.format(date_format()).to_string()
}

/// "12/31", for a date of this year in little space.
pub fn format_day_month(d: NaiveDate) -> String {
    let without_year = date_format().replace("%Y", "");
    d.format(without_year.trim_matches(|c: char| matches!(c, '/' | '-' | '.'))).to_string()
}

/// "December 31", with the year when it is not the current one.
pub fn date_in_text(d: NaiveDate) -> String {
    let f = formats();
    let month = &f.months_after_day.as_ref().unwrap_or(&f.months)[d.month0() as usize];
    let pattern = if d.year() == Local::now().year() { &f.day_month } else { &f.day_month_year };
    fill(pattern, &[("day", &d.day()), ("month", month), ("year", &d.year())])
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
    fill(&formats().month_year, &[("month", &month_name(ym.1)), ("year", &ym.0)])
}

/// The same for the middle of a sentence: "janeiro 2027".
pub fn month_label_in_text(ym: YearMonth) -> String {
    fill(&formats().month_year, &[("month", &month_in_text(ym.1)), ("year", &ym.0)])
}

/// Shows how to type an amount: "0.00", "0,00" or "0" in yen.
pub fn zero_sample() -> String {
    if main_currency().decimals == 0 { "0".into() } else { format!("0{}00", formats().decimal) }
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
    if s.contains([';', ',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::i18n::with_language;

    #[test]
    fn money() {
        for (text, cents) in [("1,234.56", Some(123456)), ("1234.5", Some(123450)), ("12,50", Some(1250)), ("1,500", Some(150000)), ("1.234,56", Some(123456)), ("R$ 50", Some(5000)), ("-12.30", Some(-1230)), ("1,234,567", Some(123456700)), ("abc", None), ("1.500", None), ("1,2,3", None), ("", None), ("-", None)] {
            assert_eq!(parse_money(text), cents, "{text}");
        }
        assert_eq!(format_money(123456), "R$1,234.56");
        assert_eq!(format_money(-5), "-R$0.05");
        assert_eq!((money_text(-100000000), whole_money_text(123456)), ("\u{2212} R$1,000,000.00".into(), "R$1,235".into()));
        assert_eq!([850_00, 2_500_00, -3_000_000_00].map(format_money_short), ["R$850", "R$2.5K", "-R$3M"]);
        assert_eq!(write_amount(1200, 2, "CHF"), "CHF 12.00");
        with_language("pt", || {
            for (text, cents) in [("1.234,56", Some(123456)), ("1234,5", Some(123450)), ("12.50", Some(1250)), ("1.500", Some(150000)), ("1,500", None)] {
                assert_eq!(parse_money(text), cents, "{text}");
            }
            assert_eq!((format_money(123456), format_plain(-123456)), ("R$ 1.234,56".into(), "-1234,56".into()));
            assert_eq!(format_money_short(2_500_00), "R$ 2,5 mil");
        });
        with_language("de", || assert_eq!(format_money(-123456), "-1.234,56 R$"));
    }

    #[test]
    fn fraction() {
        for (t, v) in [("1,234.56", 1234.56), ("0.00345", 0.00345), ("0,125", 0.125), ("1,500", 1500.0), ("1.500", 1.5), ("12.5", 12.5), ("US$10", 10.0), ("-3", -3.0), (".5", 0.5)] {
            assert_eq!(parse_decimal(t), Some(v), "{t}");
        }
        for bad in ["", "abc", "1,2,3", "-"] {
            assert_eq!(parse_decimal(bad), None, "{bad}");
        }
        with_language("pt", || {
            for (t, v) in [("1.234,56", 1234.56), ("0,00345", 0.00345), ("0.125", 0.125), ("1.500", 1500.0), ("12.5", 12.5)] {
                assert_eq!(parse_decimal(t), Some(v), "{t}");
            }
        });
    }

    #[test]
    fn dates() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 13);
        for (language, texts) in [("en", ["12/13/2026", "12/13/26", "2026-12-13"]), ("pt", ["13/12/2026", "13/12/26", "2026-12-13"]), ("ja", ["2026/12/13", "26/12/13", "2026-12-13"]), ("de", ["13.12.2026", "13.12.26", "2026-12-13"])] {
            with_language(language, || {
                assert!(texts.iter().all(|t| parse_date(t) == day), "{language}");
                assert_eq!(format_date(day.unwrap()), texts[0]);
            });
        }
        assert_eq!(parse_date("02/31/2026"), None);
        assert_eq!(parse_date("today"), None);
        with_language("pt", || {
            assert_eq!((month_label((2027, 1)), format_day_month(day.unwrap())), ("Janeiro de 2027".into(), "13/12".into()));
            assert_eq!(DateOrder::of(["01/02/2026", "02/14/2026"].into_iter()), DateOrder::Month, "the file decides");
        });
        assert_eq!(DateOrder::of(["01/02/2026", "14/02/2026"].into_iter()), DateOrder::Day);
        assert_eq!(DateOrder::of(["01/02/2026"].into_iter()), DateOrder::Month, "in doubt, the language");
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
