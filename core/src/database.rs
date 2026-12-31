//! PostgreSQL connection: address, tables, writing and reading the data.
//! It all runs on its own thread so the screen never freezes waiting for the internet.

use crate::mood::valid_goals;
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
const SCHEMA_VERSION: i32 = 5;

// ---------------------------------------------------------------------- address

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Address {
    pub host: String,
    #[serde(rename = "porta")]
    pub port: u16,
    #[serde(rename = "usuario")]
    pub user: String,
    #[serde(rename = "senha")]
    pub password: String,
    #[serde(rename = "banco")]
    pub database: String,
    /// The user agreed to connect even without encryption.
    #[serde(default)]
    #[serde(rename = "aceita_sem_tls")]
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
            .ok_or("A linha precisa começar com postgresql://")?;
        let (login, target) = rest.rsplit_once('@').ok_or("Falta o @ entre a senha e o endereço do banco.")?;
        let (user, password) = login.split_once(':').ok_or("Falta a senha depois do usuário.")?;
        let target = target.split('?').next().unwrap_or("");
        let (server, database) = target.split_once('/').ok_or("Falta o nome do banco no final do endereço.")?;
        let (host, port) = match server.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| "A porta precisa ser um número.")?),
            None => (server, 5432),
        };
        if host.is_empty() || user.is_empty() || database.is_empty() {
            return Err("Endereço incompleto. Copie a linha inteira do painel da hospedagem.".into());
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
        format!("{} em {}", self.database, self.host)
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
            Failure::NoConnection => "Não consegui falar com o banco. Confira a internet e o endereço.".into(),
            Failure::NoTls => "Este banco não aceita conexão criptografada.".into(),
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
                Failure::Other("Usuário ou senha do banco incorretos.".into())
            } else if *c == SqlState::INVALID_CATALOG_NAME {
                Failure::Other("Esse banco de dados não existe no servidor.".into())
            } else if *c == SqlState::INSUFFICIENT_PRIVILEGE {
                Failure::Other("Esse usuário não tem permissão para criar ou alterar as tabelas.".into())
            } else if c.code().starts_with("57") || c.code().starts_with("53") || c.code().starts_with("08") {
                Failure::NoConnection
            } else {
                Failure::Other(format!("O banco recusou a operação: {}", db.message()))
            };
        }
        let text = error_chain(&e);
        if text.contains("server does not support TLS") {
            Failure::NoTls
        } else if text.contains("performing TLS handshake") {
            Failure::Other("O certificado de segurança do banco não é válido.".into())
        } else if text.contains("serializ") {
            Failure::Other(format!("Resposta inesperada do banco: {text}"))
        } else {
            Failure::NoConnection
        }
    }
}

type Res<T> = Result<T, Failure>;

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

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS cofrinho (
    unico      boolean PRIMARY KEY DEFAULT true CHECK (unico),
    banco_id   text    NOT NULL,
    versao     integer NOT NULL,
    revisao    bigint  NOT NULL DEFAULT 0,
    moeda      text    NOT NULL DEFAULT 'BRL',
    metas      bigint[] NOT NULL DEFAULT '{50000,100000,200000}'
);
CREATE TABLE IF NOT EXISTS contas (
    id    bigint PRIMARY KEY,
    nome  text   NOT NULL,
    tipo  text   NOT NULL CHECK (tipo IN ('Banco', 'Dinheiro')),
    cor   text   NOT NULL
);
CREATE TABLE IF NOT EXISTS categorias (
    id               bigint PRIMARY KEY,
    nome             text   NOT NULL,
    tipo             text   NOT NULL CHECK (tipo IN ('Despesa', 'Receita')),
    cor              text   NOT NULL,
    limite_centavos  bigint NOT NULL DEFAULT 0,
    limite_desde     date,
    limite_sobra     bigint NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS lancamentos (
    id              bigint PRIMARY KEY,
    data            date   NOT NULL,
    descricao       text   NOT NULL,
    valor_centavos  bigint NOT NULL CHECK (valor_centavos >= 0),
    tipo            text   NOT NULL CHECK (tipo IN ('Despesa', 'Receita')),
    categoria_id    bigint,
    pagamento       text   NOT NULL DEFAULT '',
    observacao      text   NOT NULL DEFAULT '',
    conta_id        bigint,
    fatura          boolean NOT NULL DEFAULT false,
    pago_em         date
);
CREATE INDEX IF NOT EXISTS lancamentos_data ON lancamentos (data);
CREATE TABLE IF NOT EXISTS movimentacoes (
    id              bigint PRIMARY KEY,
    data            date   NOT NULL,
    de_conta        bigint,
    para_conta      bigint,
    valor_centavos  bigint NOT NULL CHECK (valor_centavos >= 0),
    descricao       text   NOT NULL DEFAULT ''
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

fn parse_kind(s: &str) -> Kind {
    if s == "Receita" {
        Kind::Income
    } else {
        Kind::Expense
    }
}

fn by_kind(k: AccountKind) -> &'static str {
    match k {
        AccountKind::Bank => "Banco",
        AccountKind::Cash => "Dinheiro",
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
        let sql = sql_upsert("contas", &[("id", "bigint"), ("nome", "text"), ("tipo", "text"), ("cor", "text")], new);
        c.execute(
            &sql,
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| text(&r.name)),
                &column!(v, |r| by_kind(r.kind)),
                &column!(v, |r| color_text(r.color)),
            ],
        )?;
    }
    for (v, new) in chunks_sql(&d.categories_page).into_iter().filter(|x| !x.0.is_empty()) {
        let cols = [("id", "bigint"), ("nome", "text"), ("tipo", "text"), ("cor", "text"), ("limite_centavos", "bigint"), ("limite_desde", "date"), ("limite_sobra", "bigint")];
        c.execute(
            &sql_upsert("categorias", &cols, new),
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| text(&r.name)),
                &column!(v, |r| r.kind.label()),
                &column!(v, |r| color_text(r.color)),
                &column!(v, |r| r.budget_cents),
                &column!(v, |r| r.limit_since),
                &column!(v, |r| r.limit_carry),
            ],
        )?;
    }
    for (v, new) in chunks_sql(&d.tx_count).into_iter().filter(|x| !x.0.is_empty()) {
        let cols = [
            ("id", "bigint"),
            ("data", "date"),
            ("descricao", "text"),
            ("valor_centavos", "bigint"),
            ("tipo", "text"),
            ("categoria_id", "bigint"),
            ("pagamento", "text"),
            ("observacao", "text"),
            ("conta_id", "bigint"),
            ("fatura", "boolean"),
            ("pago_em", "date"),
        ];
        c.execute(
            &sql_upsert("lancamentos", &cols, new),
            &[
                &column!(v, |r| r.id as i64),
                &column!(v, |r| r.date),
                &column!(v, |r| text(&r.description)),
                &column!(v, |r| r.amount_cents),
                &column!(v, |r| r.kind.label()),
                &column!(v, |r| r.category_id.map(|i| i as i64)),
                &column!(v, |r| text(&r.payment)),
                &column!(v, |r| text(&r.notes)),
                &column!(v, |r| r.account_id.map(|i| i as i64)),
                &column!(v, |r| r.is_bill),
                &column!(v, |r| r.paid_on),
            ],
        )?;
    }
    for (v, new) in chunks_sql(&d.movements).into_iter().filter(|x| !x.0.is_empty()) {
        let cols = [
            ("id", "bigint"),
            ("data", "date"),
            ("de_conta", "bigint"),
            ("para_conta", "bigint"),
            ("valor_centavos", "bigint"),
            ("descricao", "text"),
        ];
        c.execute(
            &sql_upsert("movimentacoes", &cols, new),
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
        c.execute("UPDATE cofrinho SET moeda = $1", &[m])?;
    }
    if let Some(m) = &d.goals {
        c.execute("UPDATE cofrinho SET metas = $1", &[&m.to_vec()])?;
    }
    to_remove(c, "contas", &d.accounts.removed)?;
    to_remove(c, "categorias", &d.categories_page.removed)?;
    to_remove(c, "lancamentos", &d.tx_count.removed)?;
    to_remove(c, "movimentacoes", &d.movements.removed)
}

fn read_everything(c: &mut impl GenericClient) -> Res<Data> {
    let id = |r: &postgres::Row, i: usize| r.get::<_, i64>(i) as u64;
    let opt = |r: &postgres::Row, i: usize| r.get::<_, Option<i64>>(i).map(|v| v as u64);
    let mut d = Data::empty();
    d.accounts = c
        .query("SELECT id, nome, tipo, cor FROM contas ORDER BY id", &[])?
        .iter()
        .map(|r| Account {
            id: id(r, 0),
            name: r.get(1),
            kind: if r.get::<_, &str>(2) == "Dinheiro" { AccountKind::Cash } else { AccountKind::Bank },
            color: parse_color(r.get(3)),
        })
        .collect();
    d.categories = c
        .query("SELECT id, nome, tipo, cor, limite_centavos, limite_desde, limite_sobra FROM categorias ORDER BY id", &[])?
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
            "SELECT id, data, descricao, valor_centavos, tipo, categoria_id, pagamento, observacao, conta_id,
                    fatura, pago_em
             FROM lancamentos ORDER BY id",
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
        .query("SELECT id, data, de_conta, para_conta, valor_centavos, descricao FROM movimentacoes ORDER BY id", &[])?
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
    let r = c.query_one("SELECT moeda, metas FROM cofrinho", &[])?;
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
    let exists = cli.query_one("SELECT to_regclass('public.cofrinho') IS NOT NULL", &[])?.get::<_, bool>(0);
    if exists && c.offline && c.base.is_some() {
        let mut tx = cli.build_transaction().isolation_level(postgres::IsolationLevel::RepeatableRead).read_only(true).start()?;
        if let Some(r) = tx.query_opt("SELECT banco_id, revisao, versao FROM cofrinho", &[])? {
            let (id, revision, version): (String, i64, i32) = (r.get(0), r.get(1), r.get(2));
            // another database, or one restored from a backup, follows the usual path
            if Some(&id) == c.database_id.as_ref() && revision >= c.revision && version == SCHEMA_VERSION {
                let remote = read_everything(&mut tx)?;
                return Ok(Some(SyncResult { remote, database_id: id, revision, replaced: false, read_only_pass: true }));
            }
        }
    }
    if exists && !c.pending() {
        let r = cli.query_opt("SELECT banco_id, revisao, versao FROM cofrinho", &[])?;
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
    let goal = tx.query_opt("SELECT banco_id, versao, revisao FROM cofrinho FOR UPDATE", &[])?;
    let (database_id, revision, replaced) = match goal {
        None => {
            // New (or wiped) database: receives everything that exists here.
            let database_id: String = tx.query_one("SELECT gen_random_uuid()::text", &[])?.get(0);
            let mut empty = Data::empty();
            empty.dark_mode = c.data.dark_mode;
            write_to(&mut tx, &DataDiff::between(&empty, &c.data))?;
            tx.execute(
                "INSERT INTO cofrinho (banco_id, versao, revisao, moeda, metas) VALUES ($1, $2, 1, $3, $4)",
                &[&database_id, &SCHEMA_VERSION, &c.data.currency, &c.data.goals.to_vec()],
            )?;
            (database_id, 1, false)
        }
        Some(r) => {
            let (id, version, rev): (String, i32, i64) = (r.get(0), r.get(1), r.get(2));
            if version > SCHEMA_VERSION {
                return Err(Failure::Other("O banco foi atualizado por uma versão mais nova do app. Atualize este também.".into()));
            }
            if version < SCHEMA_VERSION {
                tx.batch_execute(
                    "ALTER TABLE lancamentos ADD COLUMN IF NOT EXISTS fatura boolean NOT NULL DEFAULT false;
                     ALTER TABLE lancamentos ADD COLUMN IF NOT EXISTS pago_em date;
                     ALTER TABLE cofrinho ADD COLUMN IF NOT EXISTS moeda text NOT NULL DEFAULT 'BRL';
                     ALTER TABLE cofrinho ADD COLUMN IF NOT EXISTS metas bigint[] NOT NULL DEFAULT '{50000,100000,200000}';
                     ALTER TABLE categorias ADD COLUMN IF NOT EXISTS limite_desde date;
                     ALTER TABLE categorias ADD COLUMN IF NOT EXISTS limite_sobra bigint NOT NULL DEFAULT 0;
                     UPDATE categorias SET limite_desde = date_trunc('month', current_date)::date
                      WHERE limite_centavos > 0 AND limite_desde IS NULL",
                )?;
                tx.execute("UPDATE cofrinho SET versao = $1", &[&SCHEMA_VERSION])?;
            }
            match &c.base {
                // Restored from a backup: what is in the database now wins.
                Some(base) if c.database_id.as_ref() == Some(&id) && rev >= c.revision => {
                    let d = DataDiff::between(base, &c.data);
                    if d.empty() {
                        (id, rev, false)
                    } else {
                        write_to(&mut tx, &d)?;
                        tx.execute("UPDATE cofrinho SET revisao = revisao + 1", &[])?;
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
    com: Option<Address>,
}

impl Session {
    /// Sends what changed and brings the news. `None` = nothing changed on either side.
    pub fn swap(&mut self, e: &Address, c: &LocalCopy) -> Result<Option<SyncResult>, Failure> {
        if self.com.as_ref() != Some(e) {
            (self.cli, self.com) = (None, Some(e.clone()));
        }
        attempt(&mut self.cli, Some(e), c)
    }
}

fn attempt(cli: &mut Option<Client>, e: Option<&Address>, c: &LocalCopy) -> Res<Option<SyncResult>> {
    let e = e.ok_or_else(|| Failure::Other("Nenhum banco configurado.".into()))?;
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
            Device { c: LocalCopy::new_version(d), cli: None, e: e.clone() }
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
                category_id: self.c.data.find_category("Mercado", Kind::Expense),
                payment: "Pix".into(),
                notes: "ação 'aspas' \"duplas\"".into(),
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
        let mut cel = Device::new(&e, Data::with_defaults());
        cel.sync();
        pc.to_spend("Padaria", 1500);
        pc.sync();
        cel.to_spend("padaria", 1500);
        cel.to_spend("Uber", 2300);
        cel.c.offline = true;

        let r = attempt(&mut cel.cli, Some(&e), &cel.c).unwrap().unwrap();
        assert!(r.read_only_pass && r.remote.transactions.len() == 1);
        assert!(pc.sync().is_none(), "nada chegou ao banco");
        let mut v = Relink::between(cel.c.base.as_ref().unwrap(), &cel.c.data, &r.remote).unwrap();
        assert_eq!((v.items.len(), v.account()), (2, (1, 1)));
        v.answer(false);
        v.finish_relink(&mut cel.c.data);
        cel.c.offline = false;
        cel.sync();
        pc.sync();
        let mut d = pc.descs();
        d.sort();
        assert_eq!(d, ["Padaria", "Uber"]);
        assert_eq!(cel.descs().len(), 2);
    }

    #[test]
    fn two_devices_on_the_same_database() {
        let Some(e) = clean_database("t_two") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.to_spend("antigo", 1000);
        let account = pc.c.data.default_account();
        let id = pc.c.data.new_id();
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        pc.c.data.transfers.push(Transfer { id, date: today, from: None, to: account, amount_cents: 5000, description: "Saldo inicial".into() });
        let before = pc.c.data.clone();
        let r = pc.sync().unwrap();
        assert!(!r.replaced);
        assert!(DataDiff::between(&before, &pc.c.data).empty(), "o que volta do banco é idêntico ao enviado");
        assert_eq!(pc.c.data.balance_until(today), 4000);
        assert!(pc.sync().is_none(), "sem mudanças não há o que fazer");

        // a new phone joins with default data and gets the one in the database, without mixing
        let mut cel = Device::new(&e, Data::with_defaults());
        assert!(cel.sync().unwrap().replaced);
        assert!(DataDiff::between(&pc.c.data, &cel.c.data).empty());

        // both add entries at the same time, without internet between them
        let a = pc.to_spend("do pc", 100);
        let b = cel.to_spend("do celular", 200);
        assert_ne!(a, b);
        pc.sync();
        cel.sync();
        pc.sync();
        assert_eq!(pc.descs(), cel.descs());
        assert_eq!(pc.c.data.transactions.len(), 3);

        // one deletes, the other edits the same row: it stays deleted
        cel.c.data.transactions.retain(|t| t.id != a);
        cel.sync();
        pc.c.data.transactions.iter_mut().find(|t| t.id == a).unwrap().amount_cents = 999;
        pc.sync();
        assert!(!pc.descs().contains(&"do pc"));

        // an edit reaches the other side
        pc.c.data.transactions.iter_mut().find(|t| t.id == b).unwrap().amount_cents = 250;
        pc.sync();
        cel.sync();
        assert_eq!(cel.c.data.transactions.iter().find(|t| t.id == b).unwrap().amount_cents, 250);
    }

    #[test]
    fn wiped_database_does_not_erase_the_pc_and_restored_backup_wins() {
        let Some(e) = clean_database("t_wiped") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.to_spend("one", 100);
        pc.sync();
        // the host lost everything: the PC sends it back instead of erasing itself
        open_connection(&e).unwrap().batch_execute("DROP TABLE cofrinho, contas, categorias, lancamentos, movimentacoes").unwrap();
        pc.sync();
        assert_eq!(pc.descs(), ["one"]);
        let mut other = Device::new(&e, Data::with_defaults());
        other.sync();
        assert_eq!(other.descs(), ["one"]);
        // old backup restored: the revision goes back, and the app tells it replaced the data
        pc.to_spend("two", 100);
        pc.sync();
        open_connection(&e).unwrap().batch_execute("DELETE FROM lancamentos WHERE descricao = 'two'; UPDATE cofrinho SET revisao = 1").unwrap();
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
        let mut cel = Device::new(&e, Data::with_defaults());
        cel.sync();
        let view = |a: &Device| a.c.data.transactions.iter().find(|t| t.id == id).map(|t| (t.date, t.is_bill, t.paid_on)).unwrap();
        assert_eq!(view(&cel), (day(10), true, None));
        for paid in [Some(day(8)), None] {
            cel.c.data.transactions.iter_mut().find(|t| t.id == id).unwrap().paid_on = paid;
            cel.sync();
            pc.sync();
            assert_eq!(view(&pc), (day(10), true, paid));
        }
    }

    /// Database created by the first version of the app, without the bill columns.
    #[test]
    fn old_database_gains_the_new_columns() {
        let Some(e) = clean_database("t_old") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        pc.to_spend("antigo", 700);
        pc.sync();
        open_connection(&e)
            .unwrap()
            .batch_execute("ALTER TABLE lancamentos DROP COLUMN fatura, DROP COLUMN pago_em;
                 ALTER TABLE cofrinho DROP COLUMN moeda, DROP COLUMN metas; UPDATE cofrinho SET versao = 1;
                 ALTER TABLE categorias DROP COLUMN limite_desde, DROP COLUMN limite_sobra;
                 UPDATE categorias SET limite_centavos = 50000 WHERE nome = 'Lazer'")
            .unwrap();
        assert!(!pc.sync().unwrap().replaced, "atualizar as tabelas não troca os dados");
        assert_eq!(pc.descs(), ["antigo"]);
        assert!(pc.sync().is_none());
        let leisure = pc.c.data.categories.iter().find(|c| c.name == "Lazer").unwrap();
        assert!(leisure.budget_cents == 50000 && leisure.limit_since.is_some(), "limite antigo começa a acumular agora");
        pc.c.data.transactions[0].is_bill = true;
        assert_eq!(pc.c.data.currency, "BRL");
        pc.c.data.currency = "EUR".into();
        assert_eq!(pc.c.data.goals, crate::mood::DEFAULT_GOALS);
        pc.c.data.goals = [250_000, 500_000, 1_000_000];
        pc.sync();
        let mut cel = Device::new(&e, Data::with_defaults());
        cel.sync();
        assert!(cel.c.data.transactions[0].is_bill && cel.c.data.transactions[0].amount_cents == 700);
        assert_eq!(cel.c.data.currency, "EUR", "a moeda principal vale para todos os aparelhos");
        assert_eq!(cel.c.data.goals, [250_000, 500_000, 1_000_000], "as metas do mascote também");
    }

    /// The limit and its accumulated leftover apply on every device.
    #[test]
    fn limits_between_two_devices() {
        let Some(e) = clean_database("t_limits") else { return };
        let mut pc = Device::new(&e, Data::with_defaults());
        let groceries = pc.c.data.find_category("Mercado", Kind::Expense);
        pc.c.data.set_limit(groceries.unwrap(), 120000, (2027, 1));
        pc.to_spend("compra", 90000);
        let t = pc.c.data.transactions.last_mut().unwrap();
        (t.date, t.category_id) = (NaiveDate::from_ymd_opt(2027, 1, 9).unwrap(), groceries);
        pc.sync();
        let mut cel = Device::new(&e, Data::with_defaults());
        cel.sync();
        assert_eq!(cel.c.data.limits((2027, 2))[0].total(), 150000);
        // the phone changes the limit in February: January's leftover stays on the PC
        cel.c.data.set_limit(groceries.unwrap(), 100000, (2027, 2));
        cel.sync();
        pc.sync();
        let l = &pc.c.data.limits((2027, 2))[0];
        assert_eq!((l.monthly, l.leftover), (100000, 30000));
        assert_eq!(pc.c.data.categories, cel.c.data.categories);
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
        assert_eq!(failure(&e), Failure::NoTls, "nunca cai para conexão aberta sozinho");
        e.allow_without_tls = true;
        let valid = e.clone();
        e.password = "errada".into();
        assert!(failure(&e).text().contains("senha"));
        e = valid.clone();
        e.database = "missing".into();
        assert!(failure(&e).text().contains("não existe"));
        e = valid;
        e.port = 1;
        assert_eq!(failure(&e), Failure::NoConnection);
    }
}
