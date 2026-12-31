//! App data (categories and transactions) and how it is saved.

use crate::i18n::{is_translation, tr};
use crate::{key, t};
use crate::mood::{valid_goals, Goals, DEFAULT_GOALS};
use crate::util::YearMonth;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Goes up when the meaning of the data changes, and old apps must not touch it.
pub const VERSION: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Expense,
    Income,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Expense => t!("Expense"),
            Kind::Income => t!("Income"),
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Category {
    pub id: u64,
    pub name: String,
    pub kind: Kind,
    pub color: [u8; 3],
    /// Monthly spending limit (0 = no limit).
    #[serde(default)]
    pub budget_cents: i64,
    /// First day of the month in which today's limit started to apply: from there on the
    /// leftover of each month accumulates.
    #[serde(default)]
    pub limit_since: Option<NaiveDate>,
    /// What was already accumulated when this limit started. Negative is excess to deduct.
    #[serde(default)]
    pub limit_carry: i64,
}

/// The limit of a category in a month, with what came from the previous ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub id: u64,
    pub name: String,
    pub color: [u8; 3],
    /// The amount of every month.
    pub monthly: i64,
    /// Leftover (or excess, if negative) of the previous months.
    pub leftover: i64,
    pub spent: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Status {
    Exceeded,
    /// More than 80% used.
    Safe,
    CanSpend,
}

impl Limit {
    pub fn total(&self) -> i64 {
        self.monthly + self.leftover
    }

    pub fn left_over(&self) -> i64 {
        self.total() - self.spent
    }

    pub fn status(&self) -> Status {
        if self.left_over() < 0 {
            Status::Exceeded
        } else if self.spent * 10 > self.total() * 8 || self.total() == 0 {
            Status::Safe
        } else {
            Status::CanSpend
        }
    }

    /// How much of the limit was used, from 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.total() <= 0 {
            1.0
        } else {
            (self.spent as f32 / self.total() as f32).clamp(0.0, 1.0)
        }
    }

    pub fn percent(&self) -> i64 {
        if self.total() <= 0 {
            100
        } else {
            (self.spent as f64 / self.total() as f64 * 100.0).round() as i64
        }
    }
}

fn first_of_month(ym: YearMonth) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(ym.0, ym.1, 1)
}

fn months_between(from: YearMonth, until_date: YearMonth) -> i64 {
    (until_date.0 as i64 * 12 + until_date.1 as i64) - (from.0 as i64 * 12 + from.1 as i64)
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Transaction {
    pub id: u64,
    pub date: NaiveDate,
    pub description: String,
    /// Always positive; the sign comes from `kind`.
    pub amount_cents: i64,
    pub kind: Kind,
    pub category_id: Option<u64>,
    #[serde(default)]
    pub payment: String,
    #[serde(default)]
    pub notes: String,
    /// Account the money left from / went to.
    #[serde(default)]
    pub account_id: Option<u64>,
    /// Bill (installment, invoice, subscription): `date` is the due date.
    #[serde(default)]
    pub is_bill: bool,
    /// Day the bill was paid. Only applies when `is_bill` is true.
    #[serde(default)]
    pub paid_on: Option<NaiveDate>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    Bank,
    Cash,
}

impl AccountKind {
    pub fn label(self) -> &'static str {
        match self {
            AccountKind::Bank => t!("Bank account"),
            AccountKind::Cash => t!("Cash in hand"),
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Account {
    pub id: u64,
    pub name: String,
    pub kind: AccountKind,
    pub color: [u8; 3],
}

/// Movement that is neither income nor expense: transfer between accounts
/// (both from and to set) or balance adjustment (only one side).
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Transfer {
    pub id: u64,
    pub date: NaiveDate,
    pub from: Option<u64>,
    pub to: Option<u64>,
    pub amount_cents: i64,
    /// Empty in what the app creates by itself: it shows in the language of the reader.
    #[serde(default)]
    pub description: String,
}

impl Transfer {
    /// Effect on the balance of an account.
    pub fn effect_on(&self, account: u64) -> i64 {
        let mut v = 0;
        if self.to == Some(account) {
            v += self.amount_cents;
        }
        if self.from == Some(account) {
            v -= self.amount_cents;
        }
        v
    }
    pub fn kind_label(&self) -> &'static str {
        if self.from.is_some() && self.to.is_some() {
            t!("Transfer")
        } else {
            t!("Balance adjustment")
        }
    }

    /// What the user wrote, or what it was.
    pub fn name(&self) -> String {
        let written = self.description.trim();
        if written.is_empty() { self.kind_label().into() } else { written.into() }
    }
}

impl Transaction {
    pub fn signed(&self) -> i64 {
        match self.kind {
            Kind::Income => self.amount_cents,
            Kind::Expense => -self.amount_cents,
        }
    }
    pub fn ym(&self) -> YearMonth {
        (self.date.year(), self.date.month())
    }

    /// Day the money moved. None = bill not paid yet.
    pub fn when(&self) -> Option<NaiveDate> {
        if self.is_bill {
            self.paid_on
        } else {
            Some(self.date)
        }
    }

    pub fn to_pay(&self) -> bool {
        self.is_bill && self.paid_on.is_none()
    }

    /// Only an expense can be a bill, and an expense with a future date always is.
    pub fn fix_bill(&mut self, today: NaiveDate) {
        if self.kind == Kind::Income {
            self.is_bill = false;
            self.paid_on = None;
        } else if !self.is_bill {
            self.paid_on = None;
            self.is_bill = self.date > today;
        }
    }
}

/// Bills added up (of one month or several).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Bills {
    pub installments: usize,
    pub open_count: usize,
    pub total: i64,
    pub paid: i64,
}

impl Bills {
    pub fn missing(&self) -> i64 {
        self.total - self.paid
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Data {
    #[serde(default)]
    pub version: u32,
    pub next_id: u64,
    pub categories: Vec<Category>,
    pub transactions: Vec<Transaction>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub transfers: Vec<Transfer>,
    /// Theme chosen in the sidebar (None = follows Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_mode: Option<bool>,
    /// Code of the currency in which amounts are written.
    #[serde(default = "brl")]
    pub currency: String,
    /// How much it takes for each mood of the mascot.
    #[serde(default = "default_goals")]
    pub goals: Goals,
}

fn default_goals() -> Goals {
    DEFAULT_GOALS
}

fn brl() -> String {
    "BRL".into()
}

/// Colors for new categories and accounts (design palette).
pub const PALETTE: [[u8; 3]; 16] = [
    [0x75, 0x66, 0xee],
    [0x25, 0xbb, 0xa5],
    [0xff, 0xb6, 0x50],
    [0xf6, 0x79, 0x94],
    [0x56, 0xa3, 0xf6],
    [0xad, 0x80, 0xef],
    [0x98, 0x92, 0xcd],
    [0x41, 0x8d, 0xc6],
    [0xce, 0x6d, 0xc0],
    [0xd5, 0x8d, 0x64],
    [0x8c, 0x99, 0xae],
    [0x1b, 0xb1, 0x84],
    [0x5a, 0x9a, 0xea],
    [0xd8, 0xaf, 0x2b],
    [0x65, 0xb3, 0xb8],
    [0xe0, 0x6c, 0x5a],
];

pub(crate) const BANK_COLOR: [u8; 3] = [0x77, 0x66, 0xee];
pub(crate) const CASH_COLOR: [u8; 3] = [0x21, 0xb6, 0x8b];

/// What a new user finds, in their language. The first 11 are for expenses.
pub(crate) const DEFAULT_CATEGORIES: [(&str, [u8; 3]); 15] = [
    (key!("Housing"), [0x75, 0x66, 0xee]),
    (key!("Groceries"), [0x25, 0xbb, 0xa5]),
    (key!("Eating out"), [0xad, 0x80, 0xef]),
    (key!("Transport"), [0xff, 0xb6, 0x50]),
    (key!("Household bills"), [0x98, 0x92, 0xcd]),
    (key!("Health"), [0x56, 0xa3, 0xf6]),
    (key!("Education"), [0x41, 0x8d, 0xc6]),
    (key!("Leisure"), [0xf6, 0x79, 0x94]),
    (key!("Subscriptions"), [0xce, 0x6d, 0xc0]),
    (key!("Shopping"), [0xd5, 0x8d, 0x64]),
    (key!("Other"), [0x8c, 0x99, 0xae]),
    (key!("Salary"), [0x1b, 0xb1, 0x84]),
    (key!("Freelance"), [0x5a, 0x9a, 0xea]),
    (key!("Investments"), [0xd8, 0xaf, 0x2b]),
    (key!("Other income"), [0x65, 0xb3, 0xb8]),
];

/// Words of bank statements that give the category away, without accents, in the languages
/// of the app. The first match wins, so "uber eats" comes before "uber". A space marks the
/// edge of a word.
#[rustfmt::skip]
const KEYWORDS: &[(&str, &[&str])] = &[
    ("Subscriptions", &["netflix", "spotify", "prime video", "amazon prime", "disney", " hbo", "max.com", "youtube", "apple.com", "google one", "deezer", "globoplay", "crunchyroll"]),
    ("Shopping", &["amazon", "mercadolivre", "mercado livre", "mercadolibre", "shopee", "magalu", "aliexpress", "shein", "americanas", "renner", "riachuelo", " ebay", " ikea", "zalando", "trendyol", "wildberries", " ozon", "rozetka", "rakuten", "taobao", "淘宝", "京东"]),
    ("Groceries", &["mercado", "supermerc", "supermarket", "supermarkt", "supermarche", "grocer", "carrefour", " assai", "atacad", "pao de acucar", "hortifruti", "sacolao", "padaria", "panaderia", "walmart", "costco", "kroger", "tesco", " lidl", " aldi", " rewe", "edeka", "auchan", "conad", "esselunga", "migros", " bim ", "супермаркет", "продукты", "продукти", "пятерочка", "магнит", "сільпо", "スーパー", "イオン", "超市"]),
    ("Eating out", &["ifood", "restaurant", "ristorante", "restoran", "lanchonete", "burger", "pizza", "mcdonald", " bar ", " cafe", "coffee", "starbucks", "rappi", "uber eats", "doordash", "deliveroo", "lieferando", "glovo", "yemeksepeti", "ресторан", "кафе", "レストラン", "カフェ", "餐厅", "外卖", "美团"]),
    ("Transport", &["uber", "99app", " 99 ", " taxi", " taksi", "cabify", " lyft", " bolt ", " posto ", "combust", "gasolin", " fuel", "tankstelle", "benzin", "shell", "ipiranga", "petrobras", "estacion", "parking", "parkplatz", "metro", "onibus", " bus ", " train ", "bilhete", "pedagio", "sem parar", "такси", "таксі", "бензин", "タクシー", "電車", "地铁", "滴滴", "加油"]),
    ("Household bills", &[" enel", "energia", "electric", " strom ", " light ", "cemig", "copel", "sabesp", " agua", " water ", "internet", " vivo ", " claro ", " tim ", " oi ", " net ", " gas ", "elektrik", "電気", "水道", "电费", "水费"]),
    ("Housing", &["aluguel", "alquiler", "condominio", " iptu", "imobili", " rent ", "mortgage", "hypothek", " miete", " loyer", "affitto", " kira ", "аренда", "оренда", "家賃", "房租"]),
    ("Health", &["farmacia", "pharmac", "apotheke", "eczane", "drogaria", "drogasil", " raia ", "pague menos", "hospital", "clinic", "laborat", "unimed", " amil ", "dentist", "аптека", "薬局", "病院", "药店", "医院"]),
    ("Education", &["escola", "escuela", "colegio", "faculdade", "universi", " curso", " course", " school", " schule", "scuola", " ecole", " okul", "udemy", "alura", "livraria", "школа", "学校"]),
    ("Leisure", &["cinema", " cine ", " kino", "ingresso", " show ", "concert", "steam", "playstation", " xbox", "nintendo", "viagem", " hotel", "airbnb", "booking", "кино", "кіно", "映画", "电影"]),
    ("Salary", &["salario", " salary", "salaire", "payroll", "gehalt", "stipendio", " maas ", "folha", "proventos", "зарплата", "給与", "給料", "工资"]),
    ("Investments", &["rendimento", "dividend", " juros", " interest ", "intereses", " zinsen", "resgate", " cdb", "tesouro", "дивиденды", "配当", "利息"]),
];

/// How something was paid. The code is what gets saved.
const PAYMENT_METHODS: [(&str, &str); 7] = [
    ("pix", "Pix"),
    ("credit_card", key!("Credit card")),
    ("debit_card", key!("Debit card")),
    ("cash", key!("Cash")),
    ("boleto", "Boleto"),
    ("transfer", key!("Bank transfer")),
    ("other", key!("Another way")),
];

/// The code of the methods the app offers.
pub fn payment_codes() -> impl Iterator<Item = &'static str> {
    PAYMENT_METHODS.iter().map(|p| p.0)
}

/// To show. What came from a spreadsheet and is not a known method stays as it is.
pub fn payment_name(code: &str) -> &str {
    PAYMENT_METHODS.iter().find(|p| p.0 == code).map_or(code, |p| tr(p.1))
}

/// The opposite: a name in any language becomes the code.
pub fn payment_code(name: &str) -> String {
    PAYMENT_METHODS.iter().find(|p| p.0 == name || is_translation(name, p.1)).map_or(name, |p| p.0).to_string()
}

pub fn without_accents(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ã' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'ı' => 'i',
            'ó' | 'ò' | 'õ' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ş' => 's',
            'ğ' => 'g',
            'ё' => 'е',
            o => o,
        })
        .collect()
}

impl Data {
    pub fn empty() -> Self {
        Data {
            version: VERSION,
            next_id: 1,
            categories: vec![],
            transactions: vec![],
            accounts: vec![],
            transfers: vec![],
            dark_mode: None,
            currency: brl(),
            goals: DEFAULT_GOALS,
        }
    }

    /// For who is starting: the usual categories and two accounts, in the current language.
    pub fn with_defaults() -> Self {
        let mut d = Data::empty();
        for (i, (name, color)) in DEFAULT_CATEGORIES.iter().enumerate() {
            let kind = if i < 11 { Kind::Expense } else { Kind::Income };
            d.add_category(tr(name), kind, *color, 0);
        }
        d.migrate();
        d
    }

    /// Brings data from old versions up to date, and makes sure there are accounts.
    pub fn migrate(&mut self) {
        self.goals = valid_goals(&self.goals);
        if self.accounts.is_empty() {
            let bank = self.add_account(t!("Bank"), AccountKind::Bank, BANK_COLOR);
            let cash = self.add_account(t!("Cash"), AccountKind::Cash, CASH_COLOR);
            for t in self.transactions.iter_mut().filter(|t| t.account_id.is_none()) {
                t.account_id = Some(if t.payment == "cash" { cash } else { bank });
            }
        }
        crate::legacy::upgrade(self);
        self.version = VERSION;
    }

    /// Unique number even with several devices creating at the same time, without asking
    /// the database: current milliseconds + 20 random bits. It grows over time, so
    /// it still sorts the transactions of the same day.
    pub fn new_id(&mut self) -> u64 {
        use std::hash::{BuildHasher, Hasher};
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let lottery = std::collections::hash_map::RandomState::new().build_hasher().finish() & 0xF_FFFF;
        let now = (ms << 20) | lottery;
        // With a clock behind the one of another device, the random part still applies:
        // without it, two late devices would create the same number.
        let id = if now >= self.next_id { now } else { self.next_id + lottery };
        self.next_id = id + 1;
        id
    }

    /// Makes sure the next numbers are above all the existing ones.
    pub fn fix_next_id(&mut self) {
        let max = (self.categories.iter().map(|x| x.id))
            .chain(self.accounts.iter().map(|x| x.id))
            .chain(self.transactions.iter().map(|x| x.id))
            .chain(self.transfers.iter().map(|x| x.id))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(max + 1);
    }

    pub fn add_account(&mut self, name: &str, kind: AccountKind, color: [u8; 3]) -> u64 {
        let id = self.new_id();
        self.accounts.push(Account { id, name: name.to_string(), kind, color });
        id
    }

    pub fn account(&self, id: Option<u64>) -> Option<&Account> {
        id.and_then(|id| self.accounts.iter().find(|a| a.id == id))
    }

    pub fn account_name(&self, id: Option<u64>) -> String {
        self.account(id).map(|a| a.name.clone()).unwrap_or_else(|| t!("No account").into())
    }

    pub fn account_color(&self, id: Option<u64>) -> [u8; 3] {
        self.account(id).map(|a| a.color).unwrap_or([110, 110, 110])
    }

    pub fn default_account(&self) -> Option<u64> {
        self.accounts
            .iter()
            .find(|a| a.kind == AccountKind::Bank)
            .or(self.accounts.first())
            .map(|a| a.id)
    }

    pub fn cash_account(&self) -> Option<u64> {
        self.accounts.iter().find(|a| a.kind == AccountKind::Cash).map(|a| a.id)
    }

    pub fn find_account(&self, name: &str) -> Option<u64> {
        let n = without_accents(name.trim());
        self.accounts.iter().find(|a| without_accents(&a.name) == n).map(|a| a.id)
    }

    /// Balance of an account up to a date (inclusive).
    pub fn account_balance(&self, id: u64, until: NaiveDate) -> i64 {
        let tx: i64 = self
            .transactions
            .iter()
            .filter(|t| t.account_id == Some(id) && t.when().is_some_and(|d| d <= until))
            .map(|t| t.signed())
            .sum();
        let tr: i64 = self.transfers.iter().filter(|t| t.date <= until).map(|t| t.effect_on(id)).sum();
        tx + tr
    }

    pub fn account_has_movements(&self, id: u64) -> bool {
        self.transactions.iter().any(|t| t.account_id == Some(id))
            || self.transfers.iter().any(|t| t.from == Some(id) || t.to == Some(id))
    }

    pub fn add_category(&mut self, name: &str, kind: Kind, color: [u8; 3], budget_cents: i64) -> u64 {
        let id = self.new_id();
        self.categories.push(Category { id, name: name.to_string(), kind, color, budget_cents, limit_since: None, limit_carry: 0 });
        id
    }

    pub fn next_color(&self) -> [u8; 3] {
        PALETTE[self.categories.len() % PALETTE.len()]
    }

    pub fn category(&self, id: Option<u64>) -> Option<&Category> {
        id.and_then(|id| self.categories.iter().find(|c| c.id == id))
    }

    pub fn category_name(&self, id: Option<u64>) -> String {
        self.category(id).map(|c| c.name.clone()).unwrap_or_else(|| t!("No category").into())
    }

    pub fn category_color(&self, id: Option<u64>) -> [u8; 3] {
        self.category(id).map(|c| c.color).unwrap_or([110, 110, 110])
    }

    pub fn first_category(&self, kind: Kind) -> Option<u64> {
        self.categories.iter().find(|c| c.kind == kind).map(|c| c.id)
    }

    pub fn find_category(&self, name: &str, kind: Kind) -> Option<u64> {
        let n = without_accents(name.trim());
        self.categories
            .iter()
            .find(|c| c.kind == kind && without_accents(&c.name) == n)
            .map(|c| c.id)
    }

    /// Tries to guess the category from the history and from keywords.
    pub fn guess_category(&self, description: &str, kind: Kind) -> Option<u64> {
        let desc = without_accents(description.trim());
        let before = self.transactions.iter().rev().find(|t| t.kind == kind && t.category_id.is_some() && without_accents(&t.description) == desc);
        if let Some(t) = before {
            return t.category_id;
        }
        let words = format!(" {desc} ");
        let guess = KEYWORDS.iter().filter(|k| k.1.iter().any(|w| words.contains(w))).find_map(|k| self.default_category(k.0, kind));
        guess.or_else(|| match kind {
            Kind::Expense => self.default_category("Other", kind),
            Kind::Income => self.default_category("Other income", kind),
        })
    }

    /// One of the categories of `with_defaults`, whatever the language it was created in.
    pub fn default_category(&self, english: &str, kind: Kind) -> Option<u64> {
        self.categories.iter().find(|c| c.kind == kind && is_translation(&c.name, english)).map(|c| c.id)
    }

    fn sum_bills(&self, filter: impl Fn(&Transaction) -> bool) -> Bills {
        let mut f = Bills::default();
        for t in self.transactions.iter().filter(|t| t.is_bill && filter(t)) {
            f.installments += 1;
            f.total += t.amount_cents;
            if t.to_pay() {
                f.open_count += 1;
            } else {
                f.paid += t.amount_cents;
            }
        }
        f
    }

    pub fn bills_in(&self, ym: YearMonth) -> Bills {
        self.sum_bills(|t| t.ym() == ym)
    }

    /// Unpaid bills that were due in previous months.
    pub fn overdue(&self, before_date: YearMonth) -> Bills {
        self.sum_bills(|t| t.to_pay() && t.ym() < before_date)
    }

    /// Everything still to be paid.
    pub fn committed(&self) -> Bills {
        self.sum_bills(|t| t.to_pay())
    }

    /// Money in cash or in the bank, adding up the accounts of the same kind.
    pub fn balance_by_kind(&self, kind: AccountKind, until_date: NaiveDate) -> i64 {
        self.accounts.iter().filter(|a| a.kind == kind).map(|a| self.account_balance(a.id, until_date)).sum()
    }

    pub fn month_totals(&self, ym: YearMonth) -> (i64, i64) {
        let mut inc = 0;
        let mut exp = 0;
        for t in self.transactions.iter().filter(|t| t.ym() == ym) {
            match t.kind {
                Kind::Income => inc += t.amount_cents,
                Kind::Expense => exp += t.amount_cents,
            }
        }
        (inc, exp)
    }

    /// The categories with a limit in `ym`, with the leftover accumulated up to the previous month.
    /// Counts everything of the month, paid or unpaid.
    pub fn limits(&self, ym: YearMonth) -> Vec<Limit> {
        let mut list: Vec<Limit> = Vec::new();
        let mut since: HashMap<u64, (usize, YearMonth)> = HashMap::new();
        for c in self.categories.iter().filter(|c| c.kind == Kind::Expense && c.budget_cents > 0) {
            let start = c.limit_since.map_or(ym, |d| (d.year(), d.month()));
            let months = months_between(start, ym);
            let leftover = if months < 0 || c.limit_since.is_none() { 0 } else { c.limit_carry + months * c.budget_cents };
            since.insert(c.id, (list.len(), start));
            list.push(Limit { id: c.id, name: c.name.clone(), color: c.color, monthly: c.budget_cents, leftover, spent: 0 });
        }
        for t in self.transactions.iter().filter(|t| t.kind == Kind::Expense) {
            let Some((i, start)) = t.category_id.and_then(|id| since.get(&id)) else { continue };
            let m = t.ym();
            if m == ym {
                list[*i].spent += t.amount_cents;
            } else if m >= *start && m < ym {
                list[*i].leftover -= t.amount_cents;
            }
        }
        list
    }

    /// Changes the monthly limit from `month` on. The leftover of the previous months still
    /// applies, counted with the limit they had.
    pub fn set_limit(&mut self, id: u64, monthly: i64, month: YearMonth) {
        let leftover = self.limits(month).iter().find(|l| l.id == id).map_or(0, |l| l.leftover);
        let Some(c) = self.categories.iter_mut().find(|c| c.id == id) else { return };
        if c.budget_cents == monthly && (monthly == 0 || c.limit_since.is_some()) {
            return;
        }
        c.budget_cents = monthly;
        (c.limit_since, c.limit_carry) = if monthly > 0 { (first_of_month(month), leftover) } else { (None, 0) };
    }

    /// Forgets what was left or exceeded in the previous months.
    pub fn reset_carry(&mut self, id: u64, month: YearMonth) {
        if let Some(c) = self.categories.iter_mut().find(|c| c.id == id && c.budget_cents > 0) {
            (c.limit_since, c.limit_carry) = (first_of_month(month), 0);
        }
    }

    /// Limits from before the leftover existed start to accumulate in `month`.
    pub fn start_limits(&mut self, month: YearMonth) {
        for c in self.categories.iter_mut().filter(|c| c.budget_cents > 0 && c.limit_since.is_none()) {
            c.limit_since = first_of_month(month);
        }
    }

    /// Expenses of the month added up by category, from largest to smallest.
    pub fn expenses_by_category(&self, ym: YearMonth) -> Vec<(Option<u64>, i64)> {
        let mut map: HashMap<Option<u64>, i64> = HashMap::new();
        for t in self.transactions.iter().filter(|t| t.ym() == ym && t.kind == Kind::Expense) {
            *map.entry(t.category_id).or_default() += t.amount_cents;
        }
        let mut v: Vec<_> = map.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    }

    pub fn balance_until(&self, date: NaiveDate) -> i64 {
        let tx: i64 = self.transactions.iter().filter(|t| t.when().is_some_and(|d| d <= date)).map(|t| t.signed()).sum();
        // transfers between accounts cancel out; only balance adjustments change the total
        let adj: i64 = self
            .transfers
            .iter()
            .filter(|t| t.date <= date)
            .map(|t| match (t.from, t.to) {
                (None, Some(_)) => t.amount_cents,
                (Some(_), None) => -t.amount_cents,
                _ => 0,
            })
            .sum();
        tx + adj
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::with_language;

    fn day(d: i64) -> NaiveDate {
        chrono::Local::now().date_naive() + chrono::Duration::days(d)
    }

    #[test]
    fn devices_with_late_clocks_do_not_repeat_ids() {
        let mut pc = Data::empty();
        pc.next_id = pc.new_id() + (60_000 << 20); // the PC is one minute ahead
        let (mut a, mut b) = (pc.clone(), pc.clone());
        let from_a: std::collections::HashSet<u64> = (0..20).map(|_| a.new_id()).collect();
        let from_b: std::collections::HashSet<u64> = (0..20).map(|_| b.new_id()).collect();
        assert_eq!((from_a.len(), from_b.len()), (20, 20));
        assert!(from_a.intersection(&from_b).count() <= 1, "a real draw almost never repeats");
        assert!(from_a.iter().all(|i| *i >= pc.next_id));
    }

    fn expense(d: &mut Data, desc: &str, date: NaiveDate, amount: i64) -> usize {
        let id = d.new_id();
        let account_id = d.default_account();
        d.transactions.push(Transaction {
            id,
            date,
            description: desc.into(),
            amount_cents: amount,
            kind: Kind::Expense,
            category_id: None,
            payment: String::new(),
            notes: String::new(),
            account_id,
            is_bill: false,
            paid_on: None,
        });
        d.transactions.len() - 1
    }

    #[test]
    fn leftover_limit_moves_to_the_next_month() {
        let mut d = Data::with_defaults();
        let groceries = d.find_category("Groceries", Kind::Expense).unwrap();
        let month = |m: u32| (2027, m);
        let to_spend = |d: &mut Data, m: u32, amount: i64| {
            let i = expense(d, "shopping", NaiveDate::from_ymd_opt(2027, m, 15).unwrap(), amount);
            d.transactions[i].category_id = Some(groceries);
        };
        let view = |d: &Data, m: u32| {
            let l = d.limits(month(m));
            assert_eq!(l.len(), 1);
            (l[0].leftover, l[0].total(), l[0].left_over(), l[0].status())
        };
        to_spend(&mut d, 1, 500_00); // before the limit existed: does not count
        d.set_limit(groceries, 1200_00, month(2));
        assert_eq!(view(&d, 2), (0, 1200_00, 1200_00, Status::CanSpend));
        assert_eq!(view(&d, 1).0, 0);

        // spent 900 of 1,200: 300 left for March
        to_spend(&mut d, 2, 900_00);
        assert_eq!(view(&d, 3), (300_00, 1500_00, 1500_00, Status::CanSpend));
        // exceeded March's total by 100: April has 100 less
        to_spend(&mut d, 3, 1600_00);
        assert_eq!(view(&d, 3), (300_00, 1500_00, -100_00, Status::Exceeded));
        assert_eq!(view(&d, 4).1, 1100_00);
        to_spend(&mut d, 4, 900_00);
        assert_eq!(view(&d, 4).3, Status::Safe);
        assert_eq!(view(&d, 5).0, 200_00, "adds up from month to month");
        assert_eq!(view(&d, 7).0, 200_00 + 2 * 1200_00, "months without expenses add the whole limit");

        // changing the limit in May does not redo the math of the past
        d.set_limit(groceries, 1000_00, month(5));
        assert_eq!(view(&d, 5), (200_00, 1200_00, 1200_00, Status::CanSpend));
        assert_eq!(view(&d, 6).0, 1200_00);
        // saving the same amount again changes nothing
        let before = d.categories.clone();
        d.set_limit(groceries, 1000_00, month(6));
        assert_eq!(d.categories, before);

        d.reset_carry(groceries, month(5));
        assert_eq!(view(&d, 5).0, 0);
        d.set_limit(groceries, 0, month(5));
        assert!(d.limits(month(5)).is_empty() && d.category(Some(groceries)).unwrap().limit_since.is_none());

        // a limit from a previous version of the app starts to accumulate now
        d.categories.iter_mut().find(|c| c.id == groceries).unwrap().budget_cents = 100_00;
        assert_eq!(view(&d, 9).0, 0);
        d.start_limits(month(9));
        assert_eq!(view(&d, 10).0, 100_00);
    }

    #[test]
    fn bill_only_leaves_the_balance_when_paid() {
        let mut d = Data::with_defaults();
        let i = expense(&mut d, "electricity", day(40), 5000);
        d.transactions[i].fix_bill(day(0));
        assert!(d.transactions[i].to_pay());
        assert_eq!(d.balance_until(day(90)), 0, "due is not paid");
        d.transactions[i].paid_on = Some(day(0));
        assert_eq!(d.balance_until(day(0)), -5000, "paid early leaves today");
        assert_eq!(d.balance_by_kind(AccountKind::Bank, day(0)), -5000);
        let f = d.bills_in(d.transactions[i].ym());
        assert_eq!((f.installments, f.open_count, f.paid, f.missing()), (1, 0, 5000, 0));
        // became income: it is no longer a bill
        d.transactions[i].kind = Kind::Income;
        d.transactions[i].fix_bill(day(0));
        assert!(!d.transactions[i].is_bill && d.transactions[i].paid_on.is_none());
    }

    /// Someone who used the app in Portuguese and changed the language keeps their categories.
    #[test]
    fn guesses_the_category_in_any_language() {
        let mut d = with_language("pt", Data::with_defaults);
        assert_eq!((d.categories[1].name.as_str(), d.accounts[1].name.as_str()), ("Mercado", "Dinheiro"));
        let name = |d: &Data, text: &str, kind| d.category_name(d.guess_category(text, kind));
        for (text, category) in [("Uber Eats", "Alimentação fora"), ("UBER *TRIP", "Transporte"), ("Mercado Livre", "Compras"), ("Supermarket", "Mercado"), ("Rent", "Moradia"), ("current", "Outros"), ("家賃", "Moradia")] {
            assert_eq!(name(&d, text, Kind::Expense), category, "{text}");
        }
        assert_eq!(name(&d, "Payroll 12", Kind::Income), "Salário");
        let i = expense(&mut d, "Current", day(0), 5);
        d.transactions[i].category_id = d.find_category("Saude", Kind::Expense);
        assert_eq!(name(&d, "current", Kind::Expense), "Saúde", "what the user chose before wins");
    }

    #[test]
    fn payments_are_saved_as_codes() {
        for (name, code) in [("Cash", "cash"), ("Dinheiro", "cash"), ("cartão de crédito", "credit_card"), ("pix", "pix"), ("Cheque", "Cheque"), ("", "")] {
            assert_eq!(payment_code(name), code);
        }
        assert_eq!((payment_name("debit_card"), payment_name("Cheque")), ("Debit card", "Cheque"));
    }
}
