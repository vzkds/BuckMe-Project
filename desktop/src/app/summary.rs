//! The month in a few words: how much can still be spent and the Dashboard sentences.

use super::*;
use crate::model::{Limit, Status};

/// Where the "can still spend" number came from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Base {
    /// What is left, adding up the category limits.
    OwnLimits,
    /// No limits set: what came in minus what went out.
    MonthPart,
    /// The limits would allow more, but there is no money for it.
    Cash,
}

pub struct Summary {
    pub month: YearMonth,
    pub current: YearMonth,
    pub received: i64,
    /// Already spent.
    pub spent: i64,
    /// Unpaid bills of the month.
    pub missing: i64,
    /// Unpaid bills due before today, from any month.
    pub is_overdue: i64,
    pub i_have: i64,
    /// Negative: already exceeded.
    pub can_spend: i64,
    pub base: Base,
    /// Days left in the current month, counting today.
    pub days: i64,
    /// First the exceeded ones, then the ones near the end.
    pub limits: Vec<Limit>,
    /// Category with the highest spending.
    max: Option<(Option<u64>, String, i64)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Fine,
    Safe,
    Bad,
    Neutral,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Batch {
    Bills,
    CategoryName(Option<u64>),
    OwnLimits,
    Transactions,
}

pub struct Phrase {
    pub tone_name: Tone,
    pub title: String,
    pub banknote: String,
    pub batch: Batch,
}

fn month_title(ym: YearMonth) -> String {
    MONTHS[(ym.1 - 1) as usize].to_lowercase()
}

impl Summary {
    pub fn from(data: &Data, month: YearMonth, today: NaiveDate) -> Self {
        let current = (today.year(), today.month());
        let (received, expenses) = data.month_totals(month);
        let missing = data.bills_in(month).missing();
        let is_overdue = data.transactions.iter().filter(|t| t.to_pay() && t.date < today).map(|t| t.amount_cents).sum();
        let i_have = data.balance_until(today);
        let mut limits = data.limits(month);
        limits.sort_by(|a, b| a.status().cmp(&b.status()).then(b.fraction().total_cmp(&a.fraction())));
        let (mut can_spend, mut base) = if limits.is_empty() {
            (received - expenses, Base::MonthPart)
        } else {
            (limits.iter().map(|l| l.left_over()).sum(), Base::OwnLimits)
        };
        if month == current {
            // the money there is, minus the part already owed to bills
            let free = i_have - missing - data.overdue(month).missing();
            if free < can_spend {
                (can_spend, base) = (free, Base::Cash);
            }
        }
        let max = data.expenses_by_category(month).first().map(|(id, v)| (*id, data.category_name(*id), *v));
        Summary {
            month,
            current,
            received,
            spent: expenses - missing,
            missing,
            is_overdue,
            i_have,
            can_spend,
            base,
            days: if month == current { (last_day(month) - today).num_days() + 1 } else { 0 },
            limits,
            max,
        }
    }

    pub fn title(&self) -> String {
        let m = month_title(self.month);
        match self.month.cmp(&self.current) {
            std::cmp::Ordering::Less if self.can_spend < 0 => format!("Passei do planejado em {m}"),
            std::cmp::Ordering::Less => format!("Sobrou em {m}"),
            std::cmp::Ordering::Equal => "Ainda posso gastar".into(),
            std::cmp::Ordering::Greater => format!("Vou poder gastar em {m}"),
        }
    }

    /// The big number: in the current and next months it is never negative.
    pub fn amount(&self) -> i64 {
        if self.month < self.current {
            self.can_spend.abs()
        } else {
            self.can_spend.max(0)
        }
    }

    pub fn explanation(&self) -> String {
        let base = match self.base {
            Base::OwnLimits => "pelos seus limites",
            Base::MonthPart => "do que entrou no mês",
            Base::Cash => "com o dinheiro que você tem",
        };
        if self.month < self.current {
            return format!("{}{}", base[..1].to_uppercase(), &base[1..]);
        }
        if self.month > self.current {
            return if self.base == Base::MonthPart { "Defina limites para planejar este mês".into() } else { "Previsão, pelos seus limites".into() };
        }
        if self.can_spend > 0 {
            let day = last_day(self.month).day();
            return match self.days {
                1 => format!("Último dia do mês, {base}"),
                n => format!("{} por dia até o dia {day}, {base}", format_money(self.can_spend / n)),
            };
        }
        match (self.can_spend, self.base) {
            (0, _) => "Segure os gastos até o mês acabar".into(),
            (v, Base::OwnLimits) => format!("Você já passou {} dos seus limites", format_money(-v)),
            (v, Base::MonthPart) => format!("Já saiu {} a mais do que entrou", format_money(-v)),
            (v, Base::Cash) => format!("Faltam {} para pagar as contas do mês", format_money(-v)),
        }
    }

    /// What matters most about the month, from most to least urgent.
    pub fn phrases(&self) -> Vec<Phrase> {
        let mut v = Vec::new();
        let mut says = |tone_name, title: String, banknote: String, batch| v.push(Phrase { tone_name, title, banknote, batch });
        let in_current = self.month == self.current;
        let past = self.month < self.current;
        let next = month_title(add_months(self.month, 1));

        if in_current && self.is_overdue > 0 {
            says(Tone::Bad, "Tem conta atrasada".into(), format!("{} já venceram e não foram pagos.", format_money(self.is_overdue)), Batch::Bills);
        }
        let exceeded: Vec<&Limit> = self.limits.iter().filter(|l| l.status() == Status::Exceeded).collect();
        // the one that exceeded by the most money
        if let Some(l) = exceeded.iter().min_by_key(|l| l.left_over()) {
            let rest = match exceeded.len() {
                1 => String::new(),
                2 => " Mais uma também passou.".into(),
                n => format!(" Outras {} também passaram.", n - 1),
            };
            let amount = format_money(-l.left_over());
            let banknote = if rest.is_empty() { format!("{amount} a mais, que saem do limite de {next}.") } else { format!("{amount} a mais.{rest}") };
            says(Tone::Bad, format!("{} passou do limite", l.name), banknote, Batch::CategoryName(Some(l.id)));
        }
        let balance = self.received - self.spent - self.missing;
        let with_accounts = if self.missing > 0 { ", contando o que falta pagar" } else { "" };
        if self.received == 0 && self.spent + self.missing == 0 {
            says(Tone::Neutral, format!("Nada lançado em {}", month_title(self.month)), "Clique para ver os lançamentos e começar.".into(), Batch::Transactions);
        } else if self.received == 0 {
            says(Tone::Neutral, "Nenhuma receita lançada".into(), format!("Já saíram ou vão sair {}.", format_money(self.spent + self.missing)), Batch::Transactions);
        } else if balance < 0 {
            says(Tone::Bad, "Saiu mais do que entrou".into(), format!("{} a mais{with_accounts}.", format_money(-balance)), Batch::Transactions);
        } else {
            let title = if past { "O mês fechou no azul" } else { "Você está no azul" };
            says(Tone::Fine, title.into(), format!("Entraram {} a mais do que saiu{with_accounts}.", format_money(balance)), Batch::Transactions);
        }
        if self.limits.is_empty() {
            says(Tone::Neutral, "Defina seus limites".into(), "Diga quanto quer gastar em cada coisa e eu acompanho.".into(), Batch::OwnLimits);
        }
        if in_current {
            // using exactly the limit, as with rent, needs no warning
            if let Some(l) = self.limits.iter().find(|l| l.status() == Status::Safe && l.left_over() > 0) {
                let banknote = format!("Restam só {} neste mês.", format_money(l.left_over()));
                says(Tone::Safe, format!("Vá com calma: {}", l.name), banknote, Batch::CategoryName(Some(l.id)));
            }
        }
        let leftover: i64 = self.limits.iter().map(|l| l.leftover).sum();
        if leftover > 0 && !past {
            says(Tone::Fine, format!("Sobraram {} de antes", format_money(leftover)), format!("Já estão somados nos limites de {}.", month_title(self.month)), Batch::OwnLimits);
        }
        if let Some((id, name, amount)) = &self.max {
            let pct = (*amount as f64 / (self.spent + self.missing).max(1) as f64 * 100.0).round();
            says(Tone::Neutral, format!("{name} foi o que mais pesou"), format!("{}, ou {pct:.0}% de tudo o que saiu.", format_money(*amount)), Batch::CategoryName(*id));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, d).unwrap()
    }

    fn add_entry(d: &mut Data, kind: Kind, cat: Option<u64>, date: NaiveDate, amount: i64, is_bill: bool) {
        let (id, account_id) = (d.new_id(), d.default_account());
        d.transactions.push(Transaction {
            id,
            date,
            description: "x".into(),
            amount_cents: amount,
            kind,
            category_id: cat,
            payment: String::new(),
            notes: String::new(),
            account_id,
            is_bill,
            paid_on: None,
        });
    }

    #[test]
    fn how_much_can_i_still_spend() {
        let mut d = Data::with_defaults();
        let today = day(4, 21); // 10 days left
        let r = Summary::from(&d, (2027, 4), today);
        assert!(r.can_spend == 0 && r.phrases()[0].title == "Nada lançado em abril");

        // without limits: what came in minus what went out
        add_entry(&mut d, Kind::Income, None, day(4, 1), 5000_00, false);
        add_entry(&mut d, Kind::Expense, None, day(4, 2), 1000_00, false);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.can_spend, r.base, r.days), (4000_00, Base::MonthPart, 10));
        assert_eq!(r.explanation(), "R$ 400,00 por dia até o dia 30, do que entrou no mês");
        assert!(r.phrases().iter().any(|f| f.batch == Batch::OwnLimits));

        // with limits: what is left in them, with the leftover from March
        let groceries = d.find_category("Mercado", Kind::Expense);
        let leisure = d.find_category("Lazer", Kind::Expense);
        d.set_limit(groceries.unwrap(), 1000_00, (2027, 3));
        d.set_limit(leisure.unwrap(), 200_00, (2027, 4));
        add_entry(&mut d, Kind::Expense, groceries, day(3, 5), 700_00, false);
        add_entry(&mut d, Kind::Expense, groceries, day(4, 5), 500_00, false);
        add_entry(&mut d, Kind::Expense, leisure, day(4, 6), 250_00, false);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.can_spend, r.base), (800_00 - 50_00, Base::OwnLimits));
        assert_eq!(r.limits[0].name, "Lazer", "quem passou vem primeiro");
        let f = r.phrases();
        assert_eq!((f[0].title.as_str(), f[0].tone_name), ("Lazer passou do limite", Tone::Bad));
        assert_eq!(f[0].banknote, "R$ 50,00 a mais, que saem do limite de maio.");
        assert!(f.iter().any(|f| f.title == "Sobraram R$ 300,00 de antes"));

        // an overdue bill comes before everything, and a big bill holds back what can be spent
        add_entry(&mut d, Kind::Expense, None, day(4, 10), 2400_00, true);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.i_have, r.missing, r.can_spend, r.base), (2550_00, 2400_00, 150_00, Base::Cash));
        assert_eq!(r.phrases()[0].batch, Batch::Bills);
        assert_eq!(r.received - r.spent - r.missing, 5000_00 - 1750_00 - 2400_00);

        add_entry(&mut d, Kind::Expense, None, day(4, 25), 500_00, true);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.amount(), r.explanation().as_str()), (0, "Faltam R$ 350,00 para pagar as contas do mês"));

        // other months
        let r = Summary::from(&d, (2027, 3), today);
        // 300 from groceries plus the leisure limit, which had no spending in March yet
        assert_eq!((r.title().as_str(), r.amount(), r.explanation().as_str()), ("Sobrou em março", 500_00, "Pelos seus limites"));
        let r = Summary::from(&d, (2027, 5), today);
        assert_eq!((r.title().as_str(), r.amount()), ("Vou poder gastar em maio", 1800_00 + 150_00));
        for m in 1..=12 {
            let r = Summary::from(&d, (2027, m), today);
            assert!(!r.phrases().is_empty() && !r.explanation().is_empty());
        }
    }
}
