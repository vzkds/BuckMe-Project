//! Forms in dialogs, opened only when the user asks.

use super::*;
use crate::model::{payment_codes, payment_name, without_accents};
use buckme_core::i18n::{is_translation, tr};

const NOT_GIVEN: &str = key!("Not informed");
const HOW_IT_CARRIES: &str = key!("What is left of the limit goes to the next month, and what goes over is taken from it.");

// ---------------------------------------------------------------------- forms

/// Expense, income or bill: the same form in the whole app.
#[derive(Clone)]
pub struct TxForm {
    pub kind: Kind,
    pub amount: String,
    pub date: String,
    pub description: String,
    pub category: Option<u64>,
    /// The user picked the category: stop guessing it from the description.
    pub selected_category: bool,
    pub account: Option<u64>,
    /// Unpaid expense: goes to Bills.
    pub to_pay: bool,
    /// Installments of the expense, or months the income repeats.
    pub times: u32,
    /// Writes "(1/3)" in the name of each one.
    pub number_them: bool,
    pub payment: String,
    pub notes: String,
    /// Shows payment method and notes.
    pub plus: bool,
    pub editing: Option<u64>,
    pub error: Option<String>,
}

fn default_category(data: &Data, kind: Kind) -> Option<u64> {
    let name = if kind == Kind::Income { "Other income" } else { "Other" };
    data.default_category(name, kind).or(data.first_category(kind))
}

impl TxForm {
    /// `month` is the one open on screen; without `account`, the default one applies.
    pub fn new(data: &Data, kind: Kind, month: YearMonth, account: Option<u64>) -> Self {
        let today = Local::now().date_naive();
        // In the current month, today; in another, the same day of that month.
        let date = if (today.year(), today.month()) == month {
            today
        } else {
            NaiveDate::from_ymd_opt(month.0, month.1, today.day().min(days_in_month(month))).unwrap_or(today)
        };
        TxForm {
            kind,
            amount: String::new(),
            date: format_date(date),
            description: String::new(),
            category: default_category(data, kind),
            selected_category: false,
            account: account.or(data.default_account()),
            to_pay: false,
            times: 1,
            number_them: kind == Kind::Expense,
            payment: String::new(),
            notes: String::new(),
            plus: false,
            editing: None,
            error: None,
        }
    }

    pub fn edit(t: &Transaction) -> Self {
        TxForm {
            kind: t.kind,
            amount: format_plain(t.amount_cents),
            date: format_date(t.date),
            description: t.description.clone(),
            category: t.category_id,
            selected_category: true,
            account: t.account_id,
            to_pay: t.to_pay(),
            times: 1,
            number_them: false,
            payment: t.payment.clone(),
            notes: t.notes.clone(),
            plus: !t.payment.is_empty() || !t.notes.is_empty(),
            editing: Some(t.id),
            error: None,
        }
    }

    /// An expense with a future date can only be a bill.
    pub fn in_future(&self) -> bool {
        self.kind == Kind::Expense && parse_date(&self.date).is_some_and(|d| d > Local::now().date_naive())
    }

    fn title(&self) -> &'static str {
        match (self.editing.is_some(), self.kind, self.to_pay) {
            (false, Kind::Income, _) => t!("New income"),
            (false, Kind::Expense, false) => t!("New expense"),
            (false, Kind::Expense, true) => t!("New bill to pay"),
            (true, Kind::Income, _) => t!("Edit income"),
            (true, Kind::Expense, false) => t!("Edit expense"),
            (true, Kind::Expense, true) => t!("Edit bill to pay"),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum MovMode {
    Transfer,
    Adjust,
}

/// Changes the balance without being income or expense.
pub struct MovForm {
    pub mode: MovMode,
    pub account: Option<u64>,
    pub to_account: Option<u64>,
    pub amount: String,
    pub date: String,
    pub description: String,
    pub error: Option<String>,
}

impl MovForm {
    pub fn new(data: &Data, mode: MovMode, account: Option<u64>) -> Self {
        let from = account.or(data.default_account());
        let to = data
            .cash_account()
            .filter(|c| Some(*c) != from)
            .or_else(|| data.default_account().filter(|c| Some(*c) != from))
            .or_else(|| data.accounts.iter().map(|a| a.id).find(|id| Some(*id) != from));
        MovForm {
            mode,
            account: from,
            to_account: to,
            amount: String::new(),
            date: format_date(Local::now().date_naive()),
            description: String::new(),
            error: None,
        }
    }
}

pub struct AcctForm {
    pub name: String,
    pub kind: AccountKind,
    pub initial: String,
    pub error: Option<String>,
}

pub struct AcctEdit {
    pub id: u64,
    pub name: String,
    pub kind: AccountKind,
    pub color: [u8; 3],
    pub error: Option<String>,
}

pub struct FilterForm {
    pub cat: Option<Option<u64>>,
    pub acc: Option<u64>,
    pub all: bool,
}

pub struct CatForm {
    pub editing: Option<u64>,
    pub name: String,
    pub kind: Kind,
    pub color: [u8; 3],
    pub budget: String,
    /// What came from the previous months, and whether to forget it.
    pub leftover: i64,
    pub reset: bool,
    pub focus_limit: bool,
    pub error: Option<String>,
}

impl CatForm {
    pub fn new(data: &Data, editing: Option<u64>, kind: Kind) -> Self {
        let month = FinApp::current_month();
        match data.category(editing) {
            Some(c) => CatForm {
                editing,
                name: c.name.clone(),
                kind: c.kind,
                color: c.color,
                budget: if c.budget_cents > 0 { format_plain(c.budget_cents) } else { String::new() },
                leftover: data.limits(month).iter().find(|l| l.id == c.id).map_or(0, |l| l.leftover),
                reset: false,
                focus_limit: false,
                error: None,
            },
            None => CatForm {
                editing: None,
                name: String::new(),
                kind,
                color: data.next_color(),
                budget: String::new(),
                leftover: 0,
                reset: false,
                focus_limit: false,
                error: None,
            },
        }
    }
}

pub struct LimitsForm {
    pub rows: Vec<(u64, String, String)>,
    pub error: Option<String>,
}

/// Mark bills as paid.
pub struct PayForm {
    pub ids: Vec<u64>,
    pub account: Option<u64>,
    pub date: String,
    pub error: Option<String>,
}

impl PayForm {
    pub fn new(data: &Data, ids: Vec<u64>) -> Self {
        let account = data.transactions.iter().find(|t| ids.contains(&t.id)).and_then(|t| t.account_id);
        PayForm {
            ids,
            account: account.filter(|a| data.account(Some(*a)).is_some()).or(data.default_account()),
            date: format_date(Local::now().date_naive()),
            error: None,
        }
    }
}

/// Database connection.
#[derive(Default)]
pub struct DatabaseForm {
    pub text: String,
    /// Shows the address field even when already connected.
    pub swap: bool,
    /// The database has no encryption: waiting for the user to decide.
    pub without_tls: bool,
    pub is_testing: bool,
    pub error: Option<String>,
}

pub enum Dialog {
    /// First run: only on this PC or online?
    Mode,
    Import(ImportedFile),
    Bank(DatabaseForm),
    /// The database and this PC hold different data: which one wins?
    Choice,
    /// The internet is back: send what was done without it to the database?
    Relink,
    Tx(TxForm),
    Mov(MovForm),
    Pay(PayForm),
    /// A transfer or balance adjustment of the statement.
    ViewMov(u64),
    NewAccount(AcctForm),
    Manage,
    EditAccount(AcctEdit),
    Filters(FilterForm),
    Category(CatForm),
    Limits(LimitsForm),
    Currency(&'static str),
    Confirm(Confirm),
}

pub(super) enum Out {
    Stay,
    Close,
    Submit,
    Next(Dialog),
}

/// "Amount ($)", with the symbol of the main currency.
fn in_currency(label: &str) -> String {
    format!("{label} ({})", main_currency().symbol())
}

fn submit_key(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !egui::Popup::is_any_open(ctx)
}

pub(super) fn focus_if(r: egui::Response, focus: bool) {
    if focus {
        r.request_focus();
    }
}

fn account_combo(ui: &mut Ui, id: &str, data: &Data, value: &mut Option<u64>, h: f32) {
    combo(ui, id, &data.account_name(*value), h, |ui| {
        for a in &data.accounts {
            ui.selectable_value(value, Some(a.id), a.name.as_str());
        }
    });
}

fn kind_combo(ui: &mut Ui, id: &str, value: &mut AccountKind, h: f32) {
    combo(ui, id, value.label(), h, |ui| {
        for k in [AccountKind::Bank, AccountKind::Cash] {
            ui.selectable_value(value, k, k.label());
        }
    });
}

fn color_field(ui: &mut Ui, color: &mut [u8; 3], h: f32) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = vec2(ui.available_width(), h);
        ui.color_edit_button_srgb(color);
    });
}

impl FinApp {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let tight = self.lay.tiny();
        let focus = std::mem::take(&mut self.focus_first);
        let out = match &mut d {
            Dialog::Bank(f) => self.database_dialog(ctx, f, focus),
            Dialog::Choice => self.choice_dialog(ctx),
            Dialog::Relink => self.relink_dialog(ctx),
            Dialog::Mode => self.mode_dialog(ctx),
            Dialog::Import(i) => self.import_dialog(ctx, i),
            Dialog::Tx(f) => self.tx_dialog(ctx, f, focus, tight),
            Dialog::Mov(f) => self.mov_dialog(ctx, f, focus, tight),
            Dialog::Pay(f) => self.pay_dialog(ctx, f),
            Dialog::NewAccount(f) => self.new_account_dialog(ctx, f, focus),
            Dialog::ViewMov(id) => self.view_mov_dialog(ctx, *id),
            Dialog::Manage => self.manage_dialog(ctx),
            Dialog::EditAccount(f) => self.edit_account_dialog(ctx, f, focus),
            Dialog::Filters(f) => self.filters_dialog(ctx, f),
            Dialog::Category(f) => self.category_dialog(ctx, f, focus),
            Dialog::Limits(f) => self.limits_dialog(ctx, f, focus, tight),
            Dialog::Currency(m) => self.currency_dialog(ctx, m),
            Dialog::Confirm(c) => self.confirm_dialog(ctx, *c),
        };
        match out {
            Out::Stay => self.dialog = Some(d),
            Out::Close => {}
            Out::Next(n) => self.open(n),
            Out::Submit => {
                let done = match &mut d {
                    Dialog::Bank(f) => self.connect_database(f),
                    Dialog::Tx(f) => self.submit_tx(f),
                    Dialog::Mov(f) => self.submit_mov(f),
                    Dialog::Pay(f) => self.submit_payment(f),
                    Dialog::NewAccount(f) => self.create_account(f),
                    Dialog::EditAccount(f) => self.save_account(f),
                    Dialog::Filters(f) => {
                        self.filter_cat = f.cat;
                        self.filter_account = f.acc;
                        self.all_months = f.all;
                        self.tx_page = 0;
                        true
                    }
                    Dialog::Category(f) => self.save_category(f),
                    Dialog::Limits(f) => self.save_limits(f),
                    Dialog::Currency(m) => self.switch_main_currency(m),
                    Dialog::Confirm(c) => {
                        self.do_delete(*c);
                        true
                    }
                    Dialog::ViewMov(_) | Dialog::Manage | Dialog::Choice | Dialog::Relink | Dialog::Mode | Dialog::Import(_) => true,
                };
                if !done {
                    self.dialog = Some(d);
                }
            }
        }
    }

    // ------------------------------------------------------------------ transaction

    fn tx_dialog(&self, ctx: &egui::Context, f: &mut TxForm, focus: bool, tight: bool) -> Out {
        let data = &self.data;
        let h = if tight { 34.0 } else { 42.0 };
        let gap = if tight { 9.0 } else { 14.0 };
        let new = f.editing.is_none();
        let mut delete = false;
        let (close, res) = modal(ctx, "dlg_tx", f.title(), 520.0, tight, |ui| {
            let p = pal(ui);
            let sel = if f.kind == Kind::Income { 0 } else { 1 };
            if let Some(i) = segment(ui, &[t!("Income"), t!("Expense")], sel, SegStyle::Kind, Some(ui.available_width()), false) {
                let k = if i == 0 { Kind::Income } else { Kind::Expense };
                if k != f.kind {
                    f.kind = k;
                    f.selected_category = false;
                    f.category = data.guess_category(&f.description, k).or(default_category(data, k));
                    f.number_them = k == Kind::Expense;
                }
            }
            let kind = f.kind;
            let income = kind == Kind::Income;
            let to_pay = f.to_pay && !income;
            let several = f.times > 1;
            ui.add_space(gap);
            let amount = if several && !income { t!("Amount of each installment") } else { t!("Amount") };
            let date_and_name = match (to_pay, several) {
                (true, true) => t!("First due date"),
                (true, false) => t!("Due date"),
                (false, true) => t!("Date of the first one"),
                (false, false) => t!("Date"),
            };
            two(
                ui,
                gap,
                |ui| labeled(ui, &in_currency(amount), |ui| focus_if(text_input(ui, &mut f.amount, &zero_sample(), h), focus)),
                |ui| labeled(ui, date_and_name, |ui| date_field(ui, &mut f.date, h, None)),
            );
            ui.add_space(gap);
            let sample = if income { t!("E.g. Salary") } else { t!("E.g. Groceries, rent, laptop") };
            let changed = labeled(ui, t!("What was it?"), |ui| text_input(ui, &mut f.description, sample, h).changed());
            if changed && !f.selected_category {
                f.category = data.guess_category(&f.description, kind).or(f.category);
            }
            ui.add_space(gap);
            let before = f.category;
            let account = if income {
                t!("It went into")
            } else if to_pay {
                t!("I will pay from")
            } else {
                t!("It came out of")
            };
            two(
                ui,
                gap,
                |ui| {
                    labeled(ui, t!("Category"), |ui| {
                        combo(ui, "tx_cat", &data.category_name(f.category), h, |ui| {
                            for c in data.categories.iter().filter(|c| c.kind == kind) {
                                ui.selectable_value(&mut f.category, Some(c.id), c.name.as_str());
                            }
                        })
                    })
                },
                |ui| labeled(ui, account, |ui| account_combo(ui, "tx_account", data, &mut f.account, h)),
            );
            if f.category != before {
                f.selected_category = true;
            }
            if new {
                ui.add_space(gap);
                let future = f.in_future();
                f.to_pay |= future;
                two(
                    ui,
                    gap,
                    |ui| {
                        let name = if income { t!("Repeat for how many months?") } else { t!("In how many installments?") };
                        labeled(ui, name, |ui| {
                            ui.spacing_mut().interact_size = vec2(ui.available_width(), h);
                            ui.add(egui::DragValue::new(&mut f.times).range(1..=120).speed(0.1).custom_formatter(move |n, _| if income { tn!(n, "{n} month", "{n} months") } else { format!("{n}x") }).custom_parser(|s| parse_decimal(s)))
                                .on_hover_text(t!("Click to type or drag sideways"));
                        })
                    },
                    |ui| {
                        if income {
                            return;
                        }
                        labeled(ui, t!("Already paid?"), |ui| {
                            let sel = f.to_pay as usize;
                            if let Some(i) = segment(ui, &[t!("Paid"), t!("Not yet")], sel, SegStyle::Brand, Some(ui.available_width()), false) {
                                f.to_pay = i == 1;
                            }
                        });
                    },
                );
                if several {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let name = if income { t!("Number them (1/3)") } else { t!("Number the installments (1/3)") };
                        ui.checkbox(&mut f.number_them, rt(name, 13.0, 450.0, p.text));
                        if let Some(v) = parse_money(&f.amount) {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(rt(t!("Total: {amount}", amount = format_money(v.abs() * f.times as i64)), 13.0, 560.0, p.text));
                            });
                        }
                    });
                }
                let banknote = match (income, future, f.to_pay, several) {
                    (true, ..) => None,
                    (_, true, ..) => Some(t!("The date is in the future, so it goes to Bills.")),
                    (_, _, true, _) => Some(t!("It goes to Bills. The balance only changes when you pay.")),
                    (_, _, false, true) => Some(t!("The next installments go to Bills, to pay later.")),
                    _ => None,
                };
                if let Some(t) = banknote {
                    ui.add_space(8.0);
                    ui.label(rt(t, 12.0, 450.0, p.sub));
                }
            }
            ui.add_space(if tight { 6.0 } else { 10.0 });
            if f.plus {
                let mut in_cash = false;
                two(
                    ui,
                    gap,
                    |ui| {
                        labeled(ui, t!("Payment method"), |ui| {
                            let current = if f.payment.is_empty() { tr(NOT_GIVEN) } else { payment_name(&f.payment) }.to_string();
                            combo(ui, "tx_payment", &current, h, |ui| {
                                ui.selectable_value(&mut f.payment, String::new(), tr(NOT_GIVEN));
                                for p in payment_codes() {
                                    // paying in cash already selects the cash account
                                    in_cash |= ui.selectable_value(&mut f.payment, p.to_string(), payment_name(p)).clicked() && p == "cash";
                                }
                            })
                        })
                    },
                    |ui| labeled(ui, t!("Note"), |ui| { text_input(ui, &mut f.notes, t!("Optional"), h); }),
                );
                if in_cash {
                    f.account = data.cash_account().or(f.account);
                }
            } else if ActionButton::new(Btn::Link, t!("More options")).icon(Icon::Plus).font(13.0).h(26.0).show(ui).clicked() {
                f.plus = true;
            }
            error_line(ui, &f.error);
            modal_footer_with_delete(ui, t!("Save"), Btn::Primary, tight, (!new).then_some(&mut delete))
        });
        match f.editing {
            Some(id) if delete => Out::Next(Dialog::Confirm(Confirm::DeleteTx(id))),
            _ => finish(close, res, ctx),
        }
    }

    /// Opens the transaction to see, change or delete it.
    pub(super) fn open_entry(&mut self, id: u64) {
        if let Some(t) = self.data.transactions.iter().find(|t| t.id == id) {
            let f = TxForm::edit(t);
            self.open(Dialog::Tx(f));
        }
    }

    // ------------------------------------------------------------------ account movement

    fn view_mov_dialog(&self, ctx: &egui::Context, id: u64) -> Out {
        let Some(t) = self.data.transfers.iter().find(|t| t.id == id) else { return Out::Close };
        let account = |c: Option<u64>| c.map(|c| self.data.account_name(Some(c)));
        let accounts = match (account(t.from), account(t.to)) {
            (Some(a), Some(b)) => t!("From {from} to {to}", from = a, to = b),
            (a, b) => a.or(b).unwrap_or_default(),
        };
        // in an adjustment, leaving an account means the balance goes down
        let amount = if t.to.is_none() { money_text(-t.amount_cents) } else { money_text(t.amount_cents) };
        let (mut delete, mut done) = (false, false);
        let (close, _) = modal(ctx, "dlg_view_mov", t.kind_label(), 420.0, false, |ui| {
            let p = pal(ui);
            ui.label(big(amount, 30.0, p.brand));
            ui.add_space(6.0);
            for text in [t.description.as_str(), &accounts, &format_date(t.date)] {
                if !text.is_empty() && text != t.kind_label() {
                    ui.add(egui::Label::new(rt(text, 13.5, 460.0, p.text)).wrap());
                }
            }
            ui.add_space(20.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::right_to_left(Align::Center), |ui| {
                done = ActionButton::new(Btn::Primary, t!("Close")).show(ui).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    delete = ActionButton::new(Btn::Default, t!("Delete")).icon(Icon::Trash2).show(ui).clicked();
                });
            });
        });
        if delete {
            Out::Next(Dialog::Confirm(Confirm::DeleteTransfer(id)))
        } else if close || done {
            Out::Close
        } else {
            Out::Stay
        }
    }

    fn mov_dialog(&self, ctx: &egui::Context, f: &mut MovForm, focus: bool, tight: bool) -> Out {
        let data = &self.data;
        let (title, label) = match f.mode {
            MovMode::Transfer => (t!("Move money"), t!("Move")),
            MovMode::Adjust => (t!("Fix balance"), t!("Fix balance")),
        };
        let h = if tight { 34.0 } else { 42.0 };
        let gap = 14.0;
        let transfer = f.mode == MovMode::Transfer;
        let fix = f.mode == MovMode::Adjust;
        let (close, res) = modal(ctx, "dlg_mov", title, 500.0, tight, |ui| {
            two(
                ui,
                gap,
                |ui| labeled(ui, if transfer { t!("From") } else { t!("Account") }, |ui| account_combo(ui, "mov_account", data, &mut f.account, h)),
                |ui| {
                    if transfer {
                        labeled(ui, t!("To"), |ui| account_combo(ui, "mov_to", data, &mut f.to_account, h));
                    } else {
                        labeled(ui, t!("Date"), |ui| { date_field(ui, &mut f.date, h, None); })
                    }
                },
            );
            if let Some(acc) = f.account {
                let date = if fix { parse_date(&f.date).unwrap_or_else(|| Local::now().date_naive()) } else { Local::now().date_naive() };
                ui.add_space(8.0);
                ui.label(rt(
                    t!("Balance of {account}: {amount}", account = data.account_name(Some(acc)), amount = money_text(data.account_balance(acc, date))),
                    12.0,
                    450.0,
                    pal(ui).sub,
                ));
            }
            ui.add_space(12.0);
            two(
                ui,
                gap,
                |ui| {
                    labeled(ui, &in_currency(if fix { t!("Right balance") } else { t!("Amount") }), |ui| {
                        focus_if(text_input(ui, &mut f.amount, &zero_sample(), h), focus)
                    })
                },
                |ui| {
                    if transfer {
                        labeled(ui, t!("Date"), |ui| { date_field(ui, &mut f.date, h, None); })
                    }
                },
            );
            if fix {
                ui.add_space(14.0);
                ui.label(rt(t!("The adjustment does not change your income or expenses."), 13.0, 420.0, pal(ui).text));
            } else {
                ui.add_space(14.0);
                labeled(ui, t!("Description (optional)"), |ui| text_input(ui, &mut f.description, "", h));
            }
            error_line(ui, &f.error);
            modal_footer(ui, label, Btn::Primary, tight)
        });
        finish(close, res, ctx)
    }

    fn pay_dialog(&self, ctx: &egui::Context, f: &mut PayForm) -> Out {
        let data = &self.data;
        let open_count: Vec<&Transaction> = data.transactions.iter().filter(|t| t.to_pay() && f.ids.contains(&t.id)).collect();
        // paid or deleted on another device while the dialog was open
        let Some(first) = open_count.first() else { return Out::Close };
        let total: i64 = open_count.iter().map(|t| t.amount_cents).sum();
        let name = if open_count.len() == 1 { first.description.clone() } else { tn!(open_count.len(), "{n} bill", "{n} bills") };
        let (close, res) = modal(ctx, "dlg_pay", t!("Mark as paid"), 440.0, false, |ui| {
            let p = pal(ui);
            ui.add(egui::Label::new(rt(name, 14.0, 560.0, p.text)).truncate());
            ui.label(big(format_money(total), 30.0, p.ink));
            ui.add_space(14.0);
            two(
                ui,
                14.0,
                |ui| labeled(ui, t!("I paid from"), |ui| account_combo(ui, "pay_account", data, &mut f.account, 42.0)),
                |ui| labeled(ui, t!("Payment day"), |ui| { date_field(ui, &mut f.date, 42.0, Some(Local::now().date_naive())); }),
            );
            error_line(ui, &f.error);
            modal_footer(ui, t!("Paid"), Btn::Primary, false)
        });
        finish(close, res, ctx)
    }

    // ------------------------------------------------------------------ accounts

    fn new_account_dialog(&self, ctx: &egui::Context, f: &mut AcctForm, focus: bool) -> Out {
        let (close, res) = modal(ctx, "dlg_new_account", t!("New account"), 500.0, false, |ui| {
            labeled(ui, t!("Name"), |ui| focus_if(text_input(ui, &mut f.name, t!("E.g. My bank, Savings"), 42.0), focus));
            ui.add_space(14.0);
            labeled(ui, t!("Type"), |ui| kind_combo(ui, "new_account_kind", &mut f.kind, 42.0));
            ui.add_space(14.0);
            labeled(ui, t!("Current balance (optional)"), |ui| text_input(ui, &mut f.initial, &zero_sample(), 42.0));
            error_line(ui, &f.error);
            modal_footer(ui, t!("Create account"), Btn::Primary, false)
        });
        finish(close, res, ctx)
    }

    fn manage_dialog(&mut self, ctx: &egui::Context) -> Out {
        let today = Local::now().date_naive();
        let rows: Vec<(u64, String, [u8; 3], i64, bool)> = self
            .data
            .accounts
            .iter()
            .map(|a| (a.id, a.name.clone(), a.color, self.data.account_balance(a.id, today), self.data.account_has_movements(a.id)))
            .collect();
        let mut out = Out::Stay;
        let mut select = None;
        let (close, _) = modal(ctx, "dlg_manage", t!("Manage accounts"), 500.0, false, |ui| {
            let p = pal(ui);
            for (i, (id, name, color, bal, used)) in rows.iter().enumerate() {
                if i > 0 {
                    let r = ui.available_rect_before_wrap();
                    hline(ui, r.top(), r.left(), r.right());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    dot(ui, color32(*color));
                    if ActionButton::new(Btn::Link, name).font(13.0).show(ui).on_hover_text(t!("See statement")).clicked() {
                        select = Some(*id);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let del = icon_button_sized(
                            ui,
                            Icon::Trash2,
                            if *used { t!("Only an account without movements can be deleted") } else { t!("Delete account") },
                            true,
                            !*used,
                            32.0,
                            17.0,
                        );
                        if del.clicked() {
                            out = Out::Next(Dialog::Confirm(Confirm::DeleteAccount(*id)));
                        }
                        if icon_button(ui, Icon::Pencil, t!("Edit account"), false).clicked() {
                            if let Some(a) = self.data.account(Some(*id)) {
                                out = Out::Next(Dialog::EditAccount(AcctEdit {
                                    id: a.id,
                                    name: a.name.clone(),
                                    kind: a.kind,
                                    color: a.color,
                                    error: None,
                                }));
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(rt(money_text(*bal), 13.0, 630.0, if *bal < 0 { p.bad } else { p.ink }));
                    });
                });
                ui.add_space(8.0);
            }
        });
        if let Some(id) = select {
            self.open_statement(Some(id));
            return Out::Close;
        }
        if close {
            Out::Close
        } else {
            out
        }
    }

    fn edit_account_dialog(&self, ctx: &egui::Context, f: &mut AcctEdit, focus: bool) -> Out {
        let (close, res) = modal(ctx, "dlg_edit_account", t!("Edit account"), 500.0, false, |ui| {
            labeled(ui, t!("Name"), |ui| focus_if(text_input(ui, &mut f.name, "", 42.0), focus));
            ui.add_space(14.0);
            two(
                ui,
                14.0,
                |ui| labeled(ui, t!("Type"), |ui| kind_combo(ui, "edit_account_kind", &mut f.kind, 42.0)),
                |ui| labeled(ui, t!("Color"), |ui| color_field(ui, &mut f.color, 42.0)),
            );
            error_line(ui, &f.error);
            modal_footer(ui, t!("Save changes"), Btn::Primary, false)
        });
        finish(close, res, ctx)
    }

    fn save_account(&mut self, f: &mut AcctEdit) -> bool {
        let name = f.name.trim().to_string();
        if name.is_empty() || self.data.find_account(&name).is_some_and(|id| id != f.id) {
            f.error = Some(t!("Choose a new name for the account.").into());
            return false;
        }
        if let Some(a) = self.data.accounts.iter_mut().find(|a| a.id == f.id) {
            a.name = name;
            a.kind = f.kind;
            a.color = f.color;
        }
        self.set_status(t!("Account updated."), false);
        self.dirty = true;
        true
    }

    // ------------------------------------------------------------------ filters

    fn filters_dialog(&mut self, ctx: &egui::Context, f: &mut FilterForm) -> Out {
        let data = &self.data;
        let mut clear = false;
        let (close, res) = modal(ctx, "dlg_filters", t!("Filter transactions"), 500.0, false, |ui| {
            two(
                ui,
                14.0,
                |ui| {
                    let sel = match f.cat {
                        None => t!("All").to_string(),
                        Some(id) => data.category_name(id),
                    };
                    labeled(ui, t!("Category"), |ui| {
                        combo(ui, "filter_cat", &sel, 42.0, |ui| {
                            ui.selectable_value(&mut f.cat, None, t!("All"));
                            for c in &data.categories {
                                ui.selectable_value(&mut f.cat, Some(Some(c.id)), c.name.as_str());
                            }
                            ui.selectable_value(&mut f.cat, Some(None), t!("No category"));
                        })
                    })
                },
                |ui| {
                    let sel = if f.acc.is_none() { t!("All").to_string() } else { data.account_name(f.acc) };
                    labeled(ui, t!("Account"), |ui| {
                        combo(ui, "filter_account", &sel, 42.0, |ui| {
                            ui.selectable_value(&mut f.acc, None, t!("All"));
                            for a in &data.accounts {
                                ui.selectable_value(&mut f.acc, Some(a.id), a.name.as_str());
                            }
                        })
                    })
                },
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.all, rt(t!("All months"), 13.0, 450.0, pal(ui).text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ActionButton::new(Btn::Link, t!("Clear filters")).show(ui).clicked() {
                        clear = true;
                    }
                });
            });
            modal_footer(ui, t!("Apply filters"), Btn::Primary, false)
        });
        if clear {
            let (k, s) = (self.filter_kind, self.search.clone());
            self.clear_filters();
            self.filter_kind = k;
            self.search = s;
            return Out::Close;
        }
        finish(close, res, ctx)
    }

    // ------------------------------------------------------------------ categories

    fn category_dialog(&self, ctx: &egui::Context, f: &mut CatForm, focus: bool) -> Out {
        let title = if f.editing.is_some() { t!("Edit category") } else { t!("New category") };
        let (close, res) = modal(ctx, "dlg_category", title, 500.0, false, |ui| {
            if f.editing.is_none() {
                let sel = if f.kind == Kind::Income { 0 } else { 1 };
                if let Some(i) = segment(ui, &[t!("Income"), t!("Expense")], sel, SegStyle::Kind, Some(ui.available_width()), false) {
                    f.kind = if i == 0 { Kind::Income } else { Kind::Expense };
                }
                ui.add_space(16.0);
            }
            let w = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let name_w = (w - 14.0) * 0.75;
                ui.allocate_ui_with_layout(vec2(name_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(name_w);
                    labeled(ui, t!("Name"), |ui| focus_if(text_input(ui, &mut f.name, t!("E.g. Travel"), 42.0), focus && !f.focus_limit));
                });
                ui.allocate_ui_with_layout(vec2(w - 14.0 - name_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w - 14.0 - name_w);
                    labeled(ui, t!("Color"), |ui| color_field(ui, &mut f.color, 42.0));
                });
            });
            if f.kind == Kind::Expense {
                ui.add_space(14.0);
                labeled(ui, &in_currency(t!("Monthly limit")), |ui| {
                    focus_if(text_input(ui, &mut f.budget, t!("No limit"), 42.0), focus && f.focus_limit)
                });
                ui.add_space(8.0);
                let p = pal(ui);
                if f.leftover == 0 || f.reset {
                    ui.add(egui::Label::new(rt(tr(HOW_IT_CARRIES), 12.0, 450.0, p.sub)).wrap());
                } else {
                    ui.horizontal(|ui| {
                        let amount = format_money(f.leftover.abs());
                        let t = if f.leftover > 0 { t!("{amount} left over from before", amount = amount) } else { t!("{amount} overspent before", amount = amount) };
                        ui.label(rt(t, 12.5, 520.0, if f.leftover > 0 { p.good } else { p.bad }));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            f.reset = ActionButton::new(Btn::Link, t!("Reset")).font(12.5).h(24.0).show(ui).on_hover_text(t!("Starts counting again this month")).clicked();
                        });
                    });
                }
            }
            error_line(ui, &f.error);
            let label = if f.editing.is_some() { t!("Save changes") } else { t!("Create category") };
            modal_footer(ui, label, Btn::Primary, false)
        });
        finish(close, res, ctx)
    }

    fn save_category(&mut self, f: &mut CatForm) -> bool {
        let month = Self::current_month();
        let name = f.name.trim().to_string();
        let taken = self
            .data
            .categories
            .iter()
            .any(|c| Some(c.id) != f.editing && c.kind == f.kind && without_accents(&c.name) == without_accents(&name));
        if name.is_empty() || is_translation(&name, "No category") || taken {
            f.error = Some(t!("Choose a different name for the category.").into());
            return false;
        }
        let budget = if f.kind == Kind::Income || f.budget.trim().is_empty() {
            0
        } else {
            match parse_money(&f.budget) {
                Some(v) if v >= 0 => v,
                _ => {
                    f.error = Some(t!("Use a positive limit or leave it empty.").into());
                    return false;
                }
            }
        };
        match f.editing {
            Some(id) => {
                if let Some(c) = self.data.categories.iter_mut().find(|c| c.id == id) {
                    c.name = name.clone();
                    c.color = f.color;
                }
                self.data.set_limit(id, budget, month);
                if f.reset {
                    self.data.reset_carry(id, month);
                }
            }
            None => {
                let id = self.data.add_category(&name, f.kind, f.color, 0);
                self.data.set_limit(id, budget, month);
            }
        }
        self.cat_search.clear();
        self.cat_tab = if f.kind == Kind::Income { 2 } else if budget > 0 { 0 } else { 1 };
        self.cat_page = 0;
        self.set_status(t!("Category “{name}” saved.", name = name), false);
        self.dirty = true;
        true
    }

    fn limits_dialog(&self, ctx: &egui::Context, f: &mut LimitsForm, focus: bool, tight: bool) -> Out {
        let max_h = (self.lay.h - 260.0).max(200.0);
        let h = if self.lay.h <= 755.0 { 32.0 } else { 42.0 };
        let (close, res) = modal(ctx, "dlg_limits", t!("Adjust limits"), 500.0, tight, |ui| {
            ui.add(egui::Label::new(rt(format!("{} {}", t!("When empty, the category has no limit."), tr(HOW_IT_CARRIES)), 12.0, 450.0, pal(ui).sub)).wrap());
            ui.add_space(12.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                let gap = if h < 40.0 { 8.0 } else { 14.0 };
                let mut first = focus;
                for pair in f.rows.chunks_mut(2) {
                    let (a, b) = match pair {
                        [a, b] => (a, Some(b)),
                        [a] => (a, None),
                        _ => continue,
                    };
                    two(
                        ui,
                        14.0,
                        |ui| {
                            labeled(ui, &in_currency(&a.1), |ui| {
                                focus_if(text_input(ui, &mut a.2, t!("No limit"), h), std::mem::take(&mut first))
                            })
                        },
                        |ui| {
                            if let Some(b) = b {
                                labeled(ui, &in_currency(&b.1), |ui| text_input(ui, &mut b.2, t!("No limit"), h));
                            }
                        },
                    );
                    ui.add_space(gap);
                }
            });
            error_line(ui, &f.error);
            modal_footer(ui, t!("Save limits"), Btn::Primary, tight)
        });
        finish(close, res, ctx)
    }

    fn save_limits(&mut self, f: &mut LimitsForm) -> bool {
        let mut values = Vec::new();
        for (id, _, v) in &f.rows {
            let cents = if v.trim().is_empty() { Some(0) } else { parse_money(v).filter(|c| *c >= 0) };
            let Some(c) = cents else {
                f.error = Some(t!("Use a positive amount or leave it empty.").into());
                return false;
            };
            values.push((*id, c));
        }
        for (id, c) in values {
            self.data.set_limit(id, c, Self::current_month());
        }
        self.cat_page = 0;
        self.set_status(t!("Limits updated."), false);
        self.dirty = true;
        true
    }

    pub(super) fn open_limits(&mut self) {
        let rows = self
            .data
            .categories
            .iter()
            .filter(|c| c.kind == Kind::Expense)
            .map(|c| (c.id, c.name.clone(), if c.budget_cents > 0 { format_plain(c.budget_cents) } else { String::new() }))
            .collect();
        self.open(Dialog::Limits(LimitsForm { rows, error: None }));
    }

    // ------------------------------------------------------------------ deletions

    fn confirm_dialog(&self, ctx: &egui::Context, c: Confirm) -> Out {
        let (what, extra) = match c {
            Confirm::DeleteTx(id) => match self.data.transactions.iter().find(|t| t.id == id) {
                Some(t) => (
                    t!("Delete “{name}”?", name = t.description),
                    format!("{} · {}. {} ", money_text(t.signed()), format_date(t.date), t!("The balance goes back to what it was.")),
                ),
                None => return Out::Close,
            },
            Confirm::DeleteCat(id) => {
                let n = self.data.transactions.iter().filter(|t| t.category_id == Some(id)).count();
                let extra = if n > 0 { tn!(n, "{n} transaction will have no category.", "{n} transactions will have no category.") + " " } else { String::new() };
                (t!("Delete the category {name}?", name = self.data.category_name(Some(id))), extra)
            }
            Confirm::DeleteTransfer(id) => match self.data.transfers.iter().find(|t| t.id == id) {
                Some(t) => (
                    t!("Delete “{name}”?", name = t.name()),
                    format!("{} · {}. {} ", format_money(t.amount_cents), format_date(t.date), t!("The balance goes back to what it was.")),
                ),
                None => return Out::Close,
            },
            Confirm::DeleteAccount(id) => (t!("Delete the account {name}?", name = self.data.account_name(Some(id))), String::new()),
        };
        let (close, res) = modal(ctx, "dlg_confirm", "", 408.0, false, |ui| {
            let p = pal(ui);
            tile(ui, Icon::Trash2, TileKind::Bad, 32.0);
            ui.add_space(16.0);
            ui.add(egui::Label::new(rt(what, 21.0, 630.0, p.ink).extra_letter_spacing(-0.65)).wrap());
            ui.add_space(10.0);
            ui.add(egui::Label::new(rt(format!("{extra}{}", t!("This cannot be undone.")), 13.0, 420.0, p.text)).wrap());
            ui.add_space(16.0);
            let mut cancel = false;
            let mut ok = false;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ActionButton::new(Btn::Danger, t!("Delete")).show(ui).clicked() {
                    ok = true;
                }
                if ActionButton::new(Btn::Default, t!("Cancel")).show(ui).clicked() {
                    cancel = true;
                }
            });
            (cancel, ok)
        });
        // Enter does not confirm a deletion: only a click does.
        match res.unwrap_or((false, false)) {
            _ if close => Out::Close,
            (true, _) => Out::Close,
            (_, true) => Out::Submit,
            _ => Out::Stay,
        }
    }

    fn do_delete(&mut self, c: Confirm) {
        match c {
            Confirm::DeleteTx(id) => {
                self.data.transactions.retain(|t| t.id != id);
                self.set_status(t!("Transaction deleted."), false);
            }
            Confirm::DeleteCat(id) => {
                self.data.categories.retain(|c| c.id != id);
                for t in self.data.transactions.iter_mut().filter(|t| t.category_id == Some(id)) {
                    t.category_id = None;
                }
                if self.filter_cat == Some(Some(id)) {
                    self.filter_cat = None;
                }
                self.set_status(t!("Category deleted."), false);
            }
            Confirm::DeleteTransfer(id) => {
                self.data.transfers.retain(|t| t.id != id);
                self.set_status(t!("Movement deleted."), false);
            }
            Confirm::DeleteAccount(id) => {
                // only offered for accounts without movements
                if self.data.account_has_movements(id) {
                    return;
                }
                self.data.accounts.retain(|a| a.id != id);
                for opt in [&mut self.filter_account, &mut self.sel_account] {
                    if *opt == Some(id) {
                        *opt = None;
                    }
                }
                if self.sel_account.is_none() {
                    self.sel_account = self.data.default_account();
                }
                self.set_status(t!("Account deleted."), false);
            }
        }
        self.dirty = true;
    }
}

/// Joins X/Esc, Cancel, main button and Enter into a single result.
pub(super) fn finish(close: bool, res: Option<(bool, bool)>, ctx: &egui::Context) -> Out {
    let (cancel, ok) = res.unwrap_or((false, false));
    if close || cancel {
        Out::Close
    } else if ok || submit_key(ctx) {
        Out::Submit
    } else {
        Out::Stay
    }
}
