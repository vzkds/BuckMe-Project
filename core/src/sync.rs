//! Differences between two states of the data and the copy kept on this PC.
//!
//! The app always works in memory. `base` is the last state that came from the database;
//! what changed since `base` is what still has to be sent. So the app works
//! offline and nothing is lost: the difference stays there until it is sent.

use crate::mood::Goals;
use crate::model::{Account, Category, Data, Transaction, Transfer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

pub trait Line: Clone + PartialEq {
    fn id(&self) -> u64;
}

macro_rules! row {
    ($($t:ty),*) => { $(impl Line for $t { fn id(&self) -> u64 { self.id } })* };
}
row!(Category, Account, Transaction, Transfer);

/// Changes of one table.
#[derive(Debug, Clone)]
pub struct Delta<T> {
    pub incoming: Vec<T>,
    pub changed_rows: Vec<T>,
    pub removed: Vec<u64>,
}

impl<T: Line> Delta<T> {
    pub fn between(before: &[T], after: &[T]) -> Self {
        let old: HashMap<u64, &T> = before.iter().map(|r| (r.id(), r)).collect();
        let new: HashMap<u64, ()> = after.iter().map(|r| (r.id(), ())).collect();
        let mut d = Delta { incoming: vec![], changed_rows: vec![], removed: vec![] };
        for r in after {
            match old.get(&r.id()) {
                None => d.incoming.push(r.clone()),
                Some(o) if *o != r => d.changed_rows.push(r.clone()),
                _ => {}
            }
        }
        d.removed = before.iter().map(|r| r.id()).filter(|id| !new.contains_key(id)).collect();
        d
    }

    pub fn empty(&self) -> bool {
        self.incoming.is_empty() && self.changed_rows.is_empty() && self.removed.is_empty()
    }

    /// Applies the changes. A row changed here but already deleted on the other
    /// device stays deleted (the same rule as the database).
    fn apply(&self, target: &mut Vec<T>) {
        target.retain(|r| !self.removed.contains(&r.id()));
        for r in &self.changed_rows {
            if let Some(x) = target.iter_mut().find(|x| x.id() == r.id()) {
                *x = r.clone();
            }
        }
        for r in &self.incoming {
            match target.iter_mut().find(|x| x.id() == r.id()) {
                Some(x) => *x = r.clone(),
                None => target.push(r.clone()),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct DataDiff {
    pub categories_page: Delta<Category>,
    pub accounts: Delta<Account>,
    pub tx_count: Delta<Transaction>,
    pub movements: Delta<Transfer>,
    /// The main currency, when it was changed.
    pub currency: Option<String>,
    /// The mascot goals, when they changed.
    pub goals: Option<Goals>,
}

impl DataDiff {
    pub fn between(before: &Data, after: &Data) -> Self {
        DataDiff {
            categories_page: Delta::between(&before.categories, &after.categories),
            accounts: Delta::between(&before.accounts, &after.accounts),
            tx_count: Delta::between(&before.transactions, &after.transactions),
            movements: Delta::between(&before.transfers, &after.transfers),
            currency: (before.currency != after.currency).then(|| after.currency.clone()),
            goals: (before.goals != after.goals).then_some(after.goals),
        }
    }

    pub fn empty(&self) -> bool {
        self.categories_page.empty() && self.accounts.empty() && self.tx_count.empty() && self.movements.empty() && self.currency.is_none() && self.goals.is_none()
    }

    pub fn apply(&self, d: &mut Data) {
        self.categories_page.apply(&mut d.categories);
        self.accounts.apply(&mut d.accounts);
        self.tx_count.apply(&mut d.transactions);
        self.movements.apply(&mut d.transfers);
        if let Some(m) = &self.currency {
            d.currency.clone_from(m);
        }
        if let Some(m) = self.goals {
            d.goals = m;
        }
    }
}

/// What is saved on this PC.
#[derive(Clone, Serialize, Deserialize)]
pub struct LocalCopy {
    pub data: Data,
    /// Last state received from the database (None = never synced).
    #[serde(default)]
    pub base: Option<Data>,
    /// Identity of the database `base` came from.
    #[serde(default)]
    #[serde(rename = "banco_id")]
    pub database_id: Option<String>,
    #[serde(default)]
    #[serde(rename = "revisao")]
    pub revision: i64,
    /// The user chose to use only this PC.
    #[serde(default)]
    #[serde(rename = "sem_banco")]
    pub local_only: bool,
    /// There are changes made offline: ask before sending them to the database.
    #[serde(default)]
    #[serde(rename = "sem_rede")]
    pub offline: bool,
}

impl LocalCopy {
    pub fn new_version(data: Data) -> Self {
        LocalCopy { data, base: None, database_id: None, revision: 0, local_only: false, offline: false }
    }

    pub fn pending(&self) -> bool {
        match &self.base {
            Some(b) => !DataDiff::between(b, &self.data).empty(),
            None => true,
        }
    }

    pub fn read(path: &Path) -> io::Result<LocalCopy> {
        let text = fs::read_to_string(path)?;
        let mut c: LocalCopy = serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        c.data.migrate();
        Ok(c)
    }

    /// Writes to a temporary file and swaps, so a file is never left half written.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)
    }
}

/// The local copy sits next to the old dados.json, which is no longer changed.
pub fn local_copy_path(legacy_json: &Path) -> PathBuf {
    let name = match legacy_json.file_stem().and_then(|s| s.to_str()) {
        Some("dados") | None => "copia-local.json".to_string(),
        Some(s) => format!("{s}-copia-local.json"),
    };
    legacy_json.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use chrono::NaiveDate;

    fn tx(id: u64, amount: i64) -> Transaction {
        Transaction {
            id,
            date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            description: format!("t{id}"),
            amount_cents: amount,
            kind: Kind::Expense,
            category_id: None,
            payment: String::new(),
            notes: String::new(),
            account_id: None,
            is_bill: false,
            paid_on: None,
        }
    }

    fn com(txs: Vec<Transaction>) -> Data {
        let mut d = Data::with_defaults();
        d.transactions = txs;
        d
    }

    #[test]
    fn changes_made_during_upload_are_not_lost() {
        // sent to the database: 1 and 2. Meanwhile the user changes 1, deletes 2 and creates 3.
        let sent = com(vec![tx(1, 100), tx(2, 200)]);
        let now = com(vec![tx(1, 150), tx(3, 300)]);
        // the database answers with the two sent and one more made on another device
        let mut remote = com(vec![tx(1, 100), tx(2, 200), tx(9, 900)]);
        DataDiff::between(&sent, &now).apply(&mut remote);
        let mut v: Vec<_> = remote.transactions.iter().map(|t| (t.id, t.amount_cents)).collect();
        v.sort();
        assert_eq!(v, vec![(1, 150), (3, 300), (9, 900)]);
    }

    #[test]
    fn deleted_on_another_device_stays_deleted() {
        let base = com(vec![tx(1, 100)]);
        let local = com(vec![tx(1, 150)]);
        let mut remote = com(vec![]);
        DataDiff::between(&base, &local).apply(&mut remote);
        assert!(remote.transactions.is_empty());
    }

    #[test]
    fn no_change_means_nothing_pending() {
        let d = com(vec![tx(1, 100)]);
        let mut c = LocalCopy::new_version(d.clone());
        assert!(c.pending(), "nunca sincronizado conta como pendente");
        c.base = Some(d);
        assert!(!c.pending());
        c.data.dark_mode = Some(true);
        assert!(!c.pending(), "o tema é de cada aparelho");
        c.data.transactions[0].amount_cents = 5;
        assert!(c.pending());
    }
}
