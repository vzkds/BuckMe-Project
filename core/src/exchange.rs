//! Currencies and quotes: the list of currencies, the main one of the app, the lookup on the
//! internet and the copy kept for offline use.
//!
//! The quote services only get the currency codes, never the user's amounts.

use crate::util::group_layers;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------- currencies

pub struct Currency {
    pub code: &'static str,
    pub name: &'static str,
    pub symbol: &'static str,
    pub decimals: u32,
}

const fn m(code: &'static str, name: &'static str, symbol: &'static str, decimals: u32) -> Currency {
    Currency { code, name, symbol, decimals }
}

pub static CURRENCIES: [Currency; 17] = [
    m("BRL", "Real", "R$", 2),
    m("USD", "Dólar americano", "US$", 2),
    m("EUR", "Euro", "€", 2),
    m("GBP", "Libra esterlina", "£", 2),
    m("BTC", "Bitcoin", "BTC", 8),
    m("ARS", "Peso argentino", "AR$", 2),
    m("UYU", "Peso uruguaio", "UY$", 2),
    m("PYG", "Guarani", "Gs", 0),
    m("CLP", "Peso chileno", "CLP$", 0),
    m("COP", "Peso colombiano", "COL$", 0),
    m("PEN", "Sol peruano", "S/", 2),
    m("MXN", "Peso mexicano", "MX$", 2),
    m("CAD", "Dólar canadense", "C$", 2),
    m("AUD", "Dólar australiano", "A$", 2),
    m("JPY", "Iene", "¥", 0),
    m("CNY", "Yuan", "CN¥", 2),
    m("CHF", "Franco suíço", "CHF", 2),
];

impl Currency {
    /// The app stores cents, so only a currency with up to two decimals can be the main one.
    pub fn can_be_main(&self) -> bool {
        self.decimals <= 2
    }

    pub fn write(&self, amount: f64) -> String {
        self.with_decimals(amount, self.decimals)
    }

    /// Price of one unit: with more decimals when it is almost nothing, like the Argentine peso.
    pub fn write_price(&self, amount: f64) -> String {
        let decimals = match amount {
            v if v >= 1.0 => 2,
            v if v >= 0.01 => 4,
            _ => 8,
        };
        self.with_decimals(amount, decimals)
    }

    fn with_decimals(&self, amount: f64, decimals: u32) -> String {
        group_layers((amount * 10f64.powi(decimals as i32)).round() as i128, decimals, self.symbol)
    }
}

pub fn currency(code: &str) -> Option<&'static Currency> {
    CURRENCIES.iter().find(|m| m.code == code)
}

static MAIN_CURRENCY: AtomicUsize = AtomicUsize::new(0);

/// The currency in which the app writes every amount.
pub fn main_currency() -> &'static Currency {
    &CURRENCIES[MAIN_CURRENCY.load(Ordering::Relaxed)]
}

pub fn set_main_currency(code: &str) {
    let i = CURRENCIES.iter().position(|m| m.code == code && m.can_be_main()).unwrap_or(0);
    MAIN_CURRENCY.store(i, Ordering::Relaxed);
}

// ---------------------------------------------------------------------- quotes

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    /// How much one unit is worth, in reais.
    #[serde(rename = "reais")]
    pub in_reais: f64,
    /// Change of the day, in %.
    #[serde(rename = "variacao")]
    pub change_pct: Option<f64>,
    /// Time of the quote (seconds since 1970).
    #[serde(rename = "quando")]
    pub when: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Quotes(BTreeMap<String, Quote>);

impl Quotes {
    pub fn empty(&self) -> bool {
        self.0.is_empty()
    }

    fn in_reais(&self, code: &str) -> Option<f64> {
        if code == "BRL" {
            Some(1.0)
        } else {
            self.0.get(code).map(|c| c.in_reais)
        }
    }

    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        if from == to {
            return Some(amount);
        }
        Some(amount * self.in_reais(from)? / self.in_reais(to)?)
    }

    /// How much `from` went up or down today against `to`, in %.
    pub fn change_pct(&self, from: &str, to: &str) -> Option<f64> {
        let v = |c: &str| if c == "BRL" { Some(0.0) } else { self.0.get(c)?.change_pct };
        Some(((1.0 + v(from)? / 100.0) / (1.0 + v(to)? / 100.0) - 1.0) * 100.0)
    }

    /// Time of the oldest quote between the two currencies.
    pub fn when(&self, from: &str, to: &str) -> Option<i64> {
        [from, to].iter().filter_map(|c| self.0.get(*c)).map(|c| c.when).min()
    }

    fn put(&mut self, code: &str, c: Quote) {
        if currency(code).is_some() && c.in_reais.is_finite() && c.in_reais > 0.0 {
            self.0.insert(code.into(), c);
        }
    }

    /// Keeps the most recent quote of each currency.
    fn merge(&mut self, latest_ones: Quotes) {
        for (code, c) in latest_ones.0 {
            if self.0.get(&code).is_none_or(|old| c.when >= old.when) {
                self.0.insert(code, c);
            }
        }
    }
}

// ---------------------------------------------------------------------- internet

/// AwesomeAPI: commercial quote from minutes ago, with the change of the day.
fn parse_awesome(json: &str) -> Option<Quotes> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Item {
        code: String,
        bid: String,
        ask: String,
        pct_change: String,
        timestamp: String,
    }
    let items: BTreeMap<String, Item> = serde_json::from_str(json).ok()?;
    let mut c = Quotes::default();
    for i in items.into_values() {
        let (Ok(bid), Ok(ask), Ok(when)) = (i.bid.parse::<f64>(), i.ask.parse::<f64>(), i.timestamp.parse()) else { continue };
        c.put(&i.code, Quote { in_reais: (bid + ask) / 2.0, change_pct: i.pct_change.parse().ok(), when });
    }
    (!c.empty()).then_some(c)
}

/// Frankfurter: daily rate of the European Central Bank, as a fallback.
fn parse_frankfurter(json: &str) -> Option<Quotes> {
    #[derive(Deserialize)]
    struct Reply {
        date: chrono::NaiveDate,
        rates: BTreeMap<String, f64>,
    }
    let r: Reply = serde_json::from_str(json).ok()?;
    // published around 3 pm London time
    let when = r.date.and_hms_opt(15, 0, 0)?.and_utc().timestamp();
    let mut c = Quotes::default();
    for (code, per_real) in r.rates {
        c.put(&code, Quote { in_reais: 1.0 / per_real, change_pct: None, when });
    }
    (!c.empty()).then_some(c)
}

fn fetch() -> Option<Quotes> {
    use crate::net::read;
    let pairs: Vec<String> = CURRENCIES.iter().filter(|m| m.code != "BRL").map(|m| format!("{}-BRL", m.code)).collect();
    read(&format!("https://economia.awesomeapi.com.br/json/last/{}", pairs.join(",")))
        .and_then(|t| parse_awesome(&t))
        .or_else(|| parse_frankfurter(&read("https://api.frankfurter.dev/v1/latest?base=BRL")?))
}

/// Minutes between updates. The service only renews its answer
/// every few minutes: asking before 5 is pointless.
pub const INTERVALS: [u32; 3] = [5, 10, 30];
const AFTER_FAILURE: Duration = Duration::from_secs(60);

/// "agora mesmo", "há 3 min", "há 2 h" or "há 4 dias".
pub fn how_long_ago(seconds: i64) -> String {
    match seconds.max(0) {
        s if s < 60 => "agora mesmo".into(),
        s if s < 3600 => format!("há {} min", s / 60),
        s if s < 86_400 => format!("há {} h", s / 3600),
        s if s < 2 * 86_400 => "há 1 dia".into(),
        s => format!("há {} dias", s / 86_400),
    }
}

/// The quotes in use and the background lookup: once when the app opens and then
/// every `minutes`, on any page.
pub struct Exchange {
    pub quotes: Quotes,
    pub failed: bool,
    pub minutes: u32,
    /// Time of the last successful update, even if the app was closed afterwards.
    updated_at: Option<i64>,
    file: PathBuf,
    incoming_rates: Option<Receiver<Option<Quotes>>>,
    /// Last attempt. None: look it up now.
    tried_at: Option<Instant>,
}

impl Exchange {
    /// `data_file` is the data file of the app; the quotes sit next to it.
    pub fn new(data_file: &Path, minutes: u32) -> Self {
        let file = data_file.with_file_name("cotacoes.json");
        let quotes: Quotes = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok().filter(|_| !quotes.empty());
        let updated_at = written.map(|t| chrono::DateTime::<chrono::Utc>::from(t).timestamp());
        Exchange { quotes, failed: false, minutes, updated_at, file, incoming_rates: None, tried_at: None }
    }

    pub fn fetching(&self) -> bool {
        self.incoming_rates.is_some()
    }

    pub fn refresh(&mut self) {
        self.tried_at = None;
    }

    /// How many seconds ago the quotes were updated.
    pub fn age(&self) -> Option<i64> {
        Some((chrono::Utc::now().timestamp() - self.updated_at?).max(0))
    }

    /// How long until the next lookup, `elapsed` after the last attempt.
    fn missing(&self, elapsed: Duration) -> Duration {
        let wait = if self.failed { AFTER_FAILURE } else { Duration::from_secs(self.minutes.max(INTERVALS[0]) as u64 * 60) };
        wait.saturating_sub(elapsed)
    }

    /// Called from time to time: takes what arrived and looks it up when it is due.
    /// `wake` asks to be called again after that time.
    pub fn frame(&mut self, wake: impl Fn(Duration) + Send + 'static) {
        if let Some(r) = &self.incoming_rates {
            match r.try_recv() {
                Ok(latest_ones) => self.receive(latest_ones),
                Err(TryRecvError::Disconnected) => self.receive(None),
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.fetching() || cfg!(any(test, feature = "test-support")) {
            return;
        }
        let missing = self.tried_at.map_or(Duration::ZERO, |t| self.missing(t.elapsed()));
        if !missing.is_zero() {
            // wakes the app at the right time, even when idle
            wake(missing);
            return;
        }
        let (tx_side, rx_side) = channel();
        std::thread::spawn(move || {
            let _ = tx_side.send(fetch());
            wake(Duration::ZERO);
        });
        self.incoming_rates = Some(rx_side);
    }

    fn receive(&mut self, latest_ones: Option<Quotes>) {
        self.incoming_rates = None;
        self.failed = latest_ones.is_none();
        self.tried_at = Some(Instant::now());
        if let Some(n) = latest_ones {
            self.updated_at = Some(chrono::Utc::now().timestamp());
            self.quotes.merge(n);
            // Just a convenience for starting offline: if it cannot be saved, it is looked up again.
            let tmp = self.file.with_extension("json.tmp");
            if let Ok(json) = serde_json::to_string(&self.quotes) {
                let _ = std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &self.file));
            }
        }
    }
}

/// Fixed quotes for the tests.
#[cfg(any(test, feature = "test-support"))]
pub mod samples {
    use super::*;

    pub const AWESOME: &str = r#"{
        "USDBRL":{"code":"USD","codein":"BRL","name":"Dólar","high":"5.7384","low":"5.6416","varBid":"0.0423","pctChange":"0.745494","bid":"5.70","ask":"5.72","timestamp":"1798664402","create_date":"2026-12-30 18:00:02"},
        "EURBRL":{"code":"EUR","codein":"BRL","pctChange":"0.481093","bid":"6.00","ask":"6.00","timestamp":"1798665046"},
        "GBPBRL":{"code":"GBP","codein":"BRL","pctChange":"0.5","bid":"7.26014","ask":"7.26395","timestamp":"1798666702"},
        "ARSBRL":{"code":"ARS","codein":"BRL","pctChange":"-0.022972","bid":"0.00348357","ask":"0.00348359","timestamp":"1798666943"},
        "JPYBRL":{"code":"JPY","codein":"BRL","pctChange":"0.96","bid":"0.03519633","ask":"0.0352148","timestamp":"1798666702"},
        "BTCBRL":{"code":"BTC","codein":"BRL","pctChange":"2.833","bid":"281101","ask":"281194","timestamp":"1798666956"},
        "XXXBRL":{"code":"XXX","codein":"BRL","pctChange":"0","bid":"1","ask":"1","timestamp":"1"},
        "CADBRL":{"code":"CAD","codein":"BRL","pctChange":"0","bid":"0","ask":"0","timestamp":"1798666956"}
    }"#;

    pub fn sample() -> Quotes {
        parse_awesome(AWESOME).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::samples::*;
    use super::*;

    #[test]
    fn converts_between_any_currencies() {
        let c = sample();
        let near = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-9, "{a:?} {b}");
        near(c.convert(571.0, "BRL", "USD"), 100.0);
        near(c.convert(100.0, "USD", "BRL"), 571.0);
        near(c.convert(600.0, "USD", "EUR"), 571.0);
        near(c.convert(5.0, "USD", "USD"), 5.0);
        assert!(c.convert(1.0, "BRL", "CAD").is_none(), "preço zero não vale");
        assert!(c.convert(1.0, "XXX", "BRL").is_none());
        near(c.change_pct("USD", "BRL"), 0.745494);
        assert!(c.change_pct("BRL", "USD").unwrap() < 0.0);
    }

    #[test]
    fn fallback_fills_gaps_without_replacing_newer() {
        let mut c = sample();
        let r = parse_frankfurter(r#"{"amount":1.0,"base":"BRL","date":"2026-12-30","rates":{"USD":0.2,"CAD":0.25,"CZK":4.07}}"#).unwrap();
        c.merge(r);
        assert_eq!(c.convert(1.0, "CAD", "BRL"), Some(4.0));
        assert_eq!(c.convert(100.0, "USD", "BRL"), Some(571.0), "a de minutos atrás é mais nova");
        for bad in ["", "{}", "[]", r#"{"status":404,"code":"CoinNotExists"}"#, "<html>"] {
            assert!(parse_awesome(bad).is_none() && parse_frankfurter(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn refreshes_by_itself_on_schedule() {
        let folder = std::env::temp_dir().join(format!("buckme-quotes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let data_file = folder.join("dados.json");
        let mut c = Exchange::new(&data_file, 10);
        assert!(c.tried_at.is_none() && c.age().is_none(), "ao abrir, busca na hora");
        let min = |m: u64| Duration::from_secs(m * 60);

        c.receive(None);
        assert!(c.failed && c.age().is_none());
        assert_eq!(c.missing(Duration::ZERO), min(1), "sem internet, tenta de novo logo");

        c.receive(Some(sample()));
        assert!(!c.failed && c.age().unwrap() < 5);
        assert_eq!(c.missing(min(4)), min(6));
        assert!(c.missing(min(10)).is_zero());
        c.minutes = 30;
        assert_eq!(c.missing(min(10)), min(20), "o novo intervalo vale na hora");
        c.minutes = 0;
        assert_eq!(c.missing(Duration::ZERO), min(5));

        // on reopening, it shows the age of what was saved and looks it up again
        let c = Exchange::new(&data_file, 10);
        assert!(!c.quotes.empty() && c.age().unwrap() < 60 && c.tried_at.is_none());
        std::fs::remove_dir_all(&folder).unwrap();

        let cases = [(-5, "agora mesmo"), (59, "agora mesmo"), (60, "há 1 min"), (3599, "há 59 min"), (7200, "há 2 h"), (90_000, "há 1 dia"), (300_000, "há 3 dias")];
        for (s, t) in cases {
            assert_eq!(how_long_ago(s), t);
        }
    }

    #[test]
    fn writes_each_currency_its_own_way() {
        let e = |c: &str, v: f64| currency(c).unwrap().write(v);
        assert_eq!(e("USD", 3366.789), "US$ 3.366,79");
        assert_eq!(e("JPY", 1234567.6), "¥ 1.234.568");
        assert_eq!(e("BTC", 0.06845), "BTC 0,06845000");
        assert_eq!(e("EUR", -2.5), "-€ 2,50");
        let brl = currency("BRL").unwrap();
        assert_eq!(brl.write_price(5.7177), "R$ 5,72");
        assert_eq!(brl.write_price(0.0352), "R$ 0,0352");
        assert_eq!(brl.write_price(0.00348358), "R$ 0,00348358");
    }

    /// Talks to the real services: `BUCKME_TEST_NET=1 cargo test`.
    #[test]
    fn quotes_from_the_internet() {
        if std::env::var_os("BUCKME_TEST_NET").is_none() {
            return;
        }
        let c = fetch().expect("sem resposta");
        for m in CURRENCIES.iter() {
            assert!(c.convert(1.0, m.code, "BRL").is_some(), "faltou {}", m.code);
        }
        let usd = c.convert(1.0, "USD", "BRL").unwrap();
        assert!((2.0..20.0).contains(&usd), "{usd}");
    }
}
