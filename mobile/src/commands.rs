//! The commands the screen sends. Every text leaves ready to show; ids go as
//! text because they do not fit a JavaScript number.

use crate::app::{this_month, has_records, App, Inner};
use chrono::{Datelike, Local, NaiveDate};
use buckme_core::database::{Address, Failure};
use buckme_core::mood::{steps, set_goal, Mood, Goals, DEFAULT_GOALS};
use buckme_core::model::{Account, AccountKind, Data, Kind, Limit, Status, Transaction, Transfer};
use buckme_core::util::*;
use buckme_core::{data_file, update, exchange};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

type Res = Result<Value, String>;

/// Rows of the statement when the screen does not say how many.
const STATEMENT_ROWS: usize = 60;
const UNKNOWN_OPTION: &str = "Opção desconhecida.";

impl App {
    /// Single door: `{"cmd": "...", ...}` comes in, `{"ok": ...}` or `{"error": "..."}` goes out.
    pub fn handle(&self, request: &str) -> String {
        let r = serde_json::from_str::<Value>(request).map_err(|e| e.to_string()).and_then(|p| {
            let mut d = self.lock_state();
            let r = serve(&mut d, &p);
            drop(d);
            self.wake();
            r
        });
        match r {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "error": e }),
        }
        .to_string()
    }
}

fn serve(d: &mut Inner, p: &Value) -> Res {
    match txt(p, "cmd") {
        "news" => {
            d.updates.check(|| ());
            Ok(json!({ "version": d.version, "sync": sync_json(d), "new_version": latest_version(d) }))
        }
        "set_visible" => {
            d.set_visible(p["visible"] == true);
            Ok(Value::Null)
        }
        "home" => Ok(home(d)),
        "account" => account(d, txt(p, "which")),
        "statement" => Ok(statement(d, p)),
        "options" => Ok(options(d)),
        "transaction" => tx(d, id(p, "id")),
        "guess_category" => Ok(json!({ "category": d.data.guess_category(txt(p, "description"), kind(p)).map(|i| i.to_string()) })),
        "save" => save(d, p),
        "delete" => delete(d, id(p, "id")),
        "transfer" => transfer_json(d, p),
        "set_balance" => set_balance(d, p),
        "bills" => Ok(bills(d, month(p))),
        "pay" => pay(d, p),
        "mark_unpaid" => {
            let t = find_tx(&mut d.data, id(p, "id"))?;
            t.paid_on = None;
            let name = t.description.clone();
            d.changed()?;
            message(format!("{name} voltou para a pagar."))
        }
        "limits" => Ok(limits(d, month(p))),
        "set_limit" => {
            let v = p["value"].as_i64().filter(|v| *v >= 0).ok_or("Informe um valor, como 300,00.")?;
            let who = id(p, "id").ok_or("Escolha a categoria.")?;
            d.data.set_limit(who, v, this_month());
            d.changed()?;
            message(if v == 0 { "Limite removido.".into() } else { format!("Limite de {} por mês.", format_money(v)) })
        }
        "settings" => Ok(config(d)),
        // a null `value` restores the defaults; `preview_only` answers how they would end up, without saving
        "set_goal" => {
            let goals = match (p["which"].as_u64(), p["value"].as_i64()) {
                (Some(q @ 0..=2), Some(v)) => set_goal(d.data.goals, q as usize, v),
                (_, None) => DEFAULT_GOALS,
                _ => return Err("Meta desconhecida.".into()),
            };
            if p["preview_only"] != true && goals != d.data.goals {
                d.data.goals = goals;
                d.changed()?;
            }
            Ok(json!(goals))
        }
        "set_preference" => {
            match txt(p, "key") {
                "theme" => d.preferences.theme = option(p)?,
                "card" => d.preferences.card = option(p)?,
                "animations" => d.preferences.animations = txt(p, "value") == "on",
                _ => return Err(UNKNOWN_OPTION.into()),
            }
            d.save_preferences()?;
            Ok(Value::Null)
        }
        "connect" => {
            let mut e = Address::read(txt(p, "text"))?;
            e.allow_without_tls = p["without_tls"] == true;
            d.test(e);
            Ok(Value::Null)
        }
        "cancel_connection" => {
            (d.candidate, d.test_error) = (None, None);
            Ok(Value::Null)
        }
        "choose_data" => {
            let side = match txt(p, "side") {
                "device" => Some(true),
                "bank" => Some(false),
                _ => None,
            };
            d.choose(side)?;
            Ok(Value::Null)
        }
        "go_local" => {
            d.go_local()?;
            message("Agora salvando só neste celular.".into())
        }
        "go_online" => {
            let e = d.saved.clone().ok_or("Cole a linha de conexão do banco.")?;
            d.test(e);
            Ok(Value::Null)
        }
        "forget_connection" => {
            d.forget_connection()?;
            message("Conexão esquecida. O que estava no banco continua lá.".into())
        }
        "relink" => Ok(relink(d)),
        "relink_answer" => {
            if let Some(v) = &mut d.relink {
                v.answer(p["send"] == true);
            }
            Ok(relink(d))
        }
        "relink_confirm" => {
            let m = d.relink_now()?;
            message(m)
        }
        "relink_postpone" => {
            d.postpone_relink();
            Ok(Value::Null)
        }
        "relink_resume" => {
            d.resume_relink();
            Ok(Value::Null)
        }
        "export" => {
            let now = Local::now().naive_local();
            let text = data_file::write(&d.data, now).map_err(|e| e.to_string())?;
            Ok(json!({ "name": data_file::name(now), "text": text }))
        }
        "read_file" => read_file(d, txt(p, "text")),
        "backups" => Ok(backups(d)),
        "read_backup" => {
            let name = txt(p, "name");
            // only files of this list, never an arbitrary path
            if !backup_names(d).iter().any(|n| n == name) {
                return Err("Essa cópia não existe mais.".into());
            }
            let text = std::fs::read_to_string(d.folder.join(name)).map_err(|e| e.to_string())?;
            read_file(d, &text)
        }
        "import" => {
            let m = d.import(p["replace"] == true)?;
            message(m)
        }
        other => Err(format!("Pedido desconhecido: {other}")),
    }
}

fn message(m: String) -> Res {
    Ok(json!({ "message": m }))
}

// ---------------------------------------------------------------------- reading the command

fn txt<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or("")
}

/// One of the choices of a preference, by its name.
fn option<T: DeserializeOwned>(p: &Value) -> Result<T, String> {
    T::deserialize(&p["value"]).map_err(|_| UNKNOWN_OPTION.into())
}

fn id(p: &Value, k: &str) -> Option<u64> {
    txt(p, k).parse().ok()
}

fn kind(p: &Value) -> Kind {
    if txt(p, "kind") == "income" {
        Kind::Income
    } else {
        Kind::Expense
    }
}

fn kind_id(k: Kind) -> &'static str {
    match k {
        Kind::Income => "income",
        Kind::Expense => "expense",
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// "2026-12", or the current month.
fn month(p: &Value) -> YearMonth {
    let read = |s: &str| {
        let (a, m) = s.split_once('-')?;
        Some((a.parse().ok()?, m.parse().ok().filter(|m| (1..=12).contains(m))?))
    };
    read(txt(p, "month")).unwrap_or_else(this_month)
}

fn date(p: &Value) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(txt(p, "date"), "%Y-%m-%d")
        .ok()
        .filter(|d| (1900..=2200).contains(&d.year()))
        .ok_or_else(|| "Escolha uma data válida.".into())
}

fn amount(p: &Value) -> Result<i64, String> {
    p["value"].as_i64().filter(|v| (1..=99_999_999_999_999).contains(v)).ok_or_else(|| "Informe um valor maior que zero.".into())
}

fn find_tx(d: &mut Data, id: Option<u64>) -> Result<&mut Transaction, String> {
    d.transactions.iter_mut().find(|t| Some(t.id) == id).ok_or_else(|| "Esse lançamento foi excluído em outro aparelho.".into())
}

fn valid_account(d: &Data, id: Option<u64>) -> Result<u64, String> {
    d.account(id).map(|a| a.id).ok_or_else(|| "Escolha a conta.".into())
}

// ---------------------------------------------------------------------- shared parts

fn color(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn ym_txt(ym: YearMonth) -> String {
    format!("{:04}-{:02}", ym.0, ym.1)
}

fn sync_json(d: &Inner) -> Value {
    let (state, text) = if d.candidate.is_some() {
        ("syncing", "Conectando…".to_string())
    } else if d.address.is_none() {
        ("local", "Só neste celular".into())
    } else if d.offline && d.postponed {
        ("relink", "Há mudanças esperando para vincular".into())
    } else {
        match &d.failure {
            Some(Failure::NoConnection) => ("warning", "Sem conexão com o banco. O que você fizer fica guardado aqui e vai depois.".into()),
            Some(f) => ("error", f.text()),
            None if d.pending || !d.synced => ("syncing", "Sincronizando…".into()),
            None => ("ok", "Sincronizado".into()),
        }
    };
    json!({
        "state": state,
        "text": text,
        "testing": d.candidate.is_some(),
        "choose": d.choice.is_some(),
        "relink": d.relink.is_some(),
        "test_error": d.test_error.as_ref().map(|f| json!({ "text": f.text(), "without_tls": *f == Failure::NoTls })),
    })
}

fn scenes(h: Mood) -> Vec<(u32, f32)> {
    h.scenes().iter().flat_map(|c| c.iter().copied()).collect()
}

/// The mascot and the four goals, like the ones of the game: achieved or locked.
fn mood(total: i64, m: &Goals) -> Value {
    let h = Mood::from(total, m);
    // each goal with the name of the mood it unlocks
    let list: Vec<Value> = std::iter::once(0)
        .chain(m.iter().copied())
        .map(|v| json!({ "name": Mood::from(v, m).name(), "value": if v == 0 { format!("Abaixo de {}", money_text(m[0])) } else { format!("A partir de {}", money_text(v)) }, "done": v == 0 || total >= v, "now": Mood::from(v, m) == h }))
        .collect();
    json!({
        "id": h.id(),
        "name": h.name(),
        "scenes": scenes(h),
        "progress": h.next(m).map_or(1.0, |m| (total.max(0) as f64 / m as f64).min(1.0)),
        "missing": h.next(m).map(|m| format!("Faltam {} para a próxima meta", money_text(m - total.max(0)))),
        "list": list,
    })
}

fn short_date(d: NaiveDate) -> String {
    let h = today();
    match (h - d).num_days() {
        0 => "Hoje".into(),
        1 => "Ontem".into(),
        -1 => "Amanhã".into(),
        _ if d.year() == h.year() => format!("{} de {}", d.day(), MONTHS[d.month0() as usize].to_lowercase()),
        _ => format!("{} de {} de {}", d.day(), MONTHS[d.month0() as usize].to_lowercase(), d.year()),
    }
}

fn accounts(d: &Data) -> Vec<Value> {
    let h = today();
    d.accounts
        .iter()
        .map(|a| json!({ "id": a.id.to_string(), "name": a.name, "kind": if a.kind == AccountKind::Bank { "bank" } else { "cash" }, "color": color(a.color), "balance": money_text(d.account_balance(a.id, h)), "cents": d.account_balance(a.id, h) }))
        .collect()
}

fn item(d: &Data, t: &Transaction) -> Value {
    let (sub, tone_name) = match t.paid_on {
        _ if !t.is_bill => (d.category_name(t.category_id), ""),
        Some(p) => (format!("Pago em {}", format_date(p)), "good"),
        None if t.date < today() => (format!("Venceu em {}", format_date(t.date)), "warning"),
        None if t.date == today() => ("Vence hoje".into(), "warning"),
        None => (format!("Vence em {}", format_date(t.date)), ""),
    };
    json!({
        "id": t.id.to_string(),
        "name": t.description,
        "sub": sub,
        "tone": tone_name,
        "account": d.account_name(t.account_id),
        "color": color(d.category_color(t.category_id)),
        "value": if t.kind == Kind::Income { signed_money_text(t.amount_cents) } else { money_text(-t.amount_cents) },
        "plain": money_text(t.amount_cents),
        "income": t.kind == Kind::Income,
        "bill": t.is_bill,
        "is_open": t.to_pay(),
    })
}

// ---------------------------------------------------------------------- screens

/// The version that came out, "" if this is the newest, or null without an answer from the internet.
fn latest_version(d: &Inner) -> Option<String> {
    match d.updates.status() {
        update::Status::Unknown => None,
        update::Status::UpToDate => Some(String::new()),
        update::Status::New(v) => Some(v),
    }
}

fn home(d: &Inner) -> Value {
    let (h, ym) = (today(), this_month());
    let total = d.data.balance_until(h);
    let f = d.data.bills_in(ym);
    let overdue = d.data.overdue(ym);
    let (_, expenses) = d.data.month_totals(ym);
    let lim = d.data.limits(ym);
    let exceeded = lim.iter().filter(|l| l.status() == Status::Exceeded).count();
    let left_over: i64 = lim.iter().map(|l| l.left_over().max(0)).sum();
    json!({
        "bank": money_text(d.data.balance_by_kind(AccountKind::Bank, h)),
        "cash": money_text(d.data.balance_by_kind(AccountKind::Cash, h)),
        "total": money_text(total),
        "mood": mood(total, &d.data.goals),
        "bills": match (f.installments, f.open_count + overdue.open_count) {
            (0, 0) => "Nenhuma conta neste mês".into(),
            (_, 0) => "Tudo pago neste mês".into(),
            _ => format!("Falta pagar {}", money_text(f.missing() + overdue.missing())),
        },
        "overdue": overdue.open_count > 0,
        "expenses": format!("Saíram {} em {}", money_text(expenses), MONTHS[(ym.1 - 1) as usize].to_lowercase()),
        "limits": match (lim.len(), exceeded) {
            (0, _) => "Escolha quanto quer gastar".into(),
            (_, 0) => format!("Ainda pode gastar {}", money_text(left_over)),
            (_, 1) => "1 categoria passou do limite".into(),
            (_, n) => format!("{n} categorias passaram do limite"),
        },
        "exceeded": exceeded > 0,
        // first run: before anything else, where to save
        "choose_mode": d.saved.is_none() && !d.local_only && d.candidate.is_none() && d.choice.is_none(),
        "preferences": d.preferences,
        "symbol": exchange::main_currency().symbol,
        "new_version": latest_version(d),
        "page": update::PAGE_URL,
        "app": update::VERSION,
        "version": d.version,
        "sync": sync_json(d),
    })
}

/// The accounts of one of the home cards.
fn accounts_in<'a>(d: &'a Data, which: &'a str) -> impl Iterator<Item = &'a Account> {
    d.accounts.iter().filter(move |a| match which {
        "bank" => a.kind == AccountKind::Bank,
        "cash" => a.kind == AccountKind::Cash,
        _ => true,
    })
}

fn account(d: &Inner, which: &str) -> Res {
    let h = today();
    let ids: Vec<u64> = accounts_in(&d.data, which).map(|a| a.id).collect();
    let balance = if which == "all" { d.data.balance_until(h) } else { ids.iter().map(|i| d.data.account_balance(*i, h)).sum() };
    let (mut income, mut expenses) = (0, 0);
    for t in d.data.transactions.iter().filter(|t| t.account_id.is_some_and(|a| ids.contains(&a))) {
        if t.when().is_some_and(|q| (q.year(), q.month()) == this_month() && q <= h) {
            *if t.kind == Kind::Income { &mut income } else { &mut expenses } += t.amount_cents;
        }
    }
    Ok(json!({
        "balance": money_text(balance),
        "mood": mood(d.data.balance_until(h), &d.data.goals),
        "accounts": accounts(&d.data).into_iter().filter(|c| ids.iter().any(|i| c["id"] == i.to_string())).collect::<Vec<_>>(),
        "income": money_text(income),
        "expenses": money_text(expenses),
        "card": d.preferences.card,
    }))
}

fn options(d: &Inner) -> Value {
    let default = |k: Kind| d.data.find_category(if k == Kind::Income { "Outras receitas" } else { "Outros" }, k).or(d.data.first_category(k)).map(|i| i.to_string());
    json!({
        "accounts": accounts(&d.data),
        "categories": d.data.categories.iter().map(|c| json!({ "id": c.id.to_string(), "name": c.name, "kind": kind_id(c.kind), "color": color(c.color) })).collect::<Vec<_>>(),
        "defaults": { "expense": default(Kind::Expense), "income": default(Kind::Income) },
        "bank": d.data.default_account().map(|i| i.to_string()),
        "cash": d.data.cash_account().map(|i| i.to_string()),
        "today": today().to_string(),
        "symbol": exchange::main_currency().symbol,
    })
}

/// What moved, from newest to oldest, in groups by day.
fn statement(d: &Inner, p: &Value) -> Value {
    let dd = &d.data;
    let h = today();
    let ids: Vec<u64> = accounts_in(dd, txt(p, "which")).map(|a| a.id).collect();
    let all_rows = ids.len() == dd.accounts.len();
    let in_account = |a: Option<u64>| all_rows || a.is_some_and(|a| ids.contains(&a));
    let query = buckme_core::model::without_accents(txt(p, "query").trim());
    let matches_query = |s: &str| query.is_empty() || buckme_core::model::without_accents(s).contains(&query);
    let category_id = id(p, "category");
    let mut lines: Vec<(NaiveDate, u64, i64, Value)> = dd
        .transactions
        .iter()
        .filter(|t| in_account(t.account_id) && category_id.is_none_or(|c| t.category_id == Some(c)))
        .filter_map(|t| Some((t.when().filter(|q| *q <= h)?, t)))
        .filter(|(_, t)| matches_query(&t.description) || matches_query(&dd.category_name(t.category_id)) || matches_query(&t.notes))
        .map(|(q, t)| {
            let mut v = item(dd, t);
            v["sub"] = dd.category_name(t.category_id).into();
            v["tone"] = "".into();
            (q, t.id, t.signed(), v)
        })
        .collect();
    if category_id.is_none() {
        lines.extend(dd.transfers.iter().filter(|t| t.date <= h && (in_account(t.from) || in_account(t.to)) && matches_query(&mov_name(t))).map(|t| {
            let effect = if all_rows { t.to.map_or(-t.amount_cents, |_| if t.from.is_some() { 0 } else { t.amount_cents }) } else { ids.iter().map(|a| t.effect_on(*a)).sum() };
            let sub = match (t.from, t.to) {
                (Some(_), Some(_)) => format!("{} → {}", dd.account_name(t.from), dd.account_name(t.to)),
                (a, b) => dd.account_name(a.or(b)),
            };
            let v = json!({
                "id": t.id.to_string(), "name": mov_name(t), "sub": sub, "tone": "", "account": "", "color": "#8c99ae", "is_transfer": true,
                "value": if effect == 0 { money_text(t.amount_cents) } else { signed_money_text(effect) }, "income": effect > 0,
            });
            (t.date, t.id, effect, v)
        }));
    }
    lines.sort_by_key(|l| std::cmp::Reverse((l.0, l.1)));
    let total = lines.len();
    let limit = p["limit"].as_u64().map_or(STATEMENT_ROWS, |n| n as usize);
    let mut days: Vec<Value> = Vec::new();
    let mut last = None;
    for (q, _, _, v) in lines.into_iter().take(limit) {
        if last != Some(q) {
            days.push(json!({ "day": short_date(q), "items": [] }));
            last = Some(q);
        }
        if let Some(i) = days.last_mut().and_then(|x| x["items"].as_array_mut()) {
            i.push(v);
        }
    }
    json!({ "days": days, "total": total, "has_more": total > limit, "category": category_id.map(|c| dd.category_name(Some(c))) })
}

fn mov_name(t: &Transfer) -> String {
    if t.description.trim().is_empty() {
        t.kind_label().into()
    } else {
        t.description.clone()
    }
}

fn tx(d: &mut Inner, id: Option<u64>) -> Res {
    if let Some(t) = d.data.transfers.iter().find(|t| Some(t.id) == id) {
        return Ok(json!({ "id": t.id.to_string(), "is_transfer": true, "name": mov_name(t), "value": money_text(t.amount_cents), "date": format_date(t.date),
            "from": t.from.map(|a| d.data.account_name(Some(a))), "to": t.to.map(|a| d.data.account_name(Some(a))) }));
    }
    let t = find_tx(&mut d.data, id)?;
    Ok(json!({
        "id": t.id.to_string(),
        "value": t.amount_cents,
        "kind": kind_id(t.kind),
        "description": t.description,
        "date": t.date.to_string(),
        "category": t.category_id.map(|i| i.to_string()),
        "account": t.account_id.map(|i| i.to_string()),
        "notes": t.notes,
        "to_pay": t.to_pay(),
        "bill": t.is_bill,
    }))
}

fn save(d: &mut Inner, p: &Value) -> Res {
    let (amount, date, kind) = (amount(p)?, date(p)?, kind(p));
    let category_id = id(p, "category").filter(|c| d.data.category(Some(*c)).is_some_and(|c| c.kind == kind));
    let account = valid_account(&d.data, id(p, "account"))?;
    let description = match txt(p, "description").trim() {
        "" => d.data.category_name(category_id),
        t => t.to_string(),
    };
    let notes = txt(p, "notes").trim().to_string();
    let h = today();
    if !txt(p, "id").is_empty() {
        let t = find_tx(&mut d.data, id(p, "id"))?;
        (t.date, t.description, t.amount_cents, t.kind) = (date, description, amount, kind);
        (t.category_id, t.account_id, t.notes) = (category_id, Some(account), notes);
        t.fix_bill(h);
        d.changed()?;
        return message("Lançamento atualizado.".into());
    }
    let n = p["times"].as_u64().unwrap_or(1).clamp(1, 120) as u32;
    let expense = kind == Kind::Expense;
    let to_pay = expense && p["to_pay"] == true;
    let in_cash = d.data.account(Some(account)).is_some_and(|a| a.kind == AccountKind::Cash);
    for i in 0..n {
        let mut t = Transaction {
            id: d.data.new_id(),
            date: add_months_date(date, i as i32),
            description: if n > 1 && expense { format!("{description} ({}/{n})", i + 1) } else { description.clone() },
            amount_cents: amount,
            kind,
            category_id,
            payment: if in_cash && !to_pay { "Dinheiro".into() } else { String::new() },
            notes: notes.clone(),
            account_id: Some(account),
            is_bill: expense && (to_pay || n > 1),
            paid_on: None,
        };
        t.fix_bill(h);
        // paid installment: only the ones due until today
        if t.is_bill && !to_pay && t.date <= h {
            t.paid_on = Some(t.date);
        }
        d.data.transactions.push(t);
    }
    d.changed()?;
    message(match (n, expense) {
        (1, false) => format!("Entrou {}.", format_money(amount)),
        (1, true) if to_pay || date > h => format!("Conta de {} anotada.", format_money(amount)),
        (1, true) => format!("Saiu {}.", format_money(amount)),
        (_, true) => format!("{n} parcelas de {} anotadas.", format_money(amount)),
        (_, false) => format!("{} por {n} meses.", format_money(amount)),
    })
}

fn delete(d: &mut Inner, id: Option<u64>) -> Res {
    let id = id.ok_or("Escolha o que excluir.")?;
    d.data.transactions.retain(|t| t.id != id);
    d.data.transfers.retain(|t| t.id != id);
    d.changed()?;
    message("Excluído.".into())
}

fn transfer_json(d: &mut Inner, p: &Value) -> Res {
    let (v, date) = (amount(p)?, date(p)?);
    let (from, to) = (valid_account(&d.data, id(p, "from"))?, valid_account(&d.data, id(p, "to"))?);
    if from == to {
        return Err("Escolha duas contas diferentes.".into());
    }
    let new = d.data.new_id();
    d.data.transfers.push(Transfer { id: new, date, from: Some(from), to: Some(to), amount_cents: v, description: String::new() });
    d.changed()?;
    message(format!("{} foi para {}.", format_money(v), d.data.account_name(Some(to))))
}

/// Sets the right balance without making up income or expenses.
fn set_balance(d: &mut Inner, p: &Value) -> Res {
    let correct = p["value"].as_i64().filter(|v| v.abs() <= 99_999_999_999_999).ok_or("Informe o saldo certo.")?;
    let account = valid_account(&d.data, id(p, "account"))?;
    let h = today();
    let missing = correct - d.data.account_balance(account, h);
    if missing == 0 {
        return message("O saldo já está certo.".into());
    }
    let new = d.data.new_id();
    d.data.transfers.push(Transfer {
        id: new,
        date: h,
        from: (missing < 0).then_some(account),
        to: (missing > 0).then_some(account),
        amount_cents: missing.abs(),
        description: "Ajuste de saldo".into(),
    });
    d.changed()?;
    message(format!("Saldo acertado para {}.", format_money(correct)))
}

fn bills(d: &Inner, ym: YearMonth) -> Value {
    let dd = &d.data;
    let f = dd.bills_in(ym);
    let current = this_month();
    let overdue = if ym == current { dd.overdue(ym) } else { Default::default() };
    let mut of_month: Vec<&Transaction> = dd.transactions.iter().filter(|t| t.is_bill && (t.ym() == ym || (ym == current && t.to_pay() && t.ym() < ym))).collect();
    of_month.sort_by_key(|t| (t.paid_on.is_some(), t.date, t.id));
    let committed = dd.committed();
    json!({
        "month": ym_txt(ym),
        "title": month_label(ym),
        "before": ym_txt(add_months(ym, -1)),
        "after": ym_txt(add_months(ym, 1)),
        "missing": money_text(f.missing() + overdue.missing()),
        "paid": money_text(f.paid),
        "total": money_text(f.total + overdue.total),
        "progress": if f.total > 0 { f.paid as f64 / f.total as f64 } else { 0.0 },
        "open_count": f.open_count + overdue.open_count,
        "accounts": of_month.iter().map(|t| item(dd, t)).collect::<Vec<_>>(),
        "future": money_text(committed.missing()),
    })
}

fn pay(d: &mut Inner, p: &Value) -> Res {
    let account = valid_account(&d.data, id(p, "account"))?;
    let day = date(p)?;
    let t = find_tx(&mut d.data, id(p, "id"))?;
    (t.paid_on, t.account_id) = (Some(day), Some(account));
    let (name, v) = (t.description.clone(), t.amount_cents);
    d.changed()?;
    message(format!("{name}: {} pago.", format_money(v)))
}

fn phrase(l: &Limit) -> (&'static str, &'static str) {
    match l.status() {
        Status::Exceeded => ("passou", "bad"),
        Status::Safe if l.left_over() == 0 => ("acabou", "warning"),
        Status::Safe => ("só restam", "warning"),
        Status::CanSpend => ("pode gastar", "good"),
    }
}

fn limits(d: &Inner, ym: YearMonth) -> Value {
    let mut limited = d.data.limits(ym);
    limited.sort_by_key(|l| (l.status(), -l.spent));
    let expenses = d.data.expenses_by_category(ym);
    let unlimited: Vec<Value> = d
        .data
        .categories
        .iter()
        .filter(|c| c.kind == Kind::Expense && c.budget_cents == 0)
        .map(|c| json!({ "id": c.id.to_string(), "name": c.name, "color": color(c.color), "spent": expenses.iter().find(|g| g.0 == Some(c.id)).map(|g| money_text(g.1)) }))
        .collect();
    json!({
        "month": MONTHS[(ym.1 - 1) as usize],
        "limited": limited.iter().map(|l| {
            let (state, tone_name) = phrase(l);
            json!({
                "id": l.id.to_string(), "name": l.name, "color": color(l.color), "state": state, "tone": tone_name,
                "left_over": whole_money_text(l.left_over().abs()), "progress": l.fraction(), "monthly": l.monthly,
                "usage": format!("{} de {}", whole_money_text(l.spent), whole_money_text(l.total())),
                "leftover": match l.leftover { 0 => None, s if s > 0 => Some(format!("{} que sobraram de antes", signed_money_text(s))), s => Some(format!("{} que passaram antes", signed_money_text(s))) },
            })
        }).collect::<Vec<_>>(),
        "unlimited": unlimited,
    })
}

fn summary(d: &Data) -> Value {
    let h = today();
    let n = d.transactions.len();
    let last = d.transactions.iter().filter(|t| t.date <= h).max_by_key(|t| (t.date, t.id));
    json!({
        "balance": money_text(d.balance_until(h)),
        "count": if n == 1 { "1 lançamento".into() } else { format!("{n} lançamentos") },
        "latest": last.map_or("Sem lançamentos".into(), |t| format!("Último: {} em {}", t.description, format_date(t.date))),
    })
}

fn config(d: &Inner) -> Value {
    json!({
        "preferences": d.preferences,
        "online": d.address.is_some(),
        "saved": d.saved.as_ref().map(Address::summary),
        "without_tls": d.address.as_ref().is_some_and(|e| e.allow_without_tls),
        "here": summary(&d.data),
        "choice": d.choice.as_ref().map(|(_, n)| summary(&n.remote)),
        "backups": backup_names(d).len(),
        "sync": sync_json(d),
        "goals": d.data.goals,
        "are_default": d.data.goals == DEFAULT_GOALS,
        "total": d.data.balance_until(today()),
        "mood": mood(d.data.balance_until(today()), &d.data.goals),
        "moods": Mood::EVERY.map(|h| json!({ "id": h.id(), "name": h.name(), "scenes": scenes(h) })),
        "steps": steps(),
        "symbol": exchange::main_currency().symbol,
        "version": update::full_version(),
    })
}

/// What was done offline and the doubt of the moment.
fn relink(d: &Inner) -> Value {
    let Some(v) = &d.relink else { return Value::Null };
    let side = |t: &Transaction| json!({ "name": t.description, "sub": short_date(t.date), "account": d.data.account_name(t.account_id) });
    json!({
        "items": v.items.iter().map(|i| json!({ "name": i.name, "sub": i.detail })).collect::<Vec<_>>(),
        "doubt": v.doubt().map(|s| json!({ "value": format_money(s.mine.amount_cents), "mine": side(&s.mine), "same": side(&s.same), "which": v.account().0, "total": v.account().1 })),
    })
}

fn read_file(d: &mut Inner, text: &str) -> Res {
    let incoming = data_file::read(text)?;
    let r = json!({ "file": summary(&incoming), "here": summary(&d.data), "is_empty": !has_records(&d.data), "online": d.address.is_some() });
    d.importing = Some(incoming);
    Ok(r)
}

fn backup_names(d: &Inner) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(&d.folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && ["antes-de-importar-", "antes-do-banco-", "do-banco-"].iter().any(|p| n.starts_with(p)))
        .collect();
    // what comes after the name is the date: newest first
    v.sort_by_key(|n| std::cmp::Reverse(n.trim_start_matches(|c: char| !c.is_ascii_digit()).to_string()));
    v
}

fn backups(d: &Inner) -> Value {
    backup_names(d)
        .into_iter()
        .map(|n| {
            let stamp = n.trim_start_matches(|c: char| !c.is_ascii_digit());
            let when = stamp.get(..15).and_then(|t| chrono::NaiveDateTime::parse_from_str(t, "%Y%m%d-%H%M%S").ok());
            let reason = if n.starts_with("antes-de-importar") {
                "Antes de importar um arquivo"
            } else if n.starts_with("antes-do-banco") {
                "Antes de usar os dados do banco"
            } else {
                "O que estava no banco"
            };
            json!({ "name": n, "reason": reason, "when": when.map(|q| q.format("%d/%m/%Y às %H:%M").to_string()) })
        })
        .collect()
}
