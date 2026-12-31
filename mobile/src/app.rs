//! The app data in memory, the copy on the device and the background sync.

use chrono::Local;
use buckme_core::update::UpdateChecker;
use buckme_core::database::{Address, Failure, SyncResult, Session};
use buckme_core::exchange::set_main_currency;
use buckme_core::model::Data;
use buckme_core::sync::{LocalCopy, DataDiff};
use buckme_core::relink::Relink;
use buckme_core::i18n::{currency_of, set_language, AUTO};
use buckme_core::{legacy, t, tn};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How often it looks for news from other devices while the app is on screen.
const INTERVAL: Duration = Duration::from_secs(10);
const AFTER_FAILURE: Duration = Duration::from_secs(20);
const AFTER_ERROR: Duration = Duration::from_secs(60);

/// Preferences of this device only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// A language code, or `AUTO` to follow the phone.
    pub language: String,
    pub theme: Theme,
    pub card: Card,
    pub animations: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follows the phone.
    Auto,
    Light,
    Dark,
}

/// Color of the home cards, like the two of the game.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Card {
    Purple,
    Gray,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences { language: AUTO.into(), theme: Theme::Light, card: Card::Purple, animations: true }
    }
}

pub(crate) struct Inner {
    pub data: Data,
    pub preferences: Preferences,
    pub folder: PathBuf,
    /// Language of the device.
    pub system: String,
    base: Option<Data>,
    database_id: Option<String>,
    revision: i64,
    /// Chose to keep the data only on this device.
    pub local_only: bool,
    /// The connection in use. None = this device only.
    pub address: Option<Address>,
    /// The one in the device vault, even when not in use.
    pub saved: Option<Address>,
    /// New text for the vault ("" = erase). The caller fetches it after each request.
    vault: Option<String>,
    /// New connection being tried.
    pub candidate: Option<Address>,
    pub test_error: Option<Failure>,
    /// New connection on hold until the user says which data wins.
    pub choice: Option<(Address, SyncResult)>,
    pub failure: Option<Failure>,
    /// There are changes made offline: they do not go to the database without asking.
    pub offline: bool,
    /// The question, when the connection comes back.
    pub relink: Option<Relink>,
    /// "Not now": waits until the app opens again or the user taps the notice.
    pub postponed: bool,
    pub pending: bool,
    pub synced: bool,
    visible: bool,
    next_at: Instant,
    /// File already read, waiting for the user to say what to do with it.
    pub importing: Option<Data>,
    pub updates: UpdateChecker,
    /// Changes whenever there is something new to show.
    pub version: u64,
}

struct State {
    inside: Mutex<Inner>,
    waker: Condvar,
}

/// The app. Can be called from any thread.
#[derive(Clone)]
pub struct App(Arc<State>);

const LOCAL_COPY_FILE: &str = "local-copy.json";
const PREFERENCES_FILE: &str = "preferences.json";

impl App {
    /// `folder` is the private folder of the app; `vault`, the connection the device
    /// kept; `system`, the language of the device, such as "pt-BR".
    pub fn open(folder: &Path, vault: Option<&str>, system: &str) -> Self {
        let _ = legacy::adopt_files(folder, folder);
        legacy::tidy_folder(folder, &file_stamp().to_string());
        let preferences: Preferences = std::fs::read_to_string(folder.join(PREFERENCES_FILE)).ok().and_then(|t| legacy::read_json(&t).ok()).unwrap_or_default();
        set_language(&preferences.language, system);
        let file = folder.join(LOCAL_COPY_FILE);
        let (mut local_copy, corrupted) = match LocalCopy::read(&file) {
            Ok(c) => (c, false),
            Err(e) => {
                let mut data = Data::with_defaults();
                data.currency = currency_of(system).into();
                (LocalCopy::new(data), e.kind() != std::io::ErrorKind::NotFound)
            }
        };
        if corrupted {
            // Never writes over something it could not read.
            let _ = std::fs::rename(&file, folder.join(format!("unreadable-{}.json", file_stamp())));
        }
        local_copy.data.start_limits(this_month());
        let saved: Option<Address> = vault.and_then(|t| legacy::read_json(t).ok());
        let (pending, has_base) = (local_copy.pending(), local_copy.base.is_some());
        set_main_currency(&local_copy.data.currency);
        let app = App(Arc::new(State {
            inside: Mutex::new(Inner {
                data: local_copy.data,
                preferences,
                folder: folder.into(),
                system: system.into(),
                base: local_copy.base,
                database_id: local_copy.database_id,
                revision: local_copy.revision,
                local_only: local_copy.local_only,
                address: saved.clone().filter(|_| !local_copy.local_only),
                // written again when it still has the names of an old version
                vault: vault.filter(|t| legacy::is_old(t)).and(saved.as_ref()).and_then(|e| serde_json::to_string(e).ok()),
                saved,
                candidate: None,
                test_error: None,
                choice: None,
                failure: None,
                // something was left from last time: it could not be sent
                offline: !local_copy.local_only && pending && has_base,
                relink: None,
                postponed: false,
                pending,
                synced: false,
                visible: true,
                next_at: Instant::now(),
                importing: None,
                updates: UpdateChecker::default(),
                version: 1,
            }),
            waker: Condvar::new(),
        }));
        let background = app.clone();
        std::thread::spawn(move || background.sync_forever());
        app
    }

    pub(crate) fn lock_state(&self) -> MutexGuard<'_, Inner> {
        self.0.inside.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The user changed the language of the phone with the app open.
    pub fn set_system_language(&self, system: &str) {
        let mut d = self.lock_state();
        d.system = system.into();
        set_language(&d.preferences.language, system);
    }

    pub(crate) fn wake(&self) {
        self.0.waker.notify_all();
    }

    /// What the device vault must keep now, if it changed. Empty = forget.
    pub fn vault_changed(&self) -> Option<String> {
        self.lock_state().vault.take()
    }

    /// Lives in its own thread: the screen never waits for the internet.
    fn sync_forever(&self) {
        let mut session = Session::default();
        let mut d = self.lock_state();
        loop {
            let now = Instant::now();
            let asking = d.choice.is_some() || d.relink.is_some() || (d.postponed && d.offline);
            let active = d.address.is_some() && !asking && (d.visible || d.pending);
            let is_testing = d.candidate.is_some();
            let target = d.candidate.clone().or_else(|| d.address.clone().filter(|_| active && now >= d.next_at));
            let Some(target) = target else {
                let wait = if active { d.next_at.saturating_duration_since(now) } else { Duration::from_secs(3600) };
                d = self.0.waker.wait_timeout(d, wait).unwrap_or_else(|e| e.into_inner()).0;
                continue;
            };
            let mut local_copy = d.local_copy();
            // a new connection has its own question
            local_copy.offline &= !is_testing;
            drop(d);
            let r = session.swap(&target, &local_copy);
            d = self.lock_state();
            // The user gave up or changed mode while the request was traveling. If something was
            // written to the database, the next upload repeats it without duplicating.
            let still_valid = if is_testing { d.candidate.as_ref() == Some(&target) } else { d.address.as_ref() == Some(&target) };
            if still_valid {
                d.receive(r, &local_copy.data, is_testing.then_some(target));
            }
        }
    }
}

impl Inner {
    pub fn local_copy(&self) -> LocalCopy {
        LocalCopy { data: self.data.clone(), base: self.base.clone(), database_id: self.database_id.clone(), revision: self.revision, local_only: self.local_only, offline: self.offline }
    }

    /// Saves on the device and schedules the upload for now.
    pub fn changed(&mut self) -> Result<(), String> {
        self.version += 1;
        set_main_currency(&self.data.currency);
        self.pending = self.local_copy().pending();
        self.offline &= self.pending;
        let local_copy = self.local_copy();
        if self.pending && self.failure.is_none() {
            self.next_at = Instant::now();
        }
        local_copy.save(&self.folder.join(LOCAL_COPY_FILE)).map_err(|e| t!("Could not save on this phone: {error}", error = e))
    }

    pub fn save_preferences(&mut self) -> Result<(), String> {
        self.version += 1;
        let text = serde_json::to_string(&self.preferences).map_err(|e| e.to_string())?;
        std::fs::write(self.folder.join(PREFERENCES_FILE), text).map_err(|e| t!("Could not save on this phone: {error}", error = e))
    }

    pub fn set_visible(&mut self, visible: bool) {
        if visible && !self.visible {
            // opened the app again: asks again
            self.postponed = false;
        }
        self.visible = visible;
        if visible && self.failure.as_ref().is_none_or(|f| *f == Failure::NoConnection) {
            self.next_at = Instant::now();
        }
    }

    fn receive(&mut self, r: Result<Option<SyncResult>, Failure>, sent: &Data, candidate: Option<Address>) {
        match r {
            Ok(new) => {
                // New connection with data on both sides: never picks by itself.
                if let (Some(n), Some(e)) = (&new, &candidate) {
                    if n.replaced && has_records(&self.data) && !DataDiff::between(&n.remote, &self.data).empty() {
                        self.candidate = None;
                        self.choice = Some((e.clone(), n.clone()));
                        self.version += 1;
                        return;
                    }
                }
                self.failure = None;
                self.synced = true;
                self.next_at = Instant::now() + INTERVAL;
                if let Some(n) = new.as_ref().filter(|n| n.read_only_pass) {
                    self.relink = self.base.as_ref().and_then(|b| Relink::between(b, &self.data, &n.remote));
                    self.version += 1;
                    if self.relink.is_none() {
                        // everything was undone in the meantime: carry on as usual
                        self.offline = false;
                        self.next_at = Instant::now();
                    }
                    return;
                }
                self.offline = false;
                let touched = new.is_some() || candidate.is_some();
                if let Some(n) = new {
                    self.apply(n, sent);
                }
                if let Some(e) = candidate {
                    self.connected(e);
                }
                if touched {
                    let _ = self.changed();
                } else {
                    // tells the screen that the sync ended
                    self.version += u64::from(self.pending);
                    self.pending = self.local_copy().pending();
                }
            }
            Err(f) if candidate.is_some() => {
                self.candidate = None;
                self.test_error = Some(f);
                self.next_at = Instant::now();
                self.version += 1;
            }
            Err(f) => {
                self.next_at = Instant::now() + if f == Failure::NoConnection { AFTER_FAILURE } else { AFTER_ERROR };
                if f == Failure::NoConnection && self.pending && self.base.is_some() && !self.offline {
                    self.offline = true;
                    let _ = self.local_copy().save(&self.folder.join(LOCAL_COPY_FILE));
                }
                self.failure = Some(f);
                self.version += 1;
            }
        }
    }

    fn apply(&mut self, n: SyncResult, sent: &Data) {
        if n.replaced && has_records(&self.data) {
            // Nothing is lost: what was here stays in a file next to the data.
            if let Err(e) = self.save_backup("before-database") {
                self.failure = Some(Failure::Other(e));
                self.next_at = Instant::now() + AFTER_ERROR;
                return;
            }
        }
        let mut data = n.remote.clone();
        data.dark_mode = self.data.dark_mode;
        data.next_id = data.next_id.max(self.data.next_id);
        // What was done here while the request was traveling.
        DataDiff::between(sent, &self.data).apply(&mut data);
        self.data = data;
        self.start_from(n);
    }

    fn start_from(&mut self, n: SyncResult) {
        self.base = Some(n.remote);
        self.database_id = Some(n.database_id);
        self.revision = n.revision;
    }

    fn connected(&mut self, e: Address) {
        self.vault = serde_json::to_string(&e).ok();
        self.local_only = false;
        self.candidate = None;
        self.saved = Some(e.clone());
        self.address = Some(e);
    }

    /// Finishes the connection that was on hold. `None` = gave up.
    pub fn choose(&mut self, use_this_device: Option<bool>) -> Result<(), String> {
        let Some((e, n)) = self.choice.take() else { return Ok(()) };
        self.next_at = Instant::now();
        match use_this_device {
            None => {
                self.version += 1;
                return Ok(());
            }
            Some(false) => {
                let now = self.data.clone();
                self.apply(n, &now);
            }
            Some(true) => {
                let name = self.folder.join(format!("from-database-{}.json", file_stamp()));
                if let Err(m) = LocalCopy::new(n.remote.clone()).save(&name) {
                    return Err(t!("Nothing was replaced: could not keep a copy of the database ({error}).", error = m));
                }
                // With the database as the base, the difference to the local data is what the next
                // upload writes, deletions included.
                self.start_from(n);
            }
        }
        self.connected(e);
        self.failure = None;
        self.synced = true;
        self.changed()
    }

    /// Stops talking to the database. The connection stays in the vault to go back later.
    pub fn go_local(&mut self) -> Result<(), String> {
        (self.address, self.candidate, self.choice, self.failure) = (None, None, None, None);
        (self.offline, self.relink, self.postponed) = (false, None, false);
        self.local_only = true;
        self.synced = false;
        self.changed()
    }

    pub fn postpone_relink(&mut self) {
        (self.relink, self.postponed) = (None, true);
        self.version += 1;
    }

    /// Reads the database again and asks once more.
    pub fn resume_relink(&mut self) {
        self.postponed = false;
        self.next_at = Instant::now();
        self.version += 1;
    }

    /// Every doubt answered: now it does go to the database.
    pub fn relink_now(&mut self) -> Result<String, String> {
        let Some(v) = self.relink.take() else { return Err(t!("There is nothing waiting to be linked.").into()) };
        let n = v.items.len();
        let duplicates = v.finish_relink(&mut self.data);
        self.offline = false;
        self.failure = None;
        self.changed()?;
        Ok(match n - duplicates {
            0 => t!("Nothing new to link.").into(),
            k => tn!(k, "{n} change linked.", "{n} changes linked."),
        })
    }

    pub fn forget_connection(&mut self) -> Result<(), String> {
        self.saved = None;
        self.vault = Some(String::new());
        self.go_local()
    }

    pub fn test(&mut self, e: Address) {
        self.test_error = None;
        self.candidate = Some(e);
        self.version += 1;
    }

    pub fn save_backup(&self, reason: &str) -> Result<(), String> {
        let name = self.folder.join(format!("{reason}-{}.json", file_stamp()));
        self.local_copy().save(&name).map_err(|e| t!("Could not keep a copy of the current data: {error}", error = e))
    }

    pub fn import(&mut self, swap: bool) -> Result<String, String> {
        let incoming = self.importing.take().ok_or(t!("Choose the file again."))?;
        // Without the safety copy, nothing changes.
        if has_records(&self.data) {
            self.save_backup("before-import")?;
        }
        let before = self.data.transactions.len();
        if swap {
            let id = self.data.next_id;
            self.data = incoming;
            self.data.next_id = self.data.next_id.max(id);
            if self.address.is_none() {
                // going back online, the app asks which data wins
                (self.base, self.database_id, self.revision) = (None, None, 0);
            }
        } else {
            buckme_core::data_file::merge(&mut self.data, &incoming);
        }
        self.data.start_limits(this_month());
        self.changed()?;
        let n = self.data.transactions.len();
        Ok(match (swap, n.saturating_sub(before)) {
            (true, _) => tn!(n, "Done: the app now uses the file, with {n} transaction.", "Done: the app now uses the file, with {n} transactions."),
            (_, 0) => t!("Done: no new transactions in the file.").into(),
            (_, k) => tn!(k, "Done: {n} new transaction.", "Done: {n} new transactions."),
        })
    }
}

pub(crate) fn has_records(d: &Data) -> bool {
    !d.transactions.is_empty() || !d.transfers.is_empty()
}

pub(crate) fn this_month() -> buckme_core::util::YearMonth {
    use chrono::Datelike;
    let h = Local::now().date_naive();
    (h.year(), h.month())
}

fn file_stamp() -> impl std::fmt::Display {
    Local::now().format("%Y%m%d-%H%M%S-%3f").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    struct Phone {
        app: App,
        folder: PathBuf,
        /// Only for this test: the real one is the same for the whole program.
        language: std::cell::Cell<&'static str>,
    }

    impl Phone {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("buckme-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Phone { app: App::open(&folder, None, "en-US"), folder, language: "en".into() }
        }
        fn ask_for(&self, v: Value) -> Result<Value, String> {
            let r = buckme_core::i18n::with_language(self.language.get(), || self.app.handle(&v.to_string()));
            let r: Value = serde_json::from_str(&r).unwrap();
            match r.get("error") {
                Some(e) => Err(e.as_str().unwrap().into()),
                None => Ok(r["ok"].clone()),
            }
        }
        fn ok(&self, v: Value) -> Value {
            self.ask_for(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}"))
        }
        fn to_spend(&self, name: &str, amount: i64) {
            let o = self.ok(json!({"cmd": "options"}));
            self.ok(json!({"cmd": "save", "kind": "expense", "value": amount, "description": name, "date": o["today"], "account": o["bank"], "category": o["defaults"]["expense"]}));
        }
        fn names(&self) -> Vec<String> {
            let e = self.ok(json!({"cmd": "statement", "which": "all"}));
            let mut v: Vec<String> = e["days"].as_array().unwrap().iter().flat_map(|d| d["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_string())).collect();
            v.sort();
            v
        }
        /// Waits for the background sync to reach a point.
        fn wait_for(&self, what: &str, f: impl Fn(&Value) -> bool) {
            for _ in 0..200 {
                if f(&self.ok(json!({"cmd": "news"}))["sync"]) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("never happened: {what}: {}", self.ok(json!({"cmd": "news"})));
        }
        fn up_to_date(&self) {
            self.app.lock_state().next_at = Instant::now();
            self.app.wake();
            std::thread::sleep(Duration::from_millis(150));
            self.wait_for("sync", |s| s["state"] == "ok");
        }
    }

    impl Drop for Phone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn a_day_of_use_on_the_phone_only() {
        let c = Phone::new("day");
        assert_eq!(c.ok(json!({"cmd": "home"}))["choose_mode"], true);
        c.ok(json!({"cmd": "go_local"}));
        let o = c.ok(json!({"cmd": "options"}));
        let (today, bank, cash_id) = (o["today"].clone(), o["bank"].clone(), o["cash"].clone());
        c.ok(json!({"cmd": "set_balance", "account": bank, "value": 1_200_00}));
        c.ok(json!({"cmd": "transfer", "from": bank, "to": cash_id, "value": 200_00, "date": today}));
        c.to_spend("Groceries", 50_00);
        let i = c.ok(json!({"cmd": "home"}));
        assert_eq!((i["bank"].as_str(), i["cash"].as_str(), i["total"].as_str()), (Some("$950.00"), Some("$200.00"), Some("$1,150.00")));
        assert_eq!((i["mood"]["id"].as_str(), i["mood"]["list"][2]["now"].as_bool(), i["choose_mode"].as_bool()), (Some("happy"), Some(true), Some(false)));

        // installments: today's already left, the others stay in bills
        c.ok(json!({"cmd": "save", "kind": "expense", "value": 10_00, "description": "Headset", "date": today, "account": cash_id, "times": 3}));
        let f = c.ok(json!({"cmd": "bills"}));
        assert_eq!((f["open_count"].as_u64(), f["paid"].as_str(), f["future"].as_str()), (Some(0), Some("$10.00"), Some("$20.00")));
        let f = c.ok(json!({"cmd": "bills", "month": f["after"]}));
        let installment = f["accounts"][0].clone();
        assert_eq!((installment["name"].as_str(), installment["is_open"].as_bool()), (Some("Headset (2/3)"), Some(true)));
        c.ok(json!({"cmd": "pay", "id": installment["id"], "account": cash_id, "date": today}));
        assert_eq!(c.ok(json!({"cmd": "home"}))["cash"], "$180.00");
        c.ok(json!({"cmd": "mark_unpaid", "id": installment["id"]}));

        // edit and delete by the id, which does not fit a JavaScript number
        let t = c.ok(json!({"cmd": "statement", "which": "bank", "query": "gróceries"}))["days"][0]["items"][0].clone();
        let mut l = c.ok(json!({"cmd": "transaction", "id": t["id"]}));
        (l["cmd"], l["value"]) = ("save".into(), 60_00.into());
        c.ok(l);
        assert_eq!(c.ok(json!({"cmd": "home"}))["bank"], "$940.00");
        c.ok(json!({"cmd": "set_limit", "id": o["defaults"]["expense"], "value": 100_00}));
        let l = c.ok(json!({"cmd": "limits"}));
        assert_eq!((l["limited"][0]["left_over"].as_str(), l["limited"][0]["state"].as_str()), (Some("$40"), Some("can spend")));
        c.ok(json!({"cmd": "delete", "id": t["id"]}));
        assert_eq!(c.names(), ["Balance adjustment", "Headset (1/3)", "Transfer"]);

        for bad in [
            json!({"cmd": "save", "kind": "expense", "value": 0, "date": today, "account": bank}),
            json!({"cmd": "save", "kind": "expense", "value": 5, "date": "yesterday", "account": bank}),
            json!({"cmd": "save", "kind": "expense", "value": 5, "date": today, "account": "1"}),
            json!({"cmd": "transfer", "from": bank, "to": bank, "value": 5, "date": today}),
            json!({"cmd": "read_backup", "name": "../preferences.json"}),
            json!({"cmd": "connect", "text": "hi"}),
            json!({"cmd": "nothing"}),
        ] {
            assert!(c.ask_for(bad.clone()).is_err(), "{bad}");
        }

        // mascot goals: in order, without saving while dragging
        let goal = |index: u64, amount: i64, preview_only: bool| c.ok(json!({"cmd": "set_goal", "which": index, "value": amount, "preview_only": preview_only}));
        assert_eq!(goal(2, 10_000_00, true), json!([500_00, 1_000_00, 10_000_00]));
        assert_eq!(c.ok(json!({"cmd": "settings"}))["goals"], json!([500_00, 1_000_00, 2_000_00]));
        assert_eq!(goal(0, 2_500_00, false), json!([2_500_00, 3_000_00, 4_000_00]));
        assert_eq!(c.ok(json!({"cmd": "home"}))["mood"]["id"], "sad");
        assert_eq!(c.ok(json!({"cmd": "account", "which": "all"}))["mood"]["list"][0]["value"], "Less than $2,500.00");
        assert!(c.ask_for(json!({"cmd": "set_goal", "which": 3, "value": 5})).is_err());

        // the language changes at once, and what the app wrote by itself follows
        let l = c.ok(json!({"cmd": "language"}));
        assert_eq!((l["code"].as_str(), l["symbol"].as_str(), l["decimals"].as_u64()), (Some("en"), Some("$"), Some(2)));
        c.ok(json!({"cmd": "set_preference", "key": "language", "value": "en"}));
        c.ok(json!({"cmd": "set_currency", "code": "USD"}));
        assert!(c.ask_for(json!({"cmd": "set_preference", "key": "language", "value": "xx"})).is_err());
        assert!(c.ask_for(json!({"cmd": "set_currency", "code": "BTC"})).is_err());
        c.language.set("pt");
        let l = c.ok(json!({"cmd": "language"}));
        assert_eq!((l["code"].as_str(), l["months"][0].as_str(), l["symbol"].as_str()), (Some("pt"), Some("janeiro"), Some("US$")));
        assert_eq!(c.names(), ["Ajuste de saldo", "Headset (1/3)", "Transferência"]);
        c.language.set("en");

        // close and open again
        let other = App::open(&c.folder, None, "en-US");
        assert_eq!(other.lock_state().data.transactions.len(), 3);
        assert_eq!(other.lock_state().data.goals, [2_500_00, 3_000_00, 4_000_00]);
    }

    #[test]
    fn file_round_trips() {
        let (a, b) = (Phone::new("file-a"), Phone::new("file-b"));
        a.to_spend("on a", 5_00);
        b.to_spend("on b", 7_00);
        let path = a.ok(json!({"cmd": "export"}));
        assert!(path["name"].as_str().unwrap().starts_with("buckme-"));
        assert!(b.ask_for(json!({"cmd": "read_file", "text": "{}"})).is_err());
        let r = b.ok(json!({"cmd": "read_file", "text": path["text"]}));
        assert_eq!((r["is_empty"].as_bool(), r["file"]["count"].as_str()), (Some(false), Some("1 transaction")));
        b.ok(json!({"cmd": "import", "replace": false}));
        assert_eq!(b.names(), ["on a", "on b"]);
        b.ok(json!({"cmd": "read_file", "text": path["text"]}));
        b.ok(json!({"cmd": "import", "replace": true}));
        assert_eq!(b.names(), ["on a"]);
        // the backup brings back what left
        let backups = b.ok(json!({"cmd": "backups"}));
        assert_eq!(backups.as_array().unwrap().len(), 2);
        b.ok(json!({"cmd": "read_backup", "name": backups[0]["name"]}));
        b.ok(json!({"cmd": "import", "replace": true}));
        assert_eq!(b.names(), ["on a", "on b"]);
    }

    /// Two phones and a real PostgreSQL, with the internet dropping halfway.
    #[test]
    fn online_offline_and_back() {
        let Some(e) = buckme_core::database::samples::clean_database("t_phone") else { return };
        let url = |port: u16| format!("postgresql://{}:{}@{}:{port}/{}", e.user, e.password, e.host, e.database);
        let enter = |c: &Phone| {
            c.ok(json!({"cmd": "connect", "text": url(e.port)}));
            c.wait_for("warn that there is no encryption", |s| s["test_error"]["without_tls"] == true);
            assert!(c.ok(json!({"cmd": "settings"}))["online"] == false);
            c.ok(json!({"cmd": "connect", "text": url(e.port), "without_tls": true}));
        };
        let (a, b) = (Phone::new("on-a"), Phone::new("on-b"));
        a.to_spend("Rent", 900_00);
        enter(&a);
        a.wait_for("connect", |s| s["state"] == "ok");
        assert!(a.app.vault_changed().unwrap().contains(&e.database) && a.app.vault_changed().is_none());

        // the second one already had data: asks which one wins
        b.to_spend("Test", 1_00);
        enter(&b);
        b.wait_for("ask", |s| s["choose"] == true);
        assert_eq!(b.names(), ["Test"], "nothing changes before the choice");
        b.ok(json!({"cmd": "choose_data", "side": "bank"}));
        assert_eq!(b.names(), ["Rent"]);
        b.up_to_date();

        // b goes offline (a port where nobody listens) and keeps working
        let correct = b.app.lock_state().address.clone();
        b.app.lock_state().address.as_mut().unwrap().port = 1;
        b.to_spend("bakery", 15_00);
        b.to_spend("Uber", 23_00);
        b.wait_for("notice the connection dropped", |s| s["state"] == "warning");
        assert_eq!(b.names(), ["Rent", "Uber", "bakery"]);
        a.to_spend("Bakery", 15_00);
        a.up_to_date();

        // it is back: counts what is waiting, and nothing was sent yet
        let go_back = |c: &Phone| {
            let mut d = c.app.lock_state();
            (d.address, d.next_at) = (correct.clone(), Instant::now());
            drop(d);
            c.app.wake();
            c.wait_for("ask whether to relink", |s| s["relink"] == true);
        };
        go_back(&b);
        assert_eq!(b.ok(json!({"cmd": "relink"}))["items"].as_array().unwrap().len(), 2);
        b.ok(json!({"cmd": "relink_postpone"}));
        a.up_to_date();
        assert_eq!(a.names(), ["Rent", "Bakery"]);
        assert_eq!(b.ok(json!({"cmd": "news"}))["sync"]["state"], "relink");

        // opened the app again: asks once more, and now it goes, without the repeated one
        b.ok(json!({"cmd": "set_visible", "visible": false}));
        b.ok(json!({"cmd": "set_visible", "visible": true}));
        b.wait_for("ask again", |s| s["relink"] == true);
        let v = b.ok(json!({"cmd": "relink"}));
        assert_eq!((v["doubt"]["value"].as_str(), v["doubt"]["same"]["name"].as_str()), (Some("$15.00"), Some("Bakery")));
        assert!(b.ok(json!({"cmd": "relink_answer", "send": false}))["doubt"].is_null());
        b.ok(json!({"cmd": "relink_confirm"}));
        b.up_to_date();
        a.up_to_date();
        assert_eq!(a.names(), ["Rent", "Bakery", "Uber"]);
        assert_eq!(b.names(), a.names());

        // the mascot goals reach the other device
        a.ok(json!({"cmd": "set_goal", "which": 2, "value": 10_000_00}));
        a.up_to_date();
        b.up_to_date();
        assert_eq!(b.ok(json!({"cmd": "settings"}))["goals"], json!([500_00, 1_000_00, 10_000_00]));

        // only on this phone: nothing leaves, nothing asks
        b.ok(json!({"cmd": "go_local"}));
        b.to_spend("Hidden", 2_00);
        a.up_to_date();
        assert_eq!(a.names().len(), 3);
    }
}
