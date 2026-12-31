//! PostgreSQL connection: address, tables, writing and reading the data.
//! It all runs on its own thread so the screen never freezes waiting for the internet.

use crate::mood::valid_goals;
use crate::t;
use crate::model::{Account, AccountKind, Category, Data, Kind, Transaction, Transfer};
use crate::sync::{LocalCopy, Delta, DataDiff};
use postgres::config::SslMode;
use postgres::error::SqlState;
use postgres::{Client, GenericClient};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// Lock used only while creating the tables (two devices starting at the same time).
const LOCK_KEY: i64 = 0x0C0F_2142;
/// Goes up when old apps can no longer use the tables.
const SCHEMA_VERSION: i32 = 6;

// ---------------------------------------------------------------------- address

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Address {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: String,
    /// The user agreed to connect even without encryption.
    #[serde(default)]
    pub allow_without_tls: bool,
}

impl Address {
    /// Reads `postgresql://user:password@host:port/database`. The password may have `@`, `:` and
    /// `/` unencoded, because that is how hosting panels usually show it.
    pub fn read(text: &str) -> Result<Address, String> {
        let t = text.trim().trim_matches('"');
        let rest = t
            .strip_prefix("postgresql://")
            .or_else(|| t.strip_prefix("postgres://"))
            .ok_or(t!("The line must start with postgresql://"))?;
        let (login, target) = rest.rsplit_once('@').ok_or(t!("The @ between the password and the database address is missing."))?;
        let (user, password) = login.split_once(':').ok_or(t!("The password after the user is missing."))?;
        let target = target.split('?').next().unwrap_or("");
        let (server, database) = target.split_once('/').ok_or(t!("The name of the database at the end of the address is missing."))?;
        let (host, port) = match server.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| t!("The port must be a number."))?),
            None => (server, 5432),
        };
        if host.is_empty() || user.is_empty() || database.is_empty() {
            return Err(t!("Incomplete address. Copy the whole line from the panel of your host.").into());
        }
        Ok(Address {
            host: host.into(),
            port,
            user: decode(user),
            password: decode(password),
            database: decode(database),
            allow_without_tls: false,
        })
    }

    /// To show on screen, without user or password.
    pub fn summary(&self) -> String {
        t!("{database} at {host}", database = self.database, host = self.host)
    }
}

/// Turns %40 into @ etc. A lone % stays as it is.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(a), Some(c)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((a * 16 + c) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

// ---------------------------------------------------------------------- errors

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// Network down or server stopped: tries again by itself.
    NoConnection,
    /// The server does not offer an encrypted connection.
    NoTls,
    /// Needs the user to act.
    Other(String),
}

impl Failure {
    pub fn text(&self) -> String {
        match self {
            Failure::NoConnection => t!("Could not reach the database. Check the internet and the address.").into(),
            Failure::NoTls => t!("This database does not accept encrypted connections.").into(),
            Failure::Other(m) => m.clone(),
        }
    }
}

/// The whole chain of causes; the driver messages never include the password.
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut source = e.source();
    while let Some(f) = source {
        s.push_str(": ");
        s.push_str(&f.to_string());
        source = f.source();
    }
    s
}

impl From<postgres::Error> for Failure {
    fn from(e: postgres::Error) -> Self {
        if let Some(db) = e.as_db_error() {
            let c = db.code();
            return if *c == SqlState::INVALID_PASSWORD || *c == SqlState::INVALID_AUTHORIZATION_SPECIFICATION {
                Failure::Other(t!("Wrong user or password for the database.").into())
            } else if *c == SqlState::INVALID_CATALOG_NAME {
                Failure::Other(t!("That database does not exist on the server.").into())
            } else if *c == SqlState::INSUFFICIENT_PRIVILEGE {
                Failure::Other(t!("That user is not allowed to create or change the tables.").into())
            } else if c.code().starts_with("57") || c.code().starts_with("53") || c.code().starts_with("08") {
                Failure::NoConnection
            } else {
                Failure::Other(t!("The database refused the operation: {error}", error = db.message()))
            };
        }
        let text = error_chain(&e);
        if text.contains("server does not support TLS") {
            Failure::NoTls
        } else if text.contains("performing TLS handshake") {
            Failure::Other(t!("The security certificate of the database is not valid.").into())
        } else if text.contains("serializ") {
            Failure::Other(t!("Unexpected answer from the database: {error}", error = text))
        } else {
            Failure::NoConnection
        }
    }
}

pub(crate) type Res<T> = Result<T, Failure>;

// ---------------------------------------------------------------------- connection and tables

/// The encryption of Windows itself.
#[cfg(feature = "tls-system")]
fn encryption() -> Res<postgres_native_tls::MakeTlsConnector> {
    let tls = native_tls::TlsConnector::new().map_err(|e| Failure::Other(e.to_string()))?;
    Ok(postgres_native_tls::MakeTlsConnector::new(tls))
}

/// Encryption that ships with the app, with Mozilla's list of certificates.
#[cfg(not(feature = "tls-system"))]
#[allow(deprecated)] // the other provider does not compile for Android without more tools
fn encryption() -> Res<tokio_postgres_rustls::MakeRustlsConnect> {
    let root_store = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let tls_provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let c = rustls::ClientConfig::builder_with_provider(tls_provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Failure::Other(e.to_string()))?
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Ok(tokio_postgres_rustls::MakeRustlsConnect::new(c))
}

fn open_connection(e: &Address) -> Res<Client> {
    let mut c = postgres::Config::new();
    c.host(&e.host)
        .port(e.port)
        .user(&e.user)
        .password(&e.password)
        .dbname(&e.database)
        .application_name("BuckMe")
        .connect_timeout(Duration::from_secs(10))
        .keepalives_idle(Duration::from_secs(30))
        // Uses encryption whenever the server offers it.
        .ssl_mode(if e.allow_without_tls { SslMode::Prefer } else { SslMode::Require });
    let mut cli = c.connect(encryption()?)?;
    cli.batch_execute("SET statement_timeout = '20s'; SET lock_timeout = '10s'; SET search_path = public")?;
    Ok(cli)
}

pub(crate) const TABLES: &str = "
CREATE TABLE IF NOT EXISTS buckme_settings (
    single_row      boolean  PRIMARY KEY DEFAULT true CHECK (single_row),
    database_id     text     NOT NULL,
    schema_version  integer  NOT NULL,
    revision        bigint   NOT NULL,
    currency        text     NOT NULL,
    goals           bigint[] NOT NULL
);
CREATE TABLE IF NOT EXISTS buckme_accounts (
    id     bigint PRIMARY KEY,
    name   text   NOT NULL,
    kind   text   NOT NULL CHECK (kind IN ('bank', 'cash')),
    color  text   NOT NULL
);
CREATE TABLE IF NOT EXISTS buckme_categories (
    id           bigint PRIMARY KEY,
    name         text   NOT NULL,
    kind         text   NOT NULL CHECK (kind IN ('expense', 'income')),
    color        text   NOT NULL,
    limit_cents  bigint NOT NULL DEFAULT 0,
    limit_since  date,
    limit_carry  bigint NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS buckme_transactions (
    id            bigint  PRIMARY KEY,
    date          date    NOT NULL,
    description   text    NOT NULL,
    amount_cents  bigint  NOT NULL CHECK (amount_cents >= 0),
    kind          text    NOT NULL CHECK (kind IN ('expense', 'income')),
    category_id   bigint,
    payment       text    NOT NULL DEFAULT '',
    notes         text    NOT NULL DEFAULT '',
    account_id    bigint,
    is_bill       boolean NOT NULL DEFAULT false,
    paid_on       date
);
CREATE INDEX IF NOT EXISTS buckme_transactions_date ON buckme_transactions (date);
CREATE TABLE IF NOT EXISTS buckme_transfers (
    id            bigint PRIMARY KEY,
    date          date   NOT NULL,
    from_account  bigint,
    to_account    bigint,
    amount_cents  bigint NOT NULL CHECK (amount_cents >= 0),
    description   text   NOT NULL DEFAULT ''
);
";

/// PostgreSQL does not accept the null character, which shows up in badly encoded CSV.
/// A single one would block everything else from being sent.
fn text(s: &str) -> String {
    s.replace('\0', "")
}

fn color_text(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn parse_color(s: &str) -> [u8; 3] {
    let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x8c99ae);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn kind_code(k: Kind) -> &'static str {
    match k {
        Kind::Expense => "expense",
        Kind::Income => "income",
    }
}

fn parse_kind(s: &str) -> Kind {
    if s == "income" {
        Kind::Income
    } else {
        Kind::Expense
    }
}

fn account_kind_code(k: AccountKind) -> &'static str {
    match k {
        AccountKind::Bank => "bank",
        AccountKind::Cash => "cash",
    }
}

/// A column as a list: each table goes whole in a single command,
/// so importing a thousand transactions costs one network trip, not a thousand.
macro_rules! column {
    ($v:expr, $f:expr) => {
        $v.iter().map($f).collect::<Vec<_>>()
    };
}

/// New ones use INSERT (repeating the upload does not duplicate); changed ones use UPDATE, so
/// what was deleted on another device does not come back.
fn sql_upsert(table: &str, split_columns: &[(&str, &str)], new: bool) -> String {
    let names: Vec<&str> = split_columns.iter().map(|c| c.0).collect();
    let lists: Vec<String> = split_columns.iter().enumerate().map(|(i, c)| format!("${}::{}[]", i + 1, c.1)).collect();
    let sets = |origin: &str| -> String {
        names.iter().skip(1).map(|n| format!("{n} = {origin}.{n}")).collect::<Vec<_>>().join(", ")
    };
    let (n, l) = (names.join(", "), lists.join(", "));
    if new {
        format!("INSERT INTO {table} ({n}) SELECT * FROM unnest({l}) ON CONFLICT (id) DO UPDATE SET {}", sets("excluded"))
    } else {
        format!("UPDATE {table} SET {} FROM unnest({l}) AS u({n}) WHERE {table}.id = u.id", sets("u"))
    }
}

fn to_remove(c: &mut impl GenericClient, table: &str, ids: &[u64]) -> Res<()> {
    if !ids.is_empty() {
        let ids = column!(ids, |i| *i as i64);
        c.execute(&format!("DELETE FROM {table} WHERE id = ANY($1)"), &[&ids])?;
    }
    Ok(())
}

fn chunks_sql<T>(d: &Delta<T>) -> [(&Vec<T>, bool); 2] {
    [(&d.incoming, true), (&d.changed_rows, false)]
}

fn write_to(c: &mut impl GenericClient, d: &DataDiff) -> Res<()> {
    for (v, new) in chunks_sql(&d.accounts).into_iter().filter(|x| !x.0.is_empty()) {
        let sql = sql_upsert("buckme_accounts", &[("id", "bigint"), ("name", "text"), ("kind", "text"), ("color", "text")], new);
        c.execute(
            &sql,
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| text(&r.name)),
                &column!(v, |r| account_kind_code(r.kind)),
                &column!(v, |r| color_text(r.color)),
            ],
        )?;
    }
    for (v, new) in chunks_sql(&d.categories).into_iter().filter(|x| !x.0.is_empty()) {
        let cols = [("id", "bigint"), ("name", "text"), ("kind", "text"), ("color", "text"), ("limit_cents", "bigint"), ("limit_since", "date"), ("limit_carry", "bigint")];
        c.execute(
            &sql_upsert("buckme_categories", &cols, new),
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| text(&r.name)),
                &column!(v, |r| kind_code(r.kind)),
                &column!(v, |r| color_text(r.color)),
                &column!(v, |r| r.budget_cents),
                &column!(v, |r| r.limit_since),
                &column!(v, |r| r.limit_carry),
            ],
        )?;
    }
    for (v, new) in chunks_sql(&d.transactions).into_iter().filter(|x| !x.0.is_empty()) {
        let cols = [
            ("id", "bigint"),
            ("date", "date"),
            ("description", "text"),
            ("amount_cents", "bigint"),
            ("kind", "text"),
            ("category_id", "bigint"),
            ("payment", "text"),
            ("notes", "text"),
            ("account_id", "bigint"),
            ("is_bill", "boolean"),
            ("paid_on", "date"),
        ];
        c.execute(
            &sql_upsert("buckme_transactions", &cols, new),
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| r.date),
                &column!(v, |r| text(&r.description)),
                &column!(v, |r| r.amount_cents),
                &column!(v, |r| kind_code(r.kind)),
                &column!(v, |r| r.category_id.map(|i| i as i64)),
                &column!(v, |r| text(&r.payment)),
                &column!(v, |r| text(&r.notes)),
                &column!(v, |r| r.account_id.map(|i| i as i64)),
                &column!(v, |r| r.is_bill),
                &column!(v, |r| r.paid_on),
            ],
        )?;
    }
    for (v, new) in chunks_sql(&d.transfers).into_iter().filter(|x| !x.0.is_empty()) {
        let cols = [
            ("id", "bigint"),
            ("date", "date"),
            ("from_account", "bigint"),
            ("to_account", "bigint"),
            ("amount_cents", "bigint"),
            ("description", "text"),
        ];
        c.execute(
            &sql_upsert("buckme_transfers", &cols, new),
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| r.date),
                &column!(v, |r| r.from.map(|i| i as i64)),
                &column!(v, |r| r.to.map(|i| i as i64)),
                &column!(v, |r| r.amount_cents),
                &column!(v, |r| text(&r.description)),
            ],
        )?;
    }
    if let Some(m) = &d.currency {
        c.execute("UPDATE buckme_settings SET currency = $1", &[m])?;
    }
    if let Some(m) = &d.goals {
        c.execute("UPDATE buckme_settings SET goals = $1", &[&m.to_vec()])?;
    }
    to_remove(c, "buckme_accounts", &d.accounts.removed)?;
    to_remove(c, "buckme_categories", &d.categories.removed)?;
    to_remove(c, "buckme_transactions", &d.transactions.removed)?;
    to_remove(c, "buckme_transfers", &d.transfers.removed)
}

fn read_everything(c: &mut impl GenericClient) -> Res<Data> {
    let id = |r: &postgres::Row, i: usize| r.get::<_, i64>(i) as u64;
    let opt = |r: &postgres::Row, i: usize| r.get::<_, Option<i64>>(i).map(|v| v as u64);
    let mut d = Data::empty();
    d.accounts = c
        .query("SELECT id, name, kind, color FROM buckme_accounts ORDER BY id", &[])?
        .iter()
        .map(|r| Account {
            id: id(r, 0),
            name: r.get(1),
            kind: if r.get::<_, &str>(2) == "cash" { AccountKind::Cash } else { AccountKind::Bank },
            color: parse_color(r.get(3)),
        })
        .collect();
    d.categories = c
        .query("SELECT id, name, kind, color, limit_cents, limit_since, limit_carry FROM buckme_categories ORDER BY id", &[])?
        .iter()
        .map(|r| Category {
            id: id(r, 0),
            name: r.get(1),
            kind: parse_kind(r.get(2)),
            color: parse_color(r.get(3)),
            budget_cents: r.get(4),
            limit_since: r.get(5),
            limit_carry: r.get(6),
        })
        .collect();
    d.transactions = c
        .query(
            "SELECT id, date, description, amount_cents, kind, category_id, payment, notes, account_id, is_bill, paid_on
             FROM buckme_transactions ORDER BY id",
            &[],
        )?
        .iter()
        .map(|r| Transaction {
            id: id(r, 0),
            date: r.get(1),
            description: r.get(2),
            amount_cents: r.get(3),
            kind: parse_kind(r.get(4)),
            category_id: opt(r, 5),
            payment: r.get(6),
            notes: r.get(7),
            account_id: opt(r, 8),
            is_bill: r.get(9),
            paid_on: r.get(10),
        })
        .collect();
    d.transfers = c
        .query("SELECT id, date, from_account, to_account, amount_cents, description FROM buckme_transfers ORDER BY id", &[])?
        .iter()
        .map(|r| Transfer {
            id: id(r, 0),
            date: r.get(1),
            from: opt(r, 2),
            to: opt(r, 3),
            amount_cents: r.get(4),
            description: r.get(5),
        })
        .collect();
    let r = c.query_one("SELECT currency, goals FROM buckme_settings", &[])?;
    d.currency = r.get(0);
    d.goals = valid_goals(&r.get::<_, Vec<i64>>(1));
    d.fix_next_id();
    Ok(d)
}

// ---------------------------------------------------------------------- sync

#[derive(Clone)]
pub struct SyncResult {
    /// State of the database after the upload.
    pub remote: Data,
    pub database_id: String,
    pub revision: i64,
    /// The database already had its own data (or was restored): the local data was replaced
    /// by it, and the caller must keep a copy of what was there.
    pub replaced: bool,
    /// Only read: nothing was sent from here yet.
    pub read_only_pass: bool,
}

/// Sends what changed and brings what is new. `None` = nothing changed on either side.
/// With changes made offline (`offline`), only reads: the caller asks first.
fn sync_now(cli: &mut Client, c: &LocalCopy) -> Res<Option<SyncResult>> {
    const FIND_TABLES: &str = "SELECT to_regclass('public.buckme_settings') IS NOT NULL, to_regclass('public.cofrinho') IS NOT NULL";
    let mut found = cli.query_one(FIND_TABLES, &[])?;
    if found.get(1) {
        crate::legacy::convert_database(cli, LOCK_KEY)?;
        found = cli.query_one(FIND_TABLES, &[])?;
    }
    let exists: bool = found.get(0);
    if exists && c.offline && c.base.is_some() {
        let mut tx = cli.build_transaction().isolation_level(postgres::IsolationLevel::RepeatableRead).read_only(true).start()?;
        if let Some(r) = tx.query_opt("SELECT database_id, revision, schema_version FROM buckme_settings", &[])? {
            let (id, revision, version): (String, i64, i32) = (r.get(0), r.get(1), r.get(2));
            // another database, or one restored from a backup, follows the usual path
            if Some(&id) == c.database_id.as_ref() && revision >= c.revision && version == SCHEMA_VERSION {
                let remote = read_everything(&mut tx)?;
                return Ok(Some(SyncResult { remote, database_id: id, revision, replaced: false, read_only_pass: true }));
            }
        }
    }
    if exists && !c.pending() {
        let r = cli.query_opt("SELECT database_id, revision, schema_version FROM buckme_settings", &[])?;
        if r.is_some_and(|r| Some(r.get::<_, String>(0)) == c.database_id && r.get::<_, i64>(1) == c.revision && r.get::<_, i32>(2) == SCHEMA_VERSION) {
            return Ok(None);
        }
    }

    let mut tx = cli.transaction()?;
    if !exists {
        tx.execute("SELECT pg_advisory_xact_lock($1)", &[&LOCK_KEY])?;
        tx.batch_execute(TABLES)?;
    }
    // This row is the lock of every device: one syncs at a time.
    let settings = tx.query_opt("SELECT database_id, schema_version, revision FROM buckme_settings FOR UPDATE", &[])?;
    let (database_id, revision, replaced) = match settings {
        None => {
            // New (or wiped) database: receives everything that exists here.
            let database_id: String = tx.query_one("SELECT gen_random_uuid()::text", &[])?.get(0);
            let mut empty = Data::empty();
            empty.dark_mode = c.data.dark_mode;
            write_to(&mut tx, &DataDiff::between(&empty, &c.data))?;
            tx.execute(
                "INSERT INTO buckme_settings (database_id, schema_version, revision, currency, goals) VALUES ($1, $2, 1, $3, $4)",
                &[&database_id, &SCHEMA_VERSION, &c.data.currency, &c.data.goals.to_vec()],
            )?;
            (database_id, 1, false)
        }
        Some(r) => {
            let (id, version, rev): (String, i32, i64) = (r.get(0), r.get(1), r.get(2));
            if version > SCHEMA_VERSION {
                return Err(Failure::Other(t!("A newer version of the app updated the database. Update this one too.").into()));
            }
            match &c.base {
                // Restored from a backup: what is in the database now wins.
                Some(base) if c.database_id.as_ref() == Some(&id) && rev >= c.revision => {
                    let d = DataDiff::between(base, &c.data);
                    if d.empty() {
                        (id, rev, false)
                    } else {
                        write_to(&mut tx, &d)?;
                        tx.execute("UPDATE buckme_settings SET revision = revision + 1", &[])?;
                        (id, rev + 1, false)
                    }
                }
                _ => (id, rev, true),
            }
        }
    };
    let remote = read_everything(&mut tx)?;
    tx.commit()?;
    Ok(Some(SyncResult { remote, database_id, revision, replaced, read_only_pass: false }))
}

// ---------------------------------------------------------------------- thread

enum Job {
    Address(Option<Address>),
    Sync(Box<LocalCopy>),
}

/// Talks to the database in the background.
pub struct Worker {
    tx_side: Sender<Job>,
    rx_side: Receiver<Res<Option<SyncResult>>>,
}

impl Worker {
    /// `notify` is called on every answer, so the screen can update.
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (tx_side, requests) = channel::<Job>();
        let (replies, rx_side) = channel();
        std::thread::spawn(move || {
            let mut address: Option<Address> = None;
            let mut cli: Option<Client> = None;
            while let Ok(p) = requests.recv() {
                match p {
                    Job::Address(e) => {
                        address = e;
                        cli = None;
                    }
                    Job::Sync(local_copy) => {
                        let r = attempt(&mut cli, address.as_ref(), &local_copy);
                        if replies.send(r).is_err() {
                            return;
                        }
                        notify();
                    }
                }
            }
        });
        Worker { tx_side, rx_side }
    }

    pub fn address(&self, e: Option<Address>) {
        let _ = self.tx_side.send(Job::Address(e));
    }

    pub fn sync_now(&self, c: LocalCopy) {
        let _ = self.tx_side.send(Job::Sync(Box::new(c)));
    }

    pub fn response(&self) -> Option<Res<Option<SyncResult>>> {
        self.rx_side.try_recv().ok()
    }

    pub fn wait_for(&self, t: Duration) -> Option<Res<Option<SyncResult>>> {
        self.rx_side.recv_timeout(t).ok()
    }
}

/// A direct conversation with the database, for whoever is already on its own thread.
#[derive(Default)]
pub struct Session {
    cli: Option<Client>,
    address: Option<Address>,
}

impl Session {
    /// Sends what changed and brings the news. `None` = nothing changed on either side.
    pub fn swap(&mut self, e: &Address, c: &LocalCopy) -> Result<Option<SyncResult>, Failure> {
        if self.address.as_ref() != Some(e) {
            (self.cli, self.address) = (None, Some(e.clone()));
        }
        attempt(&mut self.cli, Some(e), c)
    }
}

fn attempt(cli: &mut Option<Client>, e: Option<&Address>, c: &LocalCopy) -> Res<Option<SyncResult>> {
    let e = e.ok_or_else(|| Failure::Other(t!("No database set up.").into()))?;
    let reused = cli.as_ref().is_some_and(|c| !c.is_closed());
    if !reused {
        *cli = Some(open_connection(e)?);
    }
    let mut r = sync_now(cli.as_mut().unwrap(), c);
    // An idle connection may have dropped (PC asleep, Wi-Fi changed): reconnects once.
    if reused && r.as_ref().err() == Some(&Failure::NoConnection) {
        *cli = Some(open_connection(e)?);
        r = sync_now(cli.as_mut().unwrap(), c);
    }
    if r.is_err() {
        *cli = None;
    }
    r
}

/// Disposable databases for the tests: set BUCKME_TEST_PG.
#[cfg(any(test, feature = "test-support"))]
pub mod samples {
    use super::*;

    pub fn clean_database(name: &str) -> Option<Address> {
        let mut e = Address::read(&std::env::var("BUCKME_TEST_PG").ok()?).unwrap();
        e.allow_without_tls = true;
        let mut c = open_connection(&e).unwrap();
        c.batch_execute(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)")).unwrap();
        c.batch_execute(&format!("CREATE DATABASE {name}")).unwrap();
        e.database = name.into();
        Some(e)
    }
}

#[cfg(test)]
mod tests {
    use super::samples::*;
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn address_with_at_sign_in_password() {
        let e = Address::read(" postgresql://ana:s3nh@1:2/3.@db.example.com:4086/my_database ").unwrap();
        assert_eq!((e.user.as_str(), e.password.as_str()), ("ana", "s3nh@1:2/3."));
        assert_eq!((e.host.as_str(), e.port, e.database.as_str()), ("db.example.com", 4086, "my_database"));
        assert!(!e.summary().contains("s3nh"));
    }

    #[test]
    fn encoded_address_and_defaults() {
        let e = Address::read("postgres://u:a%40b%zz@h/b?sslmode=require").unwrap();
        assert_eq!((e.password.as_str(), e.port, e.database.as_str()), ("a@b%zz", 5432, "b"));
        assert_eq!(Address::read("postgres://u:x%4@h/b").unwrap().password, "x%4");
        for bad in ["", "mysql://u:p@h/b", "postgres://h/b", "postgres://u:p@h", "postgres://u:p@h:abc/b", "postgres://u:p@/b"] {
            assert!(Address::read(bad).is_err(), "{bad}");
        }
    }

    // ---- tests with a real PostgreSQL: set BUCKME_TEST_PG

    /// A fake device, with the same logic as the screen.
    struct Device {
        c: LocalCopy,
        cli: Option<Client>,
        e: Address,
    }

    impl Device {
        fn new(e: &Address, d: Data) -> Self {
            Device { c: LocalCopy::new(d), cli: None, e: e.clone() }
        }
        fn sync(&mut self) -> Option<SyncResult> {
            let r = attempt(&mut self.cli, Some(&self.e), &self.c).unwrap();
            if let Some(r) = &r {
                self.c.data = r.remote.clone();
                self.c.base = Some(r.remote.clone());
                self.c.database_id = Some(r.database_id.clone());
                self.c.revision = r.revision;
            }
            r
        }
        fn to_spend(&mut self, desc: &str, v: i64) -> u64 {
            let id = self.c.data.new_id();
            self.c.data.transactions.push(Transaction {
                id,
                date: NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(),
                description: desc.into(),
                amount_cents: v,
                kind: Kind::Expense,
                category_id: self.c.data.find_category("Groceries", Kind::Expense),
                payment: "pix".into(),
                notes: "ação 'single' \"double\"".into(),
                account_id: self.c.data.default_account(),
                is_bill: false,
                paid_on: None,
            });
            id
        }
        fn descs(&self) -> Vec<&str> {
            self.c.data.transactions.iter().map(|t| t.description.as_str()).collect()
        }
    }

    /// Done offline: first it only reads, and nothing goes to the database before the answer.
    #[test]
    fn offline_work_is_only_sent_after_asking() {
        use crate::relink::Relink;
        let Some(e) = clean_database("t_relink") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.sync();
        let mut phone = Device::new(&e, Data::with_defaults());
        phone.sync();
        pc.to_spend("Bakery", 1500);
        pc.sync();
        phone.to_spend("bakery", 1500);
        phone.to_spend("Uber", 2300);
        phone.c.offline = true;

        let r = attempt(&mut phone.cli, Some(&e), &phone.c).unwrap().unwrap();
        assert!(r.read_only_pass && r.remote.transactions.len() == 1);
        assert!(pc.sync().is_none(), "nothing reached the database");
        let mut v = Relink::between(phone.c.base.as_ref().unwrap(), &phone.c.data, &r.remote).unwrap();
        assert_eq!((v.items.len(), v.position()), (2, (1, 1)));
        v.answer(false);
        v.finish_relink(&mut phone.c.data);
        phone.c.offline = false;
        phone.sync();
        pc.sync();
        let mut d = pc.descs();
        d.sort();
        assert_eq!(d, ["Bakery", "Uber"]);
        assert_eq!(phone.descs().len(), 2);
    }

    #[test]
    fn two_devices_on_the_same_database() {
        let Some(e) = clean_database("t_two") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.to_spend("old", 1000);
        let account = pc.c.data.default_account();
        let id = pc.c.data.new_id();
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        pc.c.data.transfers.push(Transfer { id, date: today, from: None, to: account, amount_cents: 5000, description: "Opening balance".into() });
        let before = pc.c.data.clone();
        let r = pc.sync().unwrap();
        assert!(!r.replaced);
        assert!(DataDiff::between(&before, &pc.c.data).empty(), "what comes back is identical to what was sent");
        assert_eq!(pc.c.data.balance_until(today), 4000);
        assert!(pc.sync().is_none(), "no changes, nothing to do");

        // a new phone joins with default data and gets the one in the database, without mixing
        let mut phone = Device::new(&e, Data::with_defaults());
        assert!(phone.sync().unwrap().replaced);
        assert!(DataDiff::between(&pc.c.data, &phone.c.data).empty());

        // both add entries at the same time, without internet between them
        let a = pc.to_spend("from the pc", 100);
        let b = phone.to_spend("from the phone", 200);
        assert_ne!(a, b);
        pc.sync();
        phone.sync();
        pc.sync();
        assert_eq!(pc.descs(), phone.descs());
        assert_eq!(pc.c.data.transactions.len(), 3);

        // one deletes, the other edits the same row: it stays deleted
        phone.c.data.transactions.retain(|t| t.id != a);
        phone.sync();
        pc.c.data.transactions.iter_mut().find(|t| t.id == a).unwrap().amount_cents = 999;
        pc.sync();
        assert!(!pc.descs().contains(&"from the pc"));

        // an edit reaches the other side
        pc.c.data.transactions.iter_mut().find(|t| t.id == b).unwrap().amount_cents = 250;
        pc.sync();
        phone.sync();
        assert_eq!(phone.c.data.transactions.iter().find(|t| t.id == b).unwrap().amount_cents, 250);
    }

    #[test]
    fn wiped_database_does_not_erase_the_pc_and_restored_backup_wins() {
        let Some(e) = clean_database("t_wiped") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.to_spend("one", 100);
        pc.sync();
        // the host lost everything: the PC sends it back instead of erasing itself
        open_connection(&e).unwrap().batch_execute("DROP TABLE buckme_settings, buckme_accounts, buckme_categories, buckme_transactions, buckme_transfers").unwrap();
        pc.sync();
        assert_eq!(pc.descs(), ["one"]);
        let mut other = Device::new(&e, Data::with_defaults());
        other.sync();
        assert_eq!(other.descs(), ["one"]);
        // old backup restored: the revision goes back, and the app tells it replaced the data
        pc.to_spend("two", 100);
        pc.sync();
        open_connection(&e).unwrap().batch_execute("DELETE FROM buckme_transactions WHERE description = 'two'; UPDATE buckme_settings SET revision = 1").unwrap();
        assert!(pc.sync().unwrap().replaced);
        assert_eq!(pc.descs(), ["one"]);
    }

    /// A bill makes the whole round trip: created on one device, paid and undone on the other.
    #[test]
    fn bills_between_two_devices() {
        let Some(e) = clean_database("t_bills") else { return };
        let day = |d| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        let mut pc = Device::new(&e, Data::with_defaults());
        let id = pc.to_spend("Notebook (1/6)", 31990);
        let t = pc.c.data.transactions.last_mut().unwrap();
        (t.date, t.is_bill) = (day(10), true);
        pc.sync();
        let mut phone = Device::new(&e, Data::with_defaults());
        phone.sync();
        let view = |a: &Device| a.c.data.transactions.iter().find(|t| t.id == id).map(|t| (t.date, t.is_bill, t.paid_on)).unwrap();
        assert_eq!(view(&phone), (day(10), true, None));
        for paid in [Some(day(8)), None] {
            phone.c.data.transactions.iter_mut().find(|t| t.id == id).unwrap().paid_on = paid;
            phone.sync();
            pc.sync();
            assert_eq!(view(&pc), (day(10), true, paid));
        }
    }

    /// The tables of 1.0, with the rows of a device that already used them.
    fn old_database(name: &str, version: u32) -> Option<Address> {
        let e = clean_database(name)?;
        let mut c = open_connection(&e).unwrap();
        c.batch_execute(crate::legacy::OLD_TABLES).unwrap();
        c.batch_execute(
            "INSERT INTO cofrinho (banco_id, versao, revisao, moeda, metas) VALUES ('same-id', 5, 7, 'EUR', '{250000,500000,1000000}');
             INSERT INTO contas VALUES (1, 'Banco', 'Banco', '#010203'), (2, 'Carteira', 'Dinheiro', '#010203');
             INSERT INTO categorias VALUES (3, 'Lazer', 'Despesa', '#010203', 50000, '2026-11-01', -700), (4, 'Salário', 'Receita', '#010203', 0, NULL, 0);
             INSERT INTO lancamentos VALUES (1883000000000000001, '2026-12-30', 'Cinema', 700, 'Despesa', 3, 'Cartão de crédito', 'n', 1, true, '2026-12-31'),
                                            (6, '2026-12-05', 'Salário', 900000, 'Receita', 4, 'Cheque', '', 1, false, NULL);
             INSERT INTO movimentacoes VALUES (7, '2026-12-30', 1, 2, 100, 'Transferência'), (8, '2026-12-30', NULL, 2, 50, 'Saldo inicial')",
        )
        .unwrap();
        if version == 1 {
            c.batch_execute(
                "ALTER TABLE lancamentos DROP COLUMN fatura, DROP COLUMN pago_em; ALTER TABLE cofrinho DROP COLUMN moeda, DROP COLUMN metas;
                 ALTER TABLE categorias DROP COLUMN limite_desde, DROP COLUMN limite_sobra; UPDATE cofrinho SET versao = 1",
            )
            .unwrap();
        }
        Some(e)
    }

    #[test]
    fn database_of_the_first_release_becomes_english_with_everything_in_it() {
        let Some(e) = old_database("t_old", 5) else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        assert!(pc.sync().unwrap().replaced);
        let d = &pc.c.data;
        let day = |m, d| NaiveDate::from_ymd_opt(2026, m, d);
        assert_eq!((d.currency.as_str(), d.goals, pc.c.database_id.as_deref()), ("EUR", [250_000, 500_000, 1_000_000], Some("same-id")));
        assert_eq!(d.accounts.iter().map(|a| (a.name.as_str(), a.kind)).collect::<Vec<_>>(), [("Banco", AccountKind::Bank), ("Carteira", AccountKind::Cash)]);
        assert_eq!((d.categories[0].kind, d.categories[0].budget_cents, d.categories[0].limit_since, d.categories[0].limit_carry), (Kind::Expense, 50000, day(11, 1), -700));
        let t = d.transactions.iter().find(|t| t.id == 1883000000000000001).unwrap();
        assert_eq!((t.payment.as_str(), t.notes.as_str(), t.is_bill, t.paid_on, t.account_id), ("credit_card", "n", true, day(12, 31), Some(1)));
        assert_eq!((d.transactions[0].kind, d.transactions[0].payment.as_str()), (Kind::Income, "Cheque"));
        assert_eq!((d.transfers[0].name(), d.transfers[1].name()), ("Transfer".into(), "Saldo inicial".into()));
        let mut c = open_connection(&e).unwrap();
        let left: i64 = c.query_one("SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name NOT LIKE 'buckme\\_%'", &[]).unwrap().get(0);
        assert_eq!(left, 0, "no old table stays behind");
        assert!(pc.sync().is_none());
    }

    /// The device that updates keeps what it had not sent yet, and one that did not update
    /// yet brings its rows along.
    #[test]
    fn devices_go_through_the_conversion_without_losing_anything() {
        let Some(e) = old_database("t_between", 5) else { return };
        let base = {
            let mut reader = Device::new(&e, Data::with_defaults());
            reader.sync();
            reader.c.data
        };
        let mut pc = Device::new(&e, base.clone());
        (pc.c.base, pc.c.database_id, pc.c.revision) = (Some(base), Some("same-id".into()), 7);
        pc.to_spend("not sent yet", 100);
        assert!(!pc.sync().unwrap().replaced);
        assert_eq!(pc.descs().len(), 3);

        // 1.0 does not find its tables, creates them again and sends everything it has
        let mut c = open_connection(&e).unwrap();
        c.batch_execute(crate::legacy::OLD_TABLES).unwrap();
        c.batch_execute(
            "INSERT INTO cofrinho (banco_id, versao, revisao) VALUES ('another-id', 5, 1);
             INSERT INTO lancamentos (id, data, descricao, valor_centavos, tipo) VALUES (6, '2026-12-05', 'Salário', 1, 'Receita'), (9, '2026-12-31', 'From 1.0', 5, 'Despesa')",
        )
        .unwrap();
        assert!(!pc.sync().unwrap().replaced);
        assert!(pc.descs().contains(&"From 1.0") && pc.descs().len() == 4);
        assert_eq!(pc.c.data.transactions.iter().find(|t| t.id == 6).unwrap().amount_cents, 900000, "today's row wins");
        assert_eq!(pc.c.data.currency, "EUR");
    }

    /// Database created by the first test versions, without bills, currency, goals and leftovers.
    #[test]
    fn oldest_database_gains_what_it_did_not_have() {
        let Some(e) = old_database("t_oldest", 1) else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.sync();
        let d = &pc.c.data;
        assert_eq!((d.currency.as_str(), d.goals, d.transactions.len()), ("BRL", crate::mood::DEFAULT_GOALS, 2));
        assert!(d.categories[0].budget_cents == 50000 && d.categories[0].limit_since.is_some(), "an old limit starts to accumulate now");
        pc.c.data.currency = "EUR".into();
        pc.c.data.goals = [250_000, 500_000, 1_000_000];
        pc.sync();
        let mut phone = Device::new(&e, Data::with_defaults());
        phone.sync();
        assert_eq!((phone.c.data.currency.as_str(), phone.c.data.goals), ("EUR", [250_000, 500_000, 1_000_000]), "they apply to every device");
    }

    /// The limit and its accumulated leftover apply on every device.
    #[test]
    fn limits_between_two_devices() {
        let Some(e) = clean_database("t_limits") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        let groceries = pc.c.data.find_category("Groceries", Kind::Expense);
        pc.c.data.set_limit(groceries.unwrap(), 120000, (2027, 1));
        pc.to_spend("shopping", 90000);
        let t = pc.c.data.transactions.last_mut().unwrap();
        (t.date, t.category_id) = (NaiveDate::from_ymd_opt(2027, 1, 9).unwrap(), groceries);
        pc.sync();
        let mut phone = Device::new(&e, Data::with_defaults());
        phone.sync();
        assert_eq!(phone.c.data.limits((2027, 2))[0].total(), 150000);
        // the phone changes the limit in February: January's leftover stays on the PC
        phone.c.data.set_limit(groceries.unwrap(), 100000, (2027, 2));
        phone.sync();
        pc.sync();
        let l = &pc.c.data.limits((2027, 2))[0];
        assert_eq!((l.monthly, l.leftover), (100000, 30000));
        assert_eq!(pc.c.data.categories, phone.c.data.categories);
    }

    #[test]
    fn resending_does_not_duplicate_and_big_batches_are_fast() {
        let Some(e) = clean_database("t_batch") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.sync();
        for i in 0..3000 {
            pc.to_spend(&format!("n{i}"), i);
        }
        let before = pc.c.clone();
        let t = std::time::Instant::now();
        pc.sync();
        assert!(t.elapsed().as_secs() < 5);
        // the answer was lost and the app sends the same thing again
        pc.c = before;
        pc.sync();
        assert_eq!(pc.c.data.transactions.len(), 3000);
    }

    #[test]
    fn null_character_does_not_block_the_upload() {
        let Some(e) = clean_database("t_null") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.to_spend("a\0b", 100);
        pc.sync();
        assert_eq!(pc.descs(), ["ab"]);
    }

    #[test]
    fn errors_are_clear() {
        let Some(mut e) = clean_database("t_errors") else { return };
        let failure = |e: &Address| open_connection(e).err().unwrap();
        e.allow_without_tls = false;
        assert_eq!(failure(&e), Failure::NoTls, "never falls back to an open connection by itself");
        e.allow_without_tls = true;
        let valid = e.clone();
        e.password = "wrong".into();
        assert!(failure(&e).text().contains("password"));
        e = valid.clone();
        e.database = "missing".into();
        assert!(failure(&e).text().contains("does not exist"));
        e = valid;
        e.port = 1;
        assert_eq!(failure(&e), Failure::NoConnection);
    }
}
