//! BuckMe 1.0 kept its data under Portuguese names. This is the only place that still knows
//! them: it turns old files and old databases into today's, and nothing else needs to care.

use crate::database::{Res, TABLES};
use crate::model::{Data, Kind, BANK_COLOR, CASH_COLOR, DEFAULT_CATEGORIES};
use crate::sync::{LocalCopy, LOCAL_COPY_FILE};
use postgres::Client;
use serde_json::{Map, Value};
use std::path::Path;
use std::{fs, io};

// ---------------------------------------------------------------------- files

const KEYS: [(&str, &str); 24] = [
    // data
    ("limite_desde", "limit_since"),
    ("limite_sobra", "limit_carry"),
    ("fatura", "is_bill"),
    ("pago_em", "paid_on"),
    ("moeda", "currency"),
    ("metas", "goals"),
    // local copy
    ("banco_id", "database_id"),
    ("revisao", "revision"),
    ("sem_banco", "local_only"),
    ("sem_rede", "offline"),
    // exported file
    ("formato", "format_version"),
    ("exportado_em", "exported_at"),
    // database address
    ("porta", "port"),
    ("usuario", "user"),
    ("senha", "password"),
    ("banco", "database"),
    ("aceita_sem_tls", "allow_without_tls"),
    // preferences of the PC
    ("animacoes", "animations"),
    ("menu_aberto", "menu_open"),
    ("pagina_inicial", "start_page"),
    ("converter_para", "convert_to"),
    ("cotacao_minutos", "quote_minutes"),
    // preferences of the phone
    ("tema", "theme"),
    ("cartao", "card"),
];

const PAYMENTS: [(&str, &str); 7] = [
    ("Pix", "pix"),
    ("Cartão de crédito", "credit_card"),
    ("Cartão de débito", "debit_card"),
    ("Dinheiro", "cash"),
    ("Boleto", "boleto"),
    ("Transferência", "transfer"),
    ("Outro", "other"),
];

/// Descriptions the app wrote by itself. Today they are empty, and show in the language of
/// whoever is looking.
const AUTOMATIC: [&str; 2] = ["Transferência", "Ajuste de saldo"];

fn new_value(key: &str, old: &str) -> Option<&'static str> {
    let list: &[(&str, &str)] = match key {
        "kind" => &[("Despesa", "expense"), ("Receita", "income"), ("Banco", "bank"), ("Dinheiro", "cash")],
        "payment" => &PAYMENTS,
        "start_page" => &[
            ("Inicio", "Home"),
            ("Painel", "Dashboard"),
            ("Faturas", "Bills"),
            ("Contas", "Accounts"),
            ("Lancamentos", "Transactions"),
            ("Categorias", "Categories"),
            ("Cambio", "Exchange"),
        ],
        "theme" => &[("claro", "light"), ("escuro", "dark")],
        "card" => &[("roxo", "purple"), ("cinza", "gray"), ("claro", "light"), ("escuro", "dark")],
        _ => return None,
    };
    list.iter().find(|x| x.0 == old).map(|x| x.1)
}

/// Gives today's names to a JSON written by any version. What is already new stays the same.
pub fn modernize(v: &mut Value) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(modernize),
        Value::Object(fields) => {
            for (old_key, mut value) in std::mem::take(fields) {
                let key = KEYS.iter().find(|k| k.0 == old_key).map_or(old_key, |k| k.1.to_string());
                if let Some(new) = value.as_str().and_then(|old| new_value(&key, old)) {
                    value = new.into();
                }
                modernize(&mut value);
                if key == "transfers" {
                    clear_automatic(&mut value);
                }
                fields.insert(key, value);
            }
        }
        _ => {}
    }
}

fn clear_automatic(transfers: &mut Value) {
    let descriptions = transfers.as_array_mut().into_iter().flatten().filter_map(|t: &mut Value| t.get_mut("description"));
    for d in descriptions {
        if d.as_str().is_some_and(|s| AUTOMATIC.contains(&s)) {
            *d = "".into();
        }
    }
}

/// Reads any JSON of the app, from whatever version.
pub fn read_json<T: serde::de::DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    let mut v: Value = serde_json::from_str(text)?;
    modernize(&mut v);
    serde_json::from_value(v)
}

/// The local copy, or the file of the very first versions, which was only the data.
pub fn read_local_copy(text: &str) -> serde_json::Result<LocalCopy> {
    let mut v: Value = serde_json::from_str(text)?;
    modernize(&mut v);
    if v.get("data").is_none() {
        v = serde_json::json!({ "data": v });
    }
    serde_json::from_value(v)
}

/// Whether this JSON still has the old names, and so is worth a safety copy before saving over it.
pub fn is_old(text: &str) -> bool {
    fn has_old_key(m: &Map<String, Value>) -> bool {
        m.iter().any(|(k, v)| KEYS.iter().any(|x| x.0 == k) || v.as_object().is_some_and(has_old_key))
    }
    serde_json::from_str::<Value>(text).is_ok_and(|v| v.as_object().is_some_and(has_old_key))
}

const OLD_COPIES: [&str; 2] = ["copia-local.json", "dados.json"];
const OLD_PREFERENCES: &str = "ajustes.json";
const OLD_QUOTES: &str = "cotacoes.json";
const OLD_BACKUPS: [(&str, &str); 4] =
    [("antes-do-banco-", "before-database-"), ("do-banco-", "from-database-"), ("antes-de-importar-", "before-import-"), ("ilegivel-", "unreadable-")];
/// Where 1.0 kept everything on the PC, inside Documents.
pub const OLD_FOLDER: &str = "Minhas Finanças";

/// Copies the files of an old version to the names and the folder of today. The old ones
/// stay as they were, and this only happens while there is no local copy.
pub fn adopt_files(from: &Path, to: &Path) -> io::Result<()> {
    let target = to.join(LOCAL_COPY_FILE);
    let Some(old) = OLD_COPIES.iter().map(|n| from.join(n)).find(|p| p.is_file()) else { return Ok(()) };
    if target.exists() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    let preferences = from.join(OLD_PREFERENCES);
    if preferences.is_file() {
        fs::copy(preferences, to.join("preferences.json"))?;
    }
    // the local copy goes last and at once: with it in place, this never runs again
    let tmp = target.with_extension("json.tmp");
    fs::copy(old, &tmp)?;
    fs::rename(tmp, target)
}

/// On the phone nobody sees the folder, only the list of backups: the old copy becomes one
/// more of them, and nothing is left with the old names.
pub fn tidy_folder(folder: &Path, stamp: &str) {
    if !folder.join(LOCAL_COPY_FILE).exists() {
        return;
    }
    if let Some(old) = OLD_COPIES.iter().map(|n| folder.join(n)).find(|p| p.is_file()) {
        let _ = fs::rename(old, folder.join(format!("before-update-{stamp}.json")));
    }
    for old in OLD_COPIES {
        let _ = fs::remove_file(folder.join(old));
    }
    let _ = fs::remove_file(folder.join(OLD_PREFERENCES));
    let _ = fs::remove_file(folder.join(OLD_QUOTES));
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if let Some((old, new)) = OLD_BACKUPS.iter().find(|b| name.starts_with(b.0)) {
            let _ = fs::rename(file.path(), folder.join(name.replacen(old, new, 1)));
        }
    }
}

/// The default categories as they were called and colored before the new look, in the order
/// of `DEFAULT_CATEGORIES`.
const OLD_COLORS: [(&str, [u8; 3]); 15] = [
    ("Moradia", [92, 107, 192]),
    ("Mercado", [102, 187, 106]),
    ("Alimentação fora", [255, 167, 38]),
    ("Transporte", [41, 182, 246]),
    ("Contas da casa", [255, 213, 79]),
    ("Saúde", [239, 83, 80]),
    ("Educação", [126, 87, 194]),
    ("Lazer", [236, 64, 122]),
    ("Assinaturas", [171, 71, 188]),
    ("Compras", [0, 172, 193]),
    ("Outros", [120, 144, 156]),
    ("Salário", [102, 187, 106]),
    ("Freelance", [38, 166, 154]),
    ("Investimentos", [212, 225, 87]),
    ("Outras receitas", [156, 204, 101]),
];

/// "Notebook (3/10)": description numbered when repeating over the next months.
fn is_installment(description: &str) -> bool {
    let Some((_, end)) = description.trim_end().rsplit_once('(') else { return false };
    let Some((a, b)) = end.strip_suffix(')').and_then(|x| x.split_once('/')) else { return false };
    matches!((a.parse::<u32>(), b.parse::<u32>()), (Ok(a), Ok(b)) if a >= 1 && a <= b && b > 1)
}

/// What changed in the meaning of the data from one version to the next.
pub fn upgrade(d: &mut Data) {
    if d.version < 3 {
        // New look: replaces only the default colors the user never changed.
        for c in d.categories.iter_mut() {
            if let Some(i) = OLD_COLORS.iter().position(|(name, color)| *name == c.name && *color == c.color) {
                c.color = DEFAULT_CATEGORIES[i].1;
            }
        }
        for a in d.accounts.iter_mut() {
            match (a.name.as_str(), a.color) {
                ("Banco", [66, 165, 245]) => a.color = BANK_COLOR,
                ("Dinheiro", [102, 187, 106]) => a.color = CASH_COLOR,
                _ => {}
            }
        }
    }
    if d.version < 4 {
        // The "already paid" mark arrived: installments and future expenses become bills.
        // The ones already due count as paid, so today's balance does not change.
        let today = chrono::Local::now().date_naive();
        for t in d.transactions.iter_mut().filter(|t| t.kind == Kind::Expense) {
            if t.date > today || is_installment(&t.description) {
                t.is_bill = true;
                t.paid_on = (t.date <= today).then_some(t.date);
            }
        }
        d.dark_mode = Some(false);
    }
}

// ---------------------------------------------------------------------- database

/// Columns that the first versions did not have.
const MISSING_COLUMNS: &str = "
ALTER TABLE lancamentos ADD COLUMN IF NOT EXISTS fatura boolean NOT NULL DEFAULT false;
ALTER TABLE lancamentos ADD COLUMN IF NOT EXISTS pago_em date;
ALTER TABLE cofrinho ADD COLUMN IF NOT EXISTS moeda text NOT NULL DEFAULT 'BRL';
ALTER TABLE cofrinho ADD COLUMN IF NOT EXISTS metas bigint[] NOT NULL DEFAULT '{50000,100000,200000}';
ALTER TABLE categorias ADD COLUMN IF NOT EXISTS limite_desde date;
ALTER TABLE categorias ADD COLUMN IF NOT EXISTS limite_sobra bigint NOT NULL DEFAULT 0;
UPDATE categorias SET limite_desde = date_trunc('month', current_date)::date
 WHERE limite_centavos > 0 AND limite_desde IS NULL;
";

/// The revision goes up, so every device reads everything again.
const MOVE_ROWS: &str = "
INSERT INTO buckme_accounts (id, name, kind, color)
SELECT id, nome, CASE tipo WHEN 'Dinheiro' THEN 'cash' ELSE 'bank' END, cor
  FROM contas ON CONFLICT (id) DO NOTHING;
INSERT INTO buckme_categories (id, name, kind, color, limit_cents, limit_since, limit_carry)
SELECT id, nome, CASE tipo WHEN 'Receita' THEN 'income' ELSE 'expense' END, cor, limite_centavos, limite_desde, limite_sobra
  FROM categorias ON CONFLICT (id) DO NOTHING;
INSERT INTO buckme_transactions (id, date, description, amount_cents, kind, category_id, payment, notes, account_id, is_bill, paid_on)
SELECT id, data, descricao, valor_centavos, CASE tipo WHEN 'Receita' THEN 'income' ELSE 'expense' END, categoria_id,
       CASE pagamento {payments} ELSE pagamento END, observacao, conta_id, fatura, pago_em
  FROM lancamentos ON CONFLICT (id) DO NOTHING;
INSERT INTO buckme_transfers (id, date, from_account, to_account, amount_cents, description)
SELECT id, data, de_conta, para_conta, valor_centavos, CASE WHEN descricao IN ({automatic}) THEN '' ELSE descricao END
  FROM movimentacoes ON CONFLICT (id) DO NOTHING;
INSERT INTO buckme_settings (database_id, schema_version, revision, currency, goals)
SELECT banco_id, 6, revisao + 1, moeda, metas
  FROM cofrinho ON CONFLICT (single_row) DO UPDATE SET revision = buckme_settings.revision + 1;
DROP TABLE cofrinho, contas, categorias, lancamentos, movimentacoes;
";

/// Moves the rows of the old tables to today's, all or nothing. If a device that was not
/// updated creates the old ones again, what only exists there comes along the next time.
pub(crate) fn convert_database(cli: &mut Client, lock: i64) -> Res<()> {
    let mut tx = cli.transaction()?;
    tx.execute("SELECT pg_advisory_xact_lock($1)", &[&lock])?;
    // another device may have done it while this one was waiting
    if tx.query_one("SELECT to_regclass('public.cofrinho') IS NOT NULL", &[])?.get(0) {
        tx.batch_execute("LOCK TABLE cofrinho IN ACCESS EXCLUSIVE MODE")?;
        tx.batch_execute(MISSING_COLUMNS)?;
        tx.batch_execute(TABLES)?;
        let payments: Vec<String> = PAYMENTS.iter().map(|(old, new)| format!("WHEN '{old}' THEN '{new}'")).collect();
        let automatic = AUTOMATIC.map(|a| format!("'{a}'")).join(", ");
        tx.batch_execute(&MOVE_ROWS.replace("{payments}", &payments.join(" ")).replace("{automatic}", &automatic))?;
    }
    tx.commit()?;
    Ok(())
}

/// The tables exactly as 1.0 created them, for the tests.
#[cfg(test)]
pub(crate) const OLD_TABLES: &str = "
CREATE TABLE cofrinho (unico boolean PRIMARY KEY DEFAULT true CHECK (unico), banco_id text NOT NULL, versao integer NOT NULL,
    revisao bigint NOT NULL DEFAULT 0, moeda text NOT NULL DEFAULT 'BRL', metas bigint[] NOT NULL DEFAULT '{50000,100000,200000}');
CREATE TABLE contas (id bigint PRIMARY KEY, nome text NOT NULL, tipo text NOT NULL CHECK (tipo IN ('Banco', 'Dinheiro')), cor text NOT NULL);
CREATE TABLE categorias (id bigint PRIMARY KEY, nome text NOT NULL, tipo text NOT NULL CHECK (tipo IN ('Despesa', 'Receita')), cor text NOT NULL,
    limite_centavos bigint NOT NULL DEFAULT 0, limite_desde date, limite_sobra bigint NOT NULL DEFAULT 0);
CREATE TABLE lancamentos (id bigint PRIMARY KEY, data date NOT NULL, descricao text NOT NULL, valor_centavos bigint NOT NULL CHECK (valor_centavos >= 0),
    tipo text NOT NULL CHECK (tipo IN ('Despesa', 'Receita')), categoria_id bigint, pagamento text NOT NULL DEFAULT '', observacao text NOT NULL DEFAULT '',
    conta_id bigint, fatura boolean NOT NULL DEFAULT false, pago_em date);
CREATE INDEX lancamentos_data ON lancamentos (data);
CREATE TABLE movimentacoes (id bigint PRIMARY KEY, data date NOT NULL, de_conta bigint, para_conta bigint,
    valor_centavos bigint NOT NULL CHECK (valor_centavos >= 0), descricao text NOT NULL DEFAULT '');
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AccountKind;
    use chrono::{Duration, Local};

    /// A local copy written by 1.0, with the big ids and everything that changed its name.
    const OLD_COPY: &str = r##"{"data":{"version":4,"next_id":1883000000000000099,
        "categories":[{"id":3,"name":"Mercado","kind":"Despesa","color":[1,2,3],"budget_cents":90000,"limite_desde":"2026-12-01","limite_sobra":-500},
                      {"id":4,"name":"Salário","kind":"Receita","color":[1,2,3],"budget_cents":0}],
        "transactions":[{"id":1883000000000000001,"date":"2026-12-10","description":"Transferência","amount_cents":1500,"kind":"Despesa","category_id":3,
                         "payment":"Cartão de crédito","notes":"","account_id":1,"fatura":true,"pago_em":"2026-12-11"},
                        {"id":6,"date":"2026-12-10","description":"b","amount_cents":1,"kind":"Receita","category_id":null,"payment":"Cheque"}],
        "accounts":[{"id":1,"name":"Banco","kind":"Banco","color":[1,2,3]},{"id":2,"name":"Carteira","kind":"Dinheiro","color":[1,2,3]}],
        "transfers":[{"id":7,"date":"2026-12-10","from":1,"to":2,"amount_cents":5,"description":"Transferência"},
                     {"id":8,"date":"2026-12-10","from":null,"to":2,"amount_cents":5,"description":"Saldo inicial"}],
        "dark_mode":true,"moeda":"EUR","metas":[250000,500000,1000000]},
        "banco_id":"x","revisao":12,"sem_banco":true,"sem_rede":true}"##;

    #[test]
    fn old_files_keep_everything() {
        let c: LocalCopy = read_json(OLD_COPY).unwrap();
        assert_eq!((c.database_id.as_deref(), c.revision, c.local_only, c.offline, c.base.is_none()), (Some("x"), 12, true, true, true));
        let d = &c.data;
        assert_eq!((d.currency.as_str(), d.goals, d.dark_mode), ("EUR", [250_000, 500_000, 1_000_000], Some(true)));
        let day = |n| chrono::NaiveDate::from_ymd_opt(2026, 12, n);
        assert_eq!((d.categories[0].kind, d.categories[0].limit_since, d.categories[0].limit_carry), (Kind::Expense, day(1), -500));
        assert_eq!((d.categories[0].name.as_str(), d.categories[1].kind), ("Mercado", Kind::Income), "names are what the user sees");
        let t = &d.transactions[0];
        assert_eq!((t.id, t.payment.as_str(), t.is_bill, t.paid_on), (1883000000000000001, "credit_card", true, day(11)));
        assert_eq!((t.description.as_str(), d.transactions[1].payment.as_str()), ("Transferência", "Cheque"), "what the user typed stays");
        assert_eq!(d.accounts.iter().map(|a| a.kind).collect::<Vec<_>>(), [AccountKind::Bank, AccountKind::Cash]);
        assert_eq!((d.transfers[0].name(), d.transfers[1].name()), ("Transfer".into(), "Saldo inicial".into()));

        // a second pass changes nothing, and what is written now has none of the old names
        assert!(is_old(OLD_COPY));
        let new = serde_json::to_string(&c).unwrap();
        assert!(!is_old(&new));
        let again: LocalCopy = read_json(&new).unwrap();
        assert_eq!(serde_json::to_string(&again).unwrap(), new);
    }

    #[test]
    fn old_folder_is_adopted_once() {
        let root = std::env::temp_dir().join(format!("buckme-adopt-{}", std::process::id()));
        let (old, new) = (root.join(OLD_FOLDER), root.join("BuckMe"));
        fs::create_dir_all(&old).unwrap();
        adopt_files(&old, &new).unwrap();
        assert!(!new.exists(), "a new user has nothing to bring");
        // the data of the first versions, without the envelope of the local copy
        let whole: Value = serde_json::from_str(OLD_COPY).unwrap();
        fs::write(old.join("dados.json"), whole["data"].to_string()).unwrap();
        fs::write(old.join("ajustes.json"), r#"{"animacoes":false}"#).unwrap();
        adopt_files(&old, &new).unwrap();
        let read = || LocalCopy::read(&new.join(LOCAL_COPY_FILE)).unwrap();
        assert_eq!((read().data.transactions.len(), read().data.version), (2, crate::model::VERSION));
        assert!(new.join("preferences.json").exists() && old.join("dados.json").exists());
        fs::write(old.join("copia-local.json"), "{}").unwrap();
        adopt_files(&old, &new).unwrap();
        assert_eq!(read().data.transactions.len(), 2, "never over newer data");

        // on the phone it all happens in the same folder
        fs::write(old.join("copia-local.json"), OLD_COPY).unwrap();
        fs::write(old.join("antes-do-banco-1.json"), OLD_COPY).unwrap();
        adopt_files(&old, &old).unwrap();
        tidy_folder(&old, "2");
        let mut names: Vec<_> = fs::read_dir(&old).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["before-database-1.json", "before-update-2.json", "local-copy.json", "preferences.json"]);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn address_and_preferences_change_names() {
        let mut v = serde_json::json!({"host": "h", "porta": 1, "usuario": "Dinheiro", "senha": "banco", "banco": "b", "aceita_sem_tls": true,
            "pagina_inicial": "Lancamentos", "tema": "escuro", "cartao": "roxo"});
        modernize(&mut v);
        assert_eq!(v, serde_json::json!({"host": "h", "port": 1, "user": "Dinheiro", "password": "banco", "database": "b", "allow_without_tls": true,
            "start_page": "Transactions", "theme": "dark", "card": "purple"}));
    }

    #[test]
    fn first_versions_upgrade_without_changing_the_balance() {
        let today = Local::now().date_naive();
        let mut d = Data::with_defaults();
        for (name, days) in [("groceries", -3), ("tv (1/2)", -1), ("tv (2/2)", 30)] {
            let id = d.new_id();
            let mut t: crate::model::Transaction = serde_json::from_value(serde_json::json!({
                "id": id, "date": today, "description": name, "amount_cents": 100, "kind": "expense", "category_id": null})).unwrap();
            (t.date, t.account_id) = (today + Duration::days(days), d.default_account());
            d.transactions.push(t);
        }
        (d.categories[1].name, d.categories[1].color) = ("Mercado".into(), [102, 187, 106]);
        d.version = 2;
        d.migrate();
        assert_eq!(d.transactions.iter().map(|t| (t.is_bill, t.to_pay())).collect::<Vec<_>>(), [(false, false), (true, false), (true, true)]);
        assert_eq!((d.balance_until(today), d.committed().missing()), (-200, 100));
        assert_eq!(d.categories[1].color, DEFAULT_CATEGORIES[1].1);
        for (s, ok) in [("a (2/10)", true), ("a (10/2)", false), ("a (1/1)", false), ("shop (downtown)", false), ("24/12", false)] {
            assert_eq!(is_installment(s), ok, "{s}");
        }
    }
}
