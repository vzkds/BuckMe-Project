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
        let month = month_in_text(self.month.1);
        match self.month.cmp(&self.current) {
            std::cmp::Ordering::Less if self.can_spend < 0 => t!("Over the plan in {month}", month = month),
            std::cmp::Ordering::Less => t!("Left over in {month}", month = month),
            std::cmp::Ordering::Equal => t!("I can still spend").into(),
            std::cmp::Ordering::Greater => t!("What I can spend in {month}", month = month),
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
            Base::OwnLimits => t!("from your limits"),
            Base::MonthPart => t!("from what came in this month"),
            Base::Cash => t!("from the money you have"),
        };
        if self.month < self.current {
            return i18n::capitalized(base);
        }
        if self.month > self.current {
            return if self.base == Base::MonthPart { t!("Set limits to plan this month") } else { t!("A forecast, from your limits") }.into();
        }
        if self.can_spend > 0 {
            let days = match self.days {
                1 => t!("Last day of the month").into(),
                n => t!("{amount} a day until {date}", amount = format_money(self.can_spend / n), date = format_day_month(last_day(self.month))),
            };
            return format!("{days} · {base}");
        }
        let amount = format_money(-self.can_spend);
        match (self.can_spend, self.base) {
            (0, _) => t!("Hold your spending until the month ends").into(),
            (_, Base::OwnLimits) => t!("You are {amount} over your limits", amount = amount),
            (_, Base::MonthPart) => t!("{amount} more went out than came in", amount = amount),
            (_, Base::Cash) => t!("{amount} missing to pay the bills of the month", amount = amount),
        }
    }

    /// What matters most about the month, from most to least urgent.
    pub fn phrases(&self) -> Vec<Phrase> {
        let mut v = Vec::new();
        let mut says = |tone_name, title: String, banknote: String, batch| v.push(Phrase { tone_name, title, banknote, batch });
        let in_current = self.month == self.current;
        let past = self.month < self.current;
        let month = month_in_text(self.month.1);
        let next = month_in_text(add_months(self.month, 1).1);

        if in_current && self.is_overdue > 0 {
            says(Tone::Bad, t!("You have an overdue bill").into(), t!("{amount} is past due and was not paid.", amount = format_money(self.is_overdue)), Batch::Bills);
        }
        let exceeded: Vec<&Limit> = self.limits.iter().filter(|l| l.status() == Status::Exceeded).collect();
        // the one that exceeded by the most money
        if let Some(l) = exceeded.iter().min_by_key(|l| l.left_over()) {
            let amount = format_money(-l.left_over());
            let banknote = match exceeded.len() - 1 {
                0 => t!("{amount} over, taken from the {month} limit.", amount = amount, month = next),
                n => tn!(n, "{amount} over. {n} other category also went over.", "{amount} over. {n} other categories also went over.", amount = amount),
            };
            says(Tone::Bad, t!("{name} went over the limit", name = l.name), banknote, Batch::CategoryName(Some(l.id)));
        }
        let balance = self.received - self.spent - self.missing;
        if self.received == 0 && self.spent + self.missing == 0 {
            says(Tone::Neutral, t!("Nothing recorded in {month}", month = month), t!("Click to see the transactions and start.").into(), Batch::Transactions);
        } else if self.received == 0 {
            let banknote = t!("{amount} went out or will go out.", amount = format_money(self.spent + self.missing));
            says(Tone::Neutral, t!("No income recorded").into(), banknote, Batch::Transactions);
        } else {
            let amount = format_money(balance.abs());
            let (tone, title, banknote) = match (balance < 0, self.missing > 0) {
                (true, true) => (Tone::Bad, t!("More went out than came in"), t!("{amount} more, counting the unpaid bills.", amount = amount)),
                (true, false) => (Tone::Bad, t!("More went out than came in"), t!("{amount} more.", amount = amount)),
                (false, unpaid) => (
                    Tone::Fine,
                    if past { t!("The month ended in the black") } else { t!("You are in the black") },
                    if unpaid { t!("{amount} more came in than goes out, counting the unpaid bills.", amount = amount) } else { t!("{amount} more came in than went out.", amount = amount) },
                ),
            };
            says(tone, title.into(), banknote, Batch::Transactions);
        }
        if self.limits.is_empty() {
            says(Tone::Neutral, t!("Set your limits").into(), t!("Say how much you want to spend on each thing and I keep an eye on it.").into(), Batch::OwnLimits);
        }
        if in_current {
            // using exactly the limit, as with rent, needs no warning
            if let Some(l) = self.limits.iter().find(|l| l.status() == Status::Safe && l.left_over() > 0) {
                let banknote = t!("Only {amount} left this month.", amount = format_money(l.left_over()));
                says(Tone::Safe, t!("Easy now: {name}", name = l.name), banknote, Batch::CategoryName(Some(l.id)));
            }
        }
        let leftover: i64 = self.limits.iter().map(|l| l.leftover).sum();
        if leftover > 0 && !past {
            says(Tone::Fine, t!("{amount} left over from before", amount = format_money(leftover)), t!("Already added to the {month} limits.", month = month), Batch::OwnLimits);
        }
        if let Some((id, name, amount)) = &self.max {
            let pct = (*amount as f64 / (self.spent + self.missing).max(1) as f64 * 100.0).round();
            says(Tone::Neutral, t!("{name} weighed the most", name = name), t!("{amount}, or {percent}% of all that went out.", amount = format_money(*amount), percent = pct), Batch::CategoryName(*id));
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
        assert!(r.can_spend == 0 && r.phrases()[0].title == "Nothing recorded in April");

        // without limits: what came in minus what went out
        add_entry(&mut d, Kind::Income, None, day(4, 1), 5000_00, false);
        add_entry(&mut d, Kind::Expense, None, day(4, 2), 1000_00, false);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.can_spend, r.base, r.days), (4000_00, Base::MonthPart, 10));
        assert_eq!(r.explanation(), "R$400.00 a day until 04/30 · from what came in this month");
        assert!(r.phrases().iter().any(|f| f.batch == Batch::OwnLimits));

        // with limits: what is left in them, with the leftover from March
        let groceries = d.find_category("Groceries", Kind::Expense);
        let leisure = d.find_category("Leisure", Kind::Expense);
        d.set_limit(groceries.unwrap(), 1000_00, (2027, 3));
        d.set_limit(leisure.unwrap(), 200_00, (2027, 4));
        add_entry(&mut d, Kind::Expense, groceries, day(3, 5), 700_00, false);
        add_entry(&mut d, Kind::Expense, groceries, day(4, 5), 500_00, false);
        add_entry(&mut d, Kind::Expense, leisure, day(4, 6), 250_00, false);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.can_spend, r.base), (800_00 - 50_00, Base::OwnLimits));
        assert_eq!(r.limits[0].name, "Leisure", "the exceeded one comes first");
        let f = r.phrases();
        assert_eq!((f[0].title.as_str(), f[0].tone_name), ("Leisure went over the limit", Tone::Bad));
        assert_eq!(f[0].banknote, "R$50.00 over, taken from the May limit.");
        assert!(f.iter().any(|f| f.title == "R$300.00 left over from before"));

        // an overdue bill comes before everything, and a big bill holds back what can be spent
        add_entry(&mut d, Kind::Expense, None, day(4, 10), 2400_00, true);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.i_have, r.missing, r.can_spend, r.base), (2550_00, 2400_00, 150_00, Base::Cash));
        assert_eq!(r.phrases()[0].batch, Batch::Bills);
        assert_eq!(r.received - r.spent - r.missing, 5000_00 - 1750_00 - 2400_00);

        add_entry(&mut d, Kind::Expense, None, day(4, 25), 500_00, true);
        let r = Summary::from(&d, (2027, 4), today);
        assert_eq!((r.amount(), r.explanation().as_str()), (0, "R$350.00 missing to pay the bills of the month"));

        // other months
        let r = Summary::from(&d, (2027, 3), today);
        // 300 from groceries plus the leisure limit, which had no spending in March yet
        assert_eq!((r.title().as_str(), r.amount(), r.explanation().as_str()), ("Left over in March", 500_00, "From your limits"));
        let r = Summary::from(&d, (2027, 5), today);
        assert_eq!((r.title().as_str(), r.amount()), ("What I can spend in May", 1800_00 + 150_00));
        for m in 1..=12 {
            let r = Summary::from(&d, (2027, m), today);
            assert!(!r.phrases().is_empty() && !r.explanation().is_empty());
        }
    }
}
