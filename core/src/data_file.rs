//! The file that takes the data from one device to another without internet: a JSON with
//! everything inside. The phone app reads and writes this same format.

use crate::model::{Data, VERSION};
use crate::t;
use crate::sync::DataDiff;
use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::Value;


/// Goes up when an old version of the app could not understand the file.
const FORMAT: u64 = 2;

pub fn name(now: NaiveDateTime) -> String {
    format!("buckme-{}.json", now.format("%Y-%m-%d-%H%M"))
}

pub fn write(data: &Data, now: NaiveDateTime) -> serde_json::Result<String> {
    #[derive(Serialize)]
    struct ExportFile<'a> {
        app: &'a str,
        format_version: u64,
        exported_at: String,
        data: &'a Data,
    }
    // each device has its own theme
    let data = &Data { dark_mode: None, ..data.clone() };
    serde_json::to_string(&ExportFile { app: "BuckMe", format_version: FORMAT, exported_at: now.format("%Y-%m-%dT%H:%M:%S").to_string(), data })
}

/// Reads an exported file, the copy in the app folder or a file of an old version.
pub fn read(text: &str) -> Result<Data, String> {
    let is_different = t!("This file was not exported by this app.");
    let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| is_different.to_string())?;
    crate::legacy::modernize(&mut v);
    let new = t!("A newer version of the app made this file. Update the app on this device and try again.");
    if v.get("format_version").and_then(Value::as_u64).is_some_and(|f| f > FORMAT) {
        return Err(new.into());
    }
    if let Some(d) = v.get_mut("data") {
        v = d.take();
    }
    if !v.get("transactions").is_some_and(Value::is_array) || !v.get("categories").is_some_and(Value::is_array) {
        return Err(is_different.into());
    }
    let mut d: Data = serde_json::from_value(v).map_err(|e| t!("Could not understand this file: {error}", error = e))?;
    if d.version > VERSION {
        return Err(new.into());
    }
    d.migrate();
    d.fix_next_id();
    d.dark_mode = None;
    Ok(d)
}

/// Puts everything from the file into `here` and keeps what only exists here. Where
/// both sides exist and differ, the file wins.
pub fn merge(here: &mut Data, file: &Data) {
    let mut d = DataDiff::between(here, file);
    d.categories.removed.clear();
    d.accounts.removed.clear();
    d.transactions.removed.clear();
    d.transfers.removed.clear();
    d.currency = None;
    d.goals = None;
    d.apply(here);
    here.next_id = here.next_id.max(file.next_id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Transaction};
    use crate::sync::LocalCopy;
    use chrono::NaiveDate;

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(9, 5, 0).unwrap()
    }

    fn to_spend(d: &mut Data, name: &str, amount: i64) -> u64 {
        let id = d.new_id();
        d.transactions.push(Transaction {
            id,
            date: now().date(),
            description: name.into(),
            amount_cents: amount,
            kind: Kind::Expense,
            category_id: d.find_category("Groceries", Kind::Expense),
            payment: String::new(),
            notes: "ação; \"quotes\"".into(),
            account_id: d.default_account(),
            is_bill: false,
            paid_on: None,
        });
        id
    }

    #[test]
    fn export_and_import_bring_everything_back() {
        let mut d = Data::with_defaults();
        to_spend(&mut d, "Market", 12_34);
        d.set_limit(2, 900_00, (2026, 12));
        d.currency = "EUR".into();
        d.goals = [250_000, 500_000, 1_000_000];
        d.dark_mode = Some(true);
        let text = write(&d, now()).unwrap();
        let v = read(&text).unwrap();
        assert!(DataDiff::between(&d, &v).empty());
        assert_eq!(v.dark_mode, None, "the theme does not travel");
        assert_eq!(name(now()), "buckme-2026-12-31-0905.json");

        // the copy in the app folder and the bare data work too
        let local_copy = serde_json::to_string(&LocalCopy::new(d.clone())).unwrap();
        assert!(DataDiff::between(&d, &read(&local_copy).unwrap()).empty());
        let bare = format!("\u{feff}{}", serde_json::to_string(&d).unwrap());
        assert!(DataDiff::between(&d, &read(&bare).unwrap()).empty());
    }

    #[test]
    fn wrong_or_newer_file_is_refused() {
        for t in ["", "hi", "[]", "{}", r#"{"data":{}}"#, r#"{"transactions":[],"other":1}"#] {
            assert!(read(t).unwrap_err().contains("not exported"), "{t}");
        }
        let fine = write(&Data::with_defaults(), now()).unwrap();
        assert!(read(&fine.replace("\"format_version\":2", "\"format_version\":3")).unwrap_err().contains("newer"));
        assert!(read(&fine[..fine.len() - 9]).is_err(), "file cut in half");
    }

    /// PC and phone start from the same file, each adds something, and merging makes them equal.
    #[test]
    fn merging_neither_loses_nor_repeats() {
        let mut pc = Data::with_defaults();
        let old = to_spend(&mut pc, "before", 100);
        let mut phone = read(&write(&pc, now()).unwrap()).unwrap();
        to_spend(&mut pc, "on the pc", 200);
        to_spend(&mut phone, "on the phone", 300);
        phone.transactions.iter_mut().find(|t| t.id == old).unwrap().amount_cents = 150;

        let from_phone = read(&write(&phone, now()).unwrap()).unwrap();
        merge(&mut pc, &from_phone);
        merge(&mut pc, &from_phone); // importing twice does not repeat
        let mut v: Vec<_> = pc.transactions.iter().map(|t| (t.description.as_str(), t.amount_cents)).collect();
        v.sort();
        assert_eq!(v, [("before", 150), ("on the pc", 200), ("on the phone", 300)]);
        assert_eq!(pc.categories.len(), Data::with_defaults().categories.len());

        merge(&mut phone, &read(&write(&pc, now()).unwrap()).unwrap());
        let ids = |d: &Data| d.transactions.iter().map(|t| t.id).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(ids(&pc), ids(&phone));
    }
}
