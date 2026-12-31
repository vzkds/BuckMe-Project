//! App data (categories and transactions) and how it is saved.

use crate::mood::{valid_goals, Goals, DEFAULT_GOALS};
use crate::util::YearMonth;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub enum Kind {
    #[serde(rename = "Despesa")]
    Expense,
    #[serde(rename = "Receita")]
    Income,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Expense => "Despesa",
            Kind::Income => "Receita",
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
    #[serde(rename = "limite_desde")]
    pub limit_since: Option<NaiveDate>,
    /// What was already accumulated when this limit started. Negative is excess to deduct.
    #[serde(default)]
    #[serde(rename = "limite_sobra")]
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
    #[serde(rename = "fatura")]
    pub is_bill: bool,
    /// Day the bill was paid. Only applies when `is_bill` is true.
    #[serde(default)]
    #[serde(rename = "pago_em")]
    pub paid_on: Option<NaiveDate>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub enum AccountKind {
    #[serde(rename = "Banco")]
    Bank,
    #[serde(rename = "Dinheiro")]
    Cash,
}

impl AccountKind {
    pub fn label(self) -> &'static str {
        match self {
            AccountKind::Bank => "Conta no banco",
            AccountKind::Cash => "Dinheiro em mão",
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
            "Transferência"
        } else {
            "Ajuste de saldo"
        }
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

/// "Notebook (3/10)": description numbered when repeating over the next months.
fn is_installment(desc: &str) -> bool {
    let Some((_, end)) = desc.trim_end().rsplit_once('(') else { return false };
    let Some((a, b)) = end.strip_suffix(')').and_then(|x| x.split_once('/')) else { return false };
    matches!((a.parse::<u32>(), b.parse::<u32>()), (Ok(a), Ok(b)) if a >= 1 && a <= b && b > 1)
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
    #[serde(rename = "moeda")]
    pub currency: String,
    /// How much it takes for each mood of the mascot.
    #[serde(default = "default_goals")]
    #[serde(rename = "metas")]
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

/// Colors of the default categories: (name, old color, design color).
const DEFAULT_COLORS: [(&str, [u8; 3], [u8; 3]); 15] = [
    ("Moradia", [92, 107, 192], [0x75, 0x66, 0xee]),
    ("Mercado", [102, 187, 106], [0x25, 0xbb, 0xa5]),
    ("Alimentação fora", [255, 167, 38], [0xad, 0x80, 0xef]),
    ("Transporte", [41, 182, 246], [0xff, 0xb6, 0x50]),
    ("Contas da casa", [255, 213, 79], [0x98, 0x92, 0xcd]),
    ("Saúde", [239, 83, 80], [0x56, 0xa3, 0xf6]),
    ("Educação", [126, 87, 194], [0x41, 0x8d, 0xc6]),
    ("Lazer", [236, 64, 122], [0xf6, 0x79, 0x94]),
    ("Assinaturas", [171, 71, 188], [0xce, 0x6d, 0xc0]),
    ("Compras", [0, 172, 193], [0xd5, 0x8d, 0x64]),
    ("Outros", [120, 144, 156], [0x8c, 0x99, 0xae]),
    ("Salário", [102, 187, 106], [0x1b, 0xb1, 0x84]),
    ("Freelance", [38, 166, 154], [0x5a, 0x9a, 0xea]),
    ("Investimentos", [212, 225, 87], [0xd8, 0xaf, 0x2b]),
    ("Outras receitas", [156, 204, 101], [0x65, 0xb3, 0xb8]),
];

const OLD_BANK_COLOR: [u8; 3] = [66, 165, 245];
const OLD_CASH_COLOR: [u8; 3] = [102, 187, 106];
const BANK_COLOR: [u8; 3] = [0x77, 0x66, 0xee];
const CASH_COLOR: [u8; 3] = [0x21, 0xb6, 0x8b];

/// Keywords used to guess the category when importing statements.
const KEYWORDS: &[(&str, &[&str])] = &[
    ("Mercado", &["mercado", "supermerc", "carrefour", "assai", "atacad", "pao de acucar", "hortifruti", "sacolao", "padaria"]),
    ("Alimentação fora", &["ifood", "restaurante", "lanchonete", "burger", "pizza", "mcdonald", "bar ", "cafe", "rappi"]),
    ("Transporte", &["uber", "99app", "99 ", "posto", "combust", "shell", "ipiranga", "petrobras", "estacion", "metro", "onibus", "bilhete", "pedagio", "sem parar"]),
    ("Contas da casa", &["enel", "energia", "light", "cemig", "copel", "sabesp", "agua", "internet", "vivo", "claro", "tim ", "oi ", "net ", "gas "]),
    ("Moradia", &["aluguel", "condominio", "iptu", "imobili"]),
    ("Saúde", &["farmacia", "drogaria", "drogasil", "raia", "pague menos", "hospital", "clinica", "laborat", "unimed", "amil", "dentista"]),
    ("Educação", &["escola", "faculdade", "curso", "udemy", "alura", "livraria"]),
    ("Assinaturas", &["netflix", "spotify", "prime video", "amazon prime", "disney", "hbo", "max.com", "youtube", "apple.com", "google one", "deezer", "globoplay"]),
    ("Lazer", &["cinema", "ingresso", "show", "steam", "playstation", "xbox", "viagem", "hotel", "airbnb"]),
    ("Compras", &["amazon", "mercadolivre", "mercado livre", "shopee", "magalu", "aliexpress", "shein", "americanas", "renner", "riachuelo"]),
    ("Salário", &["salario", "folha", "pagamento de salario", "proventos"]),
    ("Investimentos", &["rendimento", "dividendo", "juros", "resgate", "cdb", "tesouro"]),
];

pub fn without_accents(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ã' | 'â' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'õ' | 'ô' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            o => o,
        })
        .collect()
}

impl Data {
    pub fn empty() -> Self {
        Data {
            version: 4,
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

    pub fn with_defaults() -> Self {
        let mut d = Data::empty();
        for (i, (name, _, color)) in DEFAULT_COLORS.iter().enumerate() {
            let kind = if i < 11 { Kind::Expense } else { Kind::Income };
            d.add_category(name, kind, *color, 0);
        }
        d.migrate();
        d
    }

    /// Updates data from old versions: creates the default accounts and puts
    /// the old transactions in them (cash payments go to the cash account).
    pub fn migrate(&mut self) {
        self.goals = valid_goals(&self.goals);
        if self.accounts.is_empty() {
            let bank = self.add_account("Banco", AccountKind::Bank, BANK_COLOR);
            let cash_id = self.add_account("Dinheiro", AccountKind::Cash, CASH_COLOR);
            for t in self.transactions.iter_mut().filter(|t| t.account_id.is_none()) {
                t.account_id = Some(if t.payment == "Dinheiro" { cash_id } else { bank });
            }
        }
        if self.version < 3 {
            // New look: replaces only the default colors the user never changed.
            for c in self.categories.iter_mut() {
                if let Some((_, _, new)) = DEFAULT_COLORS.iter().find(|(n, old, _)| *n == c.name && *old == c.color) {
                    c.color = *new;
                }
            }
            for a in self.accounts.iter_mut() {
                if a.name == "Banco" && a.color == OLD_BANK_COLOR {
                    a.color = BANK_COLOR;
                }
                if a.name == "Dinheiro" && a.color == OLD_CASH_COLOR {
                    a.color = CASH_COLOR;
                }
            }
        }
        if self.version < 4 {
            // The "already paid" mark arrived: installments and future expenses become bills.
            // The ones already due count as paid, so today's balance does not change.
            let today = chrono::Local::now().date_naive();
            for t in self.transactions.iter_mut().filter(|t| t.kind == Kind::Expense) {
                if t.date > today || is_installment(&t.description) {
                    t.is_bill = true;
                    t.paid_on = (t.date <= today).then_some(t.date);
                }
            }
            // New lilac look; dark mode stays on the sidebar button.
            self.dark_mode = Some(false);
        }
        self.version = 4;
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
        self.account(id).map(|a| a.name.clone()).unwrap_or_else(|| "Sem conta".into())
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
        self.category(id).map(|c| c.name.clone()).unwrap_or_else(|| "Sem categoria".into())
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
        if let Some(t) = self
            .transactions
            .iter()
            .rev()
            .find(|t| t.kind == kind && t.category_id.is_some() && without_accents(&t.description) == desc)
        {
            return t.category_id;
        }
        for (cat, words) in KEYWORDS {
            if words.iter().any(|w| desc.contains(w)) {
                if let Some(id) = self.find_category(cat, kind) {
                    return Some(id);
                }
            }
        }
        match kind {
            Kind::Expense => self.find_category("Outros", kind),
            Kind::Income => self.find_category("Outras receitas", kind),
        }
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
            let home = c.limit_since.map_or(ym, |d| (d.year(), d.month()));
            let months = months_between(home, ym);
            let leftover = if months < 0 || c.limit_since.is_none() { 0 } else { c.limit_carry + months * c.budget_cents };
            since.insert(c.id, (list.len(), home));
            list.push(Limit { id: c.id, name: c.name.clone(), color: c.color, monthly: c.budget_cents, leftover, spent: 0 });
        }
        for t in self.transactions.iter().filter(|t| t.kind == Kind::Expense) {
            let Some((i, home)) = t.category_id.and_then(|id| since.get(&id)) else { continue };
            let m = t.ym();
            if m == ym {
                list[*i].spent += t.amount_cents;
            } else if m >= *home && m < ym {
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

    pub fn load(path: &Path) -> io::Result<Data> {
        let text = fs::read_to_string(path)?;
        let mut d: Data =
            serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        d.migrate();
        Ok(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(from_a.intersection(&from_b).count() <= 1, "sorteio de verdade quase nunca repete");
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
        let groceries = d.find_category("Mercado", Kind::Expense).unwrap();
        let month = |m: u32| (2027, m);
        let to_spend = |d: &mut Data, m: u32, amount: i64| {
            let i = expense(d, "compra", NaiveDate::from_ymd_opt(2027, m, 15).unwrap(), amount);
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
        assert_eq!(view(&d, 5).0, 200_00, "acumula de um mês para outro");
        assert_eq!(view(&d, 7).0, 200_00 + 2 * 1200_00, "meses sem gasto somam o limite inteiro");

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
        let i = expense(&mut d, "luz", day(40), 5000);
        d.transactions[i].fix_bill(day(0));
        assert!(d.transactions[i].to_pay());
        assert_eq!(d.balance_until(day(90)), 0, "vencer não é pagar");
        d.transactions[i].paid_on = Some(day(0));
        assert_eq!(d.balance_until(day(0)), -5000, "paga adiantada sai hoje");
        assert_eq!(d.balance_by_kind(AccountKind::Bank, day(0)), -5000);
        let f = d.bills_in(d.transactions[i].ym());
        assert_eq!((f.installments, f.open_count, f.paid, f.missing()), (1, 0, 5000, 0));
        // became income: it is no longer a bill
        d.transactions[i].kind = Kind::Income;
        d.transactions[i].fix_bill(day(0));
        assert!(!d.transactions[i].is_bill && d.transactions[i].paid_on.is_none());
    }

    #[test]
    fn old_data_migrates_without_changing_the_balance() {
        let mut d = Data::with_defaults();
        expense(&mut d, "mercado", day(-3), 100);
        expense(&mut d, "tv (1/2)", day(-1), 200);
        expense(&mut d, "tv (2/2)", day(30), 200);
        d.version = 3;
        d.migrate();
        let v: Vec<_> = d.transactions.iter().map(|t| (t.is_bill, t.to_pay())).collect();
        assert_eq!(v, [(false, false), (true, false), (true, true)]);
        assert_eq!(d.balance_until(day(0)), -300);
        assert_eq!(d.committed().missing(), 200);
        for (s, ok) in [("a (2/10)", true), ("a (10/2)", false), ("a (1/1)", false), ("loja (centro)", false), ("24/12", false)] {
            assert_eq!(is_installment(s), ok, "{s}");
        }
    }
}
