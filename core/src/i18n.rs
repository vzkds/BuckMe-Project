//! The languages of the app. The code only has English text; each file in `core/locales`
//! translates it, and also says how that language writes dates, months and amounts.
//!
//! - `t!("Save")` is a fixed text and `t!("Paid {n} of {total}", n = 1, total = 3)` has values;
//! - `tn!(n, "{n} bill", "{n} bills")` picks the plural form;
//! - `key!("Date")` marks a text that `tr` translates later.
//!
//! A new language is one more file and one more line in `FILES`.

use serde::Deserialize;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::OnceLock;

/// In the order Settings shows them. English comes first because it is the fallback.
static FILES: [(&str, &str); 11] = [
    ("en", include_str!("../locales/en.json")),
    ("es", include_str!("../locales/es.json")),
    ("pt", include_str!("../locales/pt.json")),
    ("fr", include_str!("../locales/fr.json")),
    ("de", include_str!("../locales/de.json")),
    ("it", include_str!("../locales/it.json")),
    ("tr", include_str!("../locales/tr.json")),
    ("ru", include_str!("../locales/ru.json")),
    ("uk", include_str!("../locales/uk.json")),
    ("ja", include_str!("../locales/ja.json")),
    ("zh", include_str!("../locales/zh.json")),
];

/// The preference that follows the language of the system.
pub const AUTO: &str = "auto";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Language(u8);

impl Language {
    pub const ENGLISH: Language = Language(0);

    pub fn all() -> impl Iterator<Item = Language> {
        (0..FILES.len() as u8).map(Language)
    }

    pub fn code(self) -> &'static str {
        FILES[self.0 as usize].0
    }

    /// The name of the language, written in it.
    pub fn name(self) -> &'static str {
        &self.locale().name
    }

    /// "pt", "pt-BR" or "pt_BR".
    pub fn from_tag(tag: &str) -> Option<Language> {
        let code = tag.split(['-', '_']).next()?.to_ascii_lowercase();
        Self::all().find(|l| l.code() == code)
    }

    /// Inter, the font of the app, does not have these letters.
    pub fn needs_east_asian_font(self) -> bool {
        matches!(self.code(), "ja" | "zh")
    }

    pub fn locale(self) -> &'static Locale {
        static LOADED: [OnceLock<Locale>; FILES.len()] = [const { OnceLock::new() }; FILES.len()];
        LOADED[self.0 as usize].get_or_init(|| {
            let (code, json) = FILES[self.0 as usize];
            serde_json::from_str(json).unwrap_or_else(|e| panic!("locales/{code}.json: {e}"))
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Text {
    One(String),
    /// Plural forms: one for all numbers, two (1 and the others) or the three of Russian and Ukrainian.
    Forms(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locale {
    pub name: String,
    pub formats: Formats,
    /// English text to translated text.
    pub texts: HashMap<String, Text>,
}

/// How the language writes dates and amounts.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Formats {
    /// As they appear in the middle of a sentence.
    pub months: [String; 12],
    /// After a day, in languages where that changes the word.
    #[serde(default)]
    pub months_after_day: Option<[String; 12]>,
    pub months_short: [String; 12],
    /// One or two letters, from Sunday to Saturday.
    pub weekdays: [String; 7],
    pub monday_first: bool,
    /// Numeric date, as in `chrono`: "%d/%m/%Y".
    pub date: String,
    pub month_year: String,
    pub day_month: String,
    pub day_month_year: String,
    pub decimal: char,
    pub group: char,
    /// Where the currency symbol goes: "{symbol} {amount}".
    pub money: String,
    /// Short amounts of the charts: "{n}K" and "{n}M".
    pub thousand: String,
    pub million: String,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
/// English outside the United States writes the day before the month.
static DAY_FIRST: AtomicBool = AtomicBool::new(false);

#[cfg(any(test, feature = "test-support"))]
thread_local!(static FORCED: std::cell::Cell<Option<Language>> = const { std::cell::Cell::new(None) });

/// Runs `f` in another language, in this thread only.
#[cfg(any(test, feature = "test-support"))]
pub fn with_language<T>(code: &str, f: impl FnOnce() -> T) -> T {
    let before = FORCED.replace(Language::from_tag(code));
    let r = f();
    FORCED.set(before);
    r
}

/// `choice` is a language code or `AUTO`; `system` is the tag of the system, such as "pt-BR".
pub fn set_language(choice: &str, system: &str) {
    let l = Language::from_tag(choice).or_else(|| Language::from_tag(system)).unwrap_or(Language::ENGLISH);
    CURRENT.store(l.0, Ordering::Relaxed);
    DAY_FIRST.store(region(system).is_some_and(|r| r != "US"), Ordering::Relaxed);
}

pub fn language() -> Language {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(l) = FORCED.get() {
        return l;
    }
    Language(CURRENT.load(Ordering::Relaxed))
}

pub fn formats() -> &'static Formats {
    &language().locale().formats
}

pub fn date_format() -> &'static str {
    if language() == Language::ENGLISH && DAY_FIRST.load(Ordering::Relaxed) {
        "%d/%m/%Y"
    } else {
        &formats().date
    }
}

/// The country of a tag: "BR" in "pt-BR" and "TW" in "zh-Hant-TW".
fn region(tag: &str) -> Option<String> {
    tag.split(['-', '_']).skip(1).find(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())).map(str::to_ascii_uppercase)
}

/// The currency someone with this system most likely uses, for the first run.
pub fn currency_of(system: &str) -> &'static str {
    match region(system).as_deref() {
        Some("BR") => "BRL",
        Some("US" | "EC" | "SV" | "PA" | "PR") => "USD",
        Some("GB") => "GBP",
        Some("AR") => "ARS",
        Some("UY") => "UYU",
        Some("PY") => "PYG",
        Some("CL") => "CLP",
        Some("CO") => "COP",
        Some("PE") => "PEN",
        Some("MX") => "MXN",
        Some("CA") => "CAD",
        Some("AU") => "AUD",
        Some("JP") => "JPY",
        Some("CN") => "CNY",
        Some("CH" | "LI") => "CHF",
        Some("RU") => "RUB",
        Some("UA") => "UAH",
        Some("TR") => "TRY",
        Some("IN") => "INR",
        Some("KR") => "KRW",
        Some("PT" | "ES" | "FR" | "DE" | "IT" | "AT" | "BE" | "NL" | "LU" | "IE" | "FI" | "GR" | "SK" | "SI" | "EE" | "LV" | "LT" | "MT" | "CY" | "HR") => "EUR",
        Some(_) => "USD",
        None => match Language::from_tag(system).map(Language::code) {
            Some("pt") => "BRL",
            Some("es" | "fr" | "de" | "it") => "EUR",
            Some("tr") => "TRY",
            Some("ru") => "RUB",
            Some("uk") => "UAH",
            Some("ja") => "JPY",
            Some("zh") => "CNY",
            _ => "USD",
        },
    }
}

/// The text in the current language, or in English when it has no translation.
pub fn tr(english: &'static str) -> &'static str {
    match language().locale().texts.get(english) {
        Some(Text::One(s)) => s,
        _ => english,
    }
}

/// `text` is this English text in some language. Finds the default categories, and the
/// words of a spreadsheet, whatever language they were written in.
pub fn is_translation(text: &str, english: &str) -> bool {
    let text = crate::model::without_accents(text.trim());
    let same = |s: &str| crate::model::without_accents(s) == text;
    same(english) || Language::all().any(|l| matches!(l.locale().texts.get(english), Some(Text::One(s)) if same(s)))
}

/// Which plural form a number uses, among the `forms` the language has.
fn plural_form(n: u64, forms: usize) -> usize {
    match forms {
        0 | 1 => 0,
        2 => (n != 1) as usize,
        // Russian and Ukrainian: 1, 21, 31 · 2 to 4, 22 to 24 · the others
        _ => match (n % 10, n % 100) {
            (1, h) if h != 11 => 0,
            (2..=4, h) if !(12..=14).contains(&h) => 1,
            _ => 2,
        },
    }
}

pub fn plural(n: u64, one: &'static str, many: &'static str) -> &'static str {
    match language().locale().texts.get(one) {
        Some(Text::Forms(f)) if !f.is_empty() => &f[plural_form(n, f.len()).min(f.len() - 1)],
        _ if n == 1 => one,
        _ => many,
    }
}

/// Puts the values in the `{places}` of a text.
pub fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}') else { break };
        match values.iter().find(|v| v.0 == &rest[1..end]) {
            Some((_, v)) => drop(write!(out, "{v}")),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// First letter in upper case, for a text that starts a line.
pub fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// What the phone screens need to write in the current language.
pub fn for_the_screens() -> serde_json::Value {
    let (l, f) = (language().locale(), formats());
    let texts: serde_json::Map<String, serde_json::Value> = (l.texts.iter())
        .map(|(k, t)| {
            let v = match t {
                Text::One(s) => s.clone().into(),
                Text::Forms(s) => s.clone().into(),
            };
            (k.clone(), v)
        })
        .collect();
    serde_json::json!({
        "code": language().code(),
        "texts": texts,
        "months": f.months,
        "months_after_day": f.months_after_day.as_ref().unwrap_or(&f.months),
        "weekdays": f.weekdays,
        "monday_first": f.monday_first,
        "month_year": f.month_year,
        "day_month": f.day_month,
        "day_month_year": f.day_month_year,
        "decimal": f.decimal,
        "group": f.group,
        "money": f.money,
    })
}

/// Text in the language of the user: `t!("Save")` or `t!("Paid {n}", n = 3)`.
#[macro_export]
macro_rules! t {
    ($text:literal) => {
        $crate::i18n::tr($text)
    };
    ($text:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr($text), &[$((stringify!($name), &$value as &dyn std::fmt::Display)),+])
    };
}

/// Text that changes with a number, which fills `{n}`: `tn!(3, "{n} bill", "{n} bills")`.
#[macro_export]
macro_rules! tn {
    ($n:expr, $one:literal, $many:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        let n = $n as u64;
        $crate::i18n::fill($crate::i18n::plural(n, $one, $many), &[("n", &n as &dyn std::fmt::Display) $(, (stringify!($name), &$value as &dyn std::fmt::Display))*])
    }};
}

/// Marks a text for translation without translating it yet: `tr` does it when it is shown.
#[macro_export]
macro_rules! key {
    ($text:literal) => {
        $text
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    /// Every text of the apps, read from the source: `false` = fixed, `true` = with a plural.
    fn texts_in_the_code() -> BTreeMap<String, bool> {
        fn string_at(s: &str) -> Option<(String, &str)> {
            let s = s.trim_start();
            let quote = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (mut out, mut chars) = (String::new(), s[1..].char_indices());
            while let Some((i, c)) = chars.next() {
                match c {
                    '\\' => match chars.next()?.1 {
                        'n' => out.push('\n'),
                        'u' => return None,
                        x => out.push(x),
                    },
                    c if c == quote => return Some((out, &s[i + 2..])),
                    c => out.push(c),
                }
            }
            None
        }
        fn read_folder(folder: &Path, found: &mut BTreeMap<String, bool>) {
            for e in std::fs::read_dir(folder).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    read_folder(&p, found);
                    continue;
                }
                let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
                if !matches!(ext, "rs" | "js") || p.ends_with("i18n.rs") {
                    continue;
                }
                let calls: &[&str] = if ext == "rs" { &["t!(", "key!(", "tn!("] } else { &["t(", "tn("] };
                for line in std::fs::read_to_string(&p).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")) {
                    for call in calls {
                        for (i, _) in line.match_indices(call) {
                            if line[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
                                continue;
                            }
                            let mut rest = &line[i + call.len()..];
                            let is_plural = call.starts_with("tn");
                            if is_plural {
                                // the number comes first; the text is the next string
                                let Some(at) = rest.find(['"', '\'']) else { continue };
                                rest = &rest[at..];
                            }
                            let Some((text, _)) = string_at(rest) else { continue };
                            found.insert(text, is_plural);
                        }
                    }
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut found = BTreeMap::new();
        for folder in ["src", "../desktop/src", "../mobile/src", "../mobile/ui"] {
            read_folder(&root.join(folder), &mut found);
        }
        assert!(found.len() > 300, "only {} texts found", found.len());
        found
    }

    fn places(s: &str) -> BTreeSet<&str> {
        s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect()
    }

    /// Fails with the list of what is missing: a text without translation would show in English.
    #[test]
    fn every_language_has_every_text() {
        let code = texts_in_the_code();
        let mut problems = Vec::new();
        for l in Language::all().filter(|l| *l != Language::ENGLISH) {
            let texts = &l.locale().texts;
            let mut say = |what: &str, text: &str| problems.push(format!("{}: {what}: {text}", l.code()));
            for (text, is_plural) in &code {
                match texts.get(text) {
                    None => say("missing", text),
                    Some(Text::One(s)) if !is_plural => {
                        if places(s) != places(text) {
                            say("different {places}", text);
                        }
                    }
                    Some(Text::Forms(f)) if *is_plural => {
                        // "1 bill" may write the number as a word
                        let ok = !f.is_empty() && f.len() <= 3 && f.iter().all(|s| places(s).union(&["n"].into()).eq(places(text).union(&["n"].into())));
                        if !ok {
                            say("different {places}", text);
                        }
                    }
                    _ => say("plural mixed with fixed text", text),
                }
            }
            for (text, t) in texts {
                if !code.contains_key(text) {
                    say("not used anymore", text);
                }
                // the phone puts these texts straight into the page
                let forms = match t {
                    Text::One(s) => std::slice::from_ref(s),
                    Text::Forms(f) => f,
                };
                if forms.iter().any(|s| s.is_empty() || s.contains(['<', '>', '&', '"'])) {
                    say("empty or with < > & \"", text);
                }
            }
        }
        problems.sort();
        assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
    }

    #[test]
    fn the_code_only_has_english() {
        for text in texts_in_the_code().into_keys() {
            assert!(text.chars().all(|c| c.is_ascii() || "…·→×−’“”".contains(c)), "{text}");
        }
    }

    #[test]
    fn formats_make_sense() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        for l in Language::all() {
            with_language(l.code(), || {
                let f = formats();
                assert!(f.decimal != f.group && f.money.contains("{symbol}") && f.money.contains("{amount}"), "{l:?}");
                assert!(places(&f.month_year) == ["month", "year"].into() && places(&f.day_month) == ["day", "month"].into(), "{l:?}");
                assert!(f.thousand.contains("{n}") && f.million.contains("{n}"), "{l:?}");
                let date = crate::util::format_date(day);
                assert_eq!(crate::util::parse_date(&date), Some(day), "{l:?} {date}");
                for cents in [0, 5, 123_456, 100_000_000] {
                    let text = crate::util::format_money(cents);
                    assert_eq!(crate::util::parse_money(&text), Some(cents), "{l:?} {text}");
                }
            });
        }
    }

    #[test]
    fn plurals_and_places() {
        assert_eq!([1, 2, 5, 11, 21, 22, 112, 0].map(|n| plural_form(n, 3)), [0, 1, 2, 2, 0, 1, 2, 2]);
        assert_eq!([0, 1, 2].map(|n| plural_form(n, 2)), [1, 0, 1]);
        assert_eq!(plural_form(7, 1), 0);
        assert_eq!(fill("{a} of {b}, {a} {c} {", &[("a", &1), ("b", &"{a}")]), "1 of {a}, 1 {c} {");
        assert_eq!(capitalized("épico"), "Épico");
    }

    #[test]
    fn picks_the_language_and_the_currency() {
        for (tag, code) in [("pt-BR", Some("pt")), ("zh-Hant-TW", Some("zh")), ("DE_de", Some("de")), ("nl-NL", None), ("", None), (AUTO, None)] {
            assert_eq!(Language::from_tag(tag).map(Language::code), code, "{tag}");
        }
        for (tag, currency) in [("pt-BR", "BRL"), ("pt-PT", "EUR"), ("en-GB", "GBP"), ("en", "USD"), ("uk", "UAH"), ("es-MX", "MXN"), ("zh-Hans-CN", "CNY"), ("sv-SE", "USD")] {
            assert_eq!(currency_of(tag), currency, "{tag}");
            assert!(crate::exchange::currency(currency).is_some_and(|c| c.can_be_main()));
        }
    }
}
