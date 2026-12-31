//! What was done offline in online mode: when the connection is back, the app tells what
//! is waiting and asks before sending. A transaction with the same amount as another one
//! already in the database, on the same day or the next, asks for its own confirmation.

use crate::model::{Data, Transaction, Transfer};
use crate::sync::{Delta, DataDiff, Line};
use crate::t;
use crate::util::{format_date, money_text, signed_money_text};

/// A waiting change, ready to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub detail: String,
}

/// A local transaction that may be the same one already in the database.
#[derive(Clone, Debug, PartialEq)]
pub struct Suspect {
    pub mine: Transaction,
    pub same: Transaction,
}

#[derive(Clone, Debug)]
pub struct Relink {
    pub items: Vec<Item>,
    suspects: Vec<Suspect>,
    answered: usize,
    /// The ones the user said are repeated.
    duplicates: Vec<u64>,
}

fn amount(t: &Transaction) -> String {
    signed_money_text(t.signed())
}

fn collect_rows<T: Line>(items: &mut Vec<Item>, d: &Delta<T>, before: &[T], name: impl Fn(&T) -> String, detail: impl Fn(&T) -> String) {
    let item = |r: &T, change: &str| Item { name: name(r), detail: [detail(r).as_str(), change].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ") };
    items.extend(d.incoming.iter().map(|r| item(r, "")));
    items.extend(d.changed_rows.iter().map(|r| item(r, t!("changed"))));
    items.extend(before.iter().filter(|r| d.removed.contains(&r.id())).map(|r| item(r, t!("deleted"))));
}

impl Relink {
    /// `base` is what came from the database last time; `remote`, what is there now.
    /// `None` = nothing is waiting.
    pub fn between(base: &Data, here: &Data, remote: &Data) -> Option<Relink> {
        let d = DataDiff::between(base, here);
        if d.empty() {
            return None;
        }
        let mut items = Vec::new();
        collect_rows(&mut items, &d.transactions, &base.transactions, |t| t.description.clone(), |t| t!("{amount} on {date}", amount = amount(t), date = format_date(t.date)));
        collect_rows(&mut items, &d.transfers, &base.transfers, Transfer::name, |t| t!("{amount} on {date}", amount = money_text(t.amount_cents), date = format_date(t.date)));
        collect_rows(&mut items, &d.accounts, &base.accounts, |a| a.name.clone(), |_| t!("account").into());
        collect_rows(&mut items, &d.categories, &base.categories, |c| c.name.clone(), |_| t!("category").into());
        if let Some(m) = &d.currency {
            items.push(Item { name: t!("Main currency").into(), detail: m.clone() });
        }
        if let Some(m) = &d.goals {
            items.push(Item { name: t!("Mascot goals").into(), detail: m.map(money_text).join(", ") });
        }
        let suspects = d.transactions.incoming.iter().filter_map(|mine| Some(Suspect { mine: mine.clone(), same: same(mine, remote)?.clone() })).collect();
        Some(Relink { items, suspects, answered: 0, duplicates: vec![] })
    }

    /// The next doubt. `None` = ready to link.
    pub fn doubt(&self) -> Option<&Suspect> {
        self.suspects.get(self.answered)
    }

    /// (which, out of how many), starting at 1.
    pub fn position(&self) -> (usize, usize) {
        ((self.answered + 1).min(self.suspects.len()), self.suspects.len())
    }

    /// Answer to the current doubt: send it to the database, or it is the same transaction.
    pub fn answer(&mut self, send: bool) {
        if let Some(id) = self.doubt().map(|s| s.mine.id) {
            if !send {
                self.duplicates.push(id);
            }
            self.answered += 1;
        }
    }

    /// Removes the repeated ones from here: what counts is what was already in the database.
    pub fn finish_relink(self, here: &mut Data) -> usize {
        here.transactions.retain(|t| !self.duplicates.contains(&t.id));
        self.duplicates.len()
    }
}

/// The database transaction with the same amount up to a day apart, the one with the same name first.
fn same<'a>(mine: &Transaction, remote: &'a Data) -> Option<&'a Transaction> {
    let name = crate::model::without_accents(&mine.description);
    remote
        .transactions
        .iter()
        .filter(|t| t.id != mine.id && t.kind == mine.kind && t.amount_cents == mine.amount_cents && (t.date - mine.date).num_days().abs() <= 1)
        .min_by_key(|t| (crate::model::without_accents(&t.description) != name, (t.date - mine.date).num_days().abs(), std::cmp::Reverse(t.id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use chrono::NaiveDate;

    fn put(d: &mut Data, name: &str, amount: i64, day: u32, kind: Kind) -> u64 {
        let id = d.new_id();
        d.transactions.push(Transaction {
            id,
            date: NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            description: name.into(),
            amount_cents: amount,
            kind,
            category_id: None,
            payment: String::new(),
            notes: String::new(),
            account_id: d.default_account(),
            is_bill: false,
            paid_on: None,
        });
        id
    }

    #[test]
    fn same_amount_within_a_day_asks() {
        let mut base = Data::with_defaults();
        put(&mut base, "Rent", 900_00, 5, Kind::Expense);
        let (mut here, mut bank) = (base.clone(), base.clone());
        assert!(Relink::between(&base, &here, &bank).is_none());

        put(&mut bank, "Another 50", 50_00, 11, Kind::Expense);
        put(&mut bank, "Bakéry", 50_00, 10, Kind::Expense);
        put(&mut bank, "Pix", 70_00, 10, Kind::Income);
        put(&mut bank, "Far away", 33_00, 7, Kind::Expense);
        let duplicated = put(&mut here, "bakery", 50_00, 10, Kind::Expense);
        let other = put(&mut here, "Snack", 50_00, 12, Kind::Expense);
        put(&mut here, "Went out, not in", 70_00, 10, Kind::Expense);
        put(&mut here, "Two days later", 33_00, 9, Kind::Expense);
        here.transactions[0].amount_cents = 950_00;

        let mut v = Relink::between(&base, &here, &bank).unwrap();
        assert_eq!(v.items.len(), 5);
        assert_eq!(v.items[4], Item { name: "Rent".into(), detail: "\u{2212} R$950.00 on 12/05/2026 · changed".into() });
        assert_eq!(v.position(), (1, 2));
        let s = v.doubt().unwrap();
        assert_eq!((s.mine.id, s.same.description.as_str()), (duplicated, "Bakéry"), "the one with the same name comes first");
        v.answer(false);
        assert_eq!(v.doubt().unwrap().mine.id, other);
        v.answer(true);
        assert!(v.doubt().is_none());
        assert_eq!(v.finish_relink(&mut here), 1);
        assert_eq!(here.transactions.len(), 4);
        assert!(!here.transactions.iter().any(|t| t.id == duplicated));
    }

    #[test]
    fn deletion_and_transfer_show_in_the_list() {
        let mut base = Data::with_defaults();
        put(&mut base, "Cinema", 40_00, 5, Kind::Expense);
        let mut here = base.clone();
        here.transactions.clear();
        let id = here.new_id();
        here.transfers.push(Transfer { id, date: NaiveDate::from_ymd_opt(2026, 12, 6).unwrap(), from: here.default_account(), to: here.cash_account(), amount_cents: 20_00, description: String::new() });
        let v = Relink::between(&base, &here, &base).unwrap();
        assert!(v.items[0].detail.ends_with("deleted") && v.items[1].name == "Transfer" && v.doubt().is_none());
    }
}
