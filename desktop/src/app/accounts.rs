//! Accounts: total money, account cards (deposit, withdrawal, transfer,
//! fix balance) and the paginated statement of the selected account.

use super::*;

/// A row of an account statement.
pub(super) struct Line {
    date: NaiveDate,
    order: u64,
    description: String,
    /// Account name; for a transfer, "Bank → Cash".
    account: String,
    kind: &'static str,
    color: fn(&Pal) -> Color32,
    /// How much the balance changed.
    value: i64,
    /// Transfer seen in the statement of all accounts: the amount went from one to another.
    moved: Option<i64>,
    pub(super) balance: i64,
    tx_id: Option<u64>,
    transfer_id: Option<u64>,
}

const COLS: [Col; 6] = [
    col_n(key!("Date"), 177.0),
    col(key!("Description"), 298.0),
    col(key!("Type"), 135.0),
    col_n(key!("Amount"), 201.0),
    col_n(key!("Balance after"), 182.0),
    col_r(key!("Actions"), 99.0),
];

const COLS_ALL: [Col; 7] = [
    col_n(key!("Date"), 140.0),
    col(key!("Description"), 262.0),
    col(key!("Account"), 190.0),
    col(key!("Type"), 130.0),
    col_n(key!("Amount"), 160.0),
    col_n(key!("Balance after"), 160.0),
    col_r(key!("Actions"), 93.0),
];

impl FinApp {
    pub(super) fn accounts(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let l = self.lay;
        let top0 = ui.cursor().top();
        let today = Local::now().date_naive();
        if self.data.account(self.sel_account).is_none() {
            self.sel_account = self.data.default_account();
        }

        // ---------------------------------------------------------- cards
        let card_h = if l.short() { 187.0 } else { l.vh(29.0).clamp(214.0, 280.0) };
        let row = take_row(ui, card_h);
        let cols = split_cols(row, &[1.0, 1.14, 1.14], l.gap());
        self.all_funds_card(ui, cols[0], today);

        let n = self.data.accounts.len();
        let sel_idx = self.data.accounts.iter().position(|a| Some(a.id) == self.sel_account).unwrap_or(0);
        let start = sel_idx.min(n.saturating_sub(2));
        let visible: Vec<u64> = self.data.accounts.iter().skip(start).take(2).map(|a| a.id).collect();
        for (i, id) in visible.iter().enumerate() {
            self.fund_card(ui, cols[i + 1], *id, today);
        }
        // more than two accounts: arrows to see the others
        if n > 2 {
            let tr = Rect::from_min_size(pos2(cols[1].left(), row.bottom() + 4.0), vec2(cols[1].width() + cols[2].width() + l.gap(), 26.0));
            let mut u = child(ui, tr, Layout::right_to_left(Align::Center));
            u.spacing_mut().item_spacing.x = 2.0;
            if icon_button_sized(&mut u, Icon::ChevronRight, t!("Next account"), false, sel_idx + 1 < n, 26.0, 15.0).clicked() {
                self.open_statement(Some(self.data.accounts[(sel_idx + 1).min(n - 1)].id));
            }
            u.label(rt(t!("{value} of {total}", value = sel_idx + 1, total = n), 12.0, 450.0, p.sub));
            if icon_button_sized(&mut u, Icon::ChevronLeft, t!("Previous account"), false, sel_idx > 0, 26.0, 15.0).clicked() {
                self.open_statement(Some(self.data.accounts[sel_idx.saturating_sub(1)].id));
            }
            ui.add_space(26.0);
        }

        ui.add_space(l.gap());

        // ---------------------------------------------------------- statement
        let sel = if self.all_accounts { None } else { self.sel_account };
        let mut lines = self.statement(sel);
        // they already come from newest to oldest
        self.statement_sorting.apply(&mut lines, |i, l, column| match column {
            "Date" => SortKey::Number(-(i as i64)),
            "Description" => SortKey::text(&l.description),
            "Account" if sel.is_none() => SortKey::text(&l.account),
            "Type" => SortKey::text(l.kind),
            "Amount" => SortKey::Number(l.value),
            "Balance after" => SortKey::Number(l.balance),
            _ => SortKey::Nothing,
        });
        let title = match sel {
            Some(id) => t!("Statement of {account}", account = self.data.account_name(Some(id))),
            None => t!("Full statement").to_string(),
        };
        let balance_on = |d: NaiveDate| sel.map_or_else(|| self.data.balance_until(d), |id| self.data.account_balance(id, d));
        let start_bal = balance_on(last_day(add_months(self.month, -1)));
        let end_bal = balance_on(last_day(self.month));

        let (pad, head_mb, row_h) = if l.short() {
            (Margin { left: 15, right: 15, top: 12, bottom: 8 }, 8.0, 37.0)
        } else {
            (Margin { left: 24, right: 24, top: 18, bottom: 14 }, 14.0, 47.0)
        };
        let used = ui.cursor().top() - top0;
        let free = self.view_h - used - (pad.top + pad.bottom) as f32 - 26.0 - head_mb - 34.0 - 8.0 - 32.0 - 2.0;
        let per_page = ((free / row_h).floor() as usize).clamp(3, 10);
        let pages = lines.len().div_ceil(per_page).max(1);
        self.ledger_page = self.ledger_page.min(pages - 1);

        let mut del = None;
        let mut view_mov = None;
        let mut edit_tx = None;
        let mut page = self.ledger_page;
        let mut sort = self.statement_sorting;
        let cols: &[Col] = if sel.is_none() { &COLS_ALL } else { &COLS };
        Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(pad)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_height(26.0);
                    let month = month_name(self.month.1);
                    ui.label(rt(format!("{title} · {month}"), 16.0, 630.0, p.ink).extra_letter_spacing(-0.38));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(rt(t!("Start {start}   ·   End {end}", start = money_text(start_bal), end = money_text(end_bal)), 12.0, 450.0, p.sub));
                    });
                });
                ui.add_space(head_mb);
                let t = Table::new(ui, cols, row_h, l.compact());
                if t.header(ui, 34.0, &mut sort) {
                    page = 0;
                }
                let fs = t.font();
                if lines.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(rt(if sel.is_none() { t!("No movements this month.") } else { t!("No movements in this account this month.") }, 13.0, 450.0, p.sub));
                    });
                    ui.add_space(40.0);
                    return;
                }
                for ln in lines.iter().skip(page * per_page).take(per_page) {
                    let open = t.clickable_row(ui, (ln.tx_id, ln.transfer_id), false, &t!("Open {name}", name = ln.description), |i, ui| match cols[i].title {
                        "Date" => {
                            cell_text(ui, format_date(ln.date), fs, 420.0, p.text);
                        }
                        "Description" => {
                            cell_text(ui, ln.description.as_str(), fs, 630.0, p.ink);
                        }
                        "Account" => {
                            cell_text(ui, ln.account.as_str(), fs, 420.0, p.text);
                        }
                        "Type" => {
                            cell_text(ui, ln.kind, fs, 450.0, (ln.color)(&p));
                        }
                        "Amount" => match ln.moved {
                            Some(v) => {
                                cell_text(ui, format_money(v), fs, 650.0, p.sub).on_hover_text(t!("It only changed accounts: the total is the same"));
                            }
                            None => {
                                cell_text(ui, signed_money_text(ln.value), fs, 650.0, if ln.value >= 0 { p.good } else { p.bad });
                            }
                        },
                        "Balance after" => {
                            cell_text(ui, money_text(ln.balance), fs, 420.0, p.text);
                        }
                        _ => {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if icon_button(ui, Icon::Trash2, &t!("Delete {name}", name = ln.description), true).clicked() {
                                del = ln.transfer_id.map(Confirm::DeleteTransfer).or(ln.tx_id.map(Confirm::DeleteTx));
                            }
                            if let Some(id) = ln.tx_id {
                                if icon_button(ui, Icon::Pencil, &t!("Edit {name}", name = ln.description), false).clicked() {
                                    edit_tx = Some(id);
                                }
                            }
                        }
                    });
                    if open {
                        (edit_tx, view_mov) = (ln.tx_id, ln.transfer_id);
                    }
                }
                ui.add_space(8.0);
                let total = lines.len();
                pager(ui, &mut page, pages, |ui| {
                    ui.label(rt(tn!(total, "{n} movement", "{n} movements"), 12.0, 450.0, p.sub));
                });
            });
        self.ledger_page = page;
        self.statement_sorting = sort;
        if let Some(c) = del {
            self.open(Dialog::Confirm(c));
        }
        if let Some(id) = view_mov {
            self.open(Dialog::ViewMov(id));
        }
        if let Some(id) = edit_tx {
            self.open_entry(id);
        }
    }

    fn fund_pad(&self) -> f32 {
        let l = self.lay;
        if l.short() {
            15.0
        } else if l.compact() {
            16.0
        } else {
            l.vw(1.7).clamp(20.0, 32.0)
        }
    }

    fn all_funds_card(&mut self, ui: &mut Ui, rect: Rect, today: NaiveDate) {
        let l = self.lay;
        hero_card(ui, rect, false);
        let backdrop = ui.interact(rect, ui.scope_id().with("total_card"), Sense::click());
        self.convert_menu(ui, &backdrop, Source::Everything);
        let backdrop = backdrop.on_hover_cursor(CursorIcon::PointingHand);
        backdrop.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("See the full statement")));
        if self.all_accounts || backdrop.hovered() {
            let edge = if self.all_accounts { egui::Stroke::new(2.5, PURE_WHITE) } else { egui::Stroke::new(1.0, HERO_SUB) };
            ui.painter().rect_stroke(rect, egui::CornerRadius::same(16), edge, egui::StrokeKind::Inside);
        }
        if backdrop.clicked() {
            self.open_statement(None);
        }
        let inner = rect.shrink(self.fund_pad());
        let arrow = Rect::from_center_size(pos2(inner.right() - 6.0, inner.top() + 16.0), Vec2::splat(16.0));
        paint_icon(ui, Icon::ChevronRight, arrow, PURE_WHITE);
        text_at(ui, pos2(arrow.left() - 3.0, arrow.center().y), egui::Align2::RIGHT_CENTER, if rect.width() < 300.0 { t!("Statement") } else { t!("Full statement") }, 13.0, 560.0, PURE_WHITE);
        let total: i64 = self.data.accounts.iter().map(|a| self.data.account_balance(a.id, today)).sum();
        let mut c = top_down(ui, inner);
        c.horizontal(|ui| {
            ui.set_height(32.0);
            icon(ui, Icon::Wallet, 21.0, PURE_WHITE);
            ui.label(rt(t!("Total money"), 16.0, 600.0, PURE_WHITE));
        });
        c.add_space(if l.short() { 9.0 } else { 18.0 });
        let size = l.vw(2.7).clamp(28.0, 44.0);
        c.label(big(money_text(total), size, PURE_WHITE).extra_letter_spacing(-1.3));
        c.add_space(6.0);
        let n = self.data.accounts.len();
        c.label(rt(tn!(n, "Today's balance · {n} account", "Today's balance · {n} accounts"), 13.0, 420.0, HERO_SUB));

        let bh = if l.short() { 33.0 } else { 38.0 };
        let ar = Rect::from_min_max(pos2(inner.left(), inner.bottom() - bh), inner.max);
        let mut a = child(ui, ar, Layout::left_to_right(Align::Center));
        a.spacing_mut().item_spacing.x = 10.0;
        let icons = !l.compact();
        if ActionButton::new(Btn::White, t!("New account")).icon(Icon::Plus).show_icon(icons).h(bh).pad(14.0).show(&mut a).clicked() {
            self.open(Dialog::NewAccount(AcctForm { name: String::new(), kind: AccountKind::Bank, initial: String::new(), error: None }));
        }
        if ActionButton::new(Btn::Glass, t!("Manage")).h(bh).pad(14.0).show(&mut a).clicked() {
            self.open(Dialog::Manage);
        }
    }

    fn fund_card(&mut self, ui: &mut Ui, rect: Rect, id: u64, today: NaiveDate) {
        let p = pal(ui);
        let l = self.lay;
        let Some(acc) = self.data.account(Some(id)).cloned() else { return };
        let bal = self.data.account_balance(id, today);
        let chosen = !self.all_accounts && self.sel_account == Some(id);
        let resp = ui.interact(rect, ui.scope_id().with(("account_card", id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let stroke = if chosen {
            egui::Stroke::new(2.0, p.brand)
        } else if resp.hovered() {
            egui::Stroke::new(1.0, p.brand)
        } else {
            egui::Stroke::new(1.0, p.line)
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("See the statement of {account}", account = acc.name)));
        card_bg(ui, rect, p.card, stroke);
        self.convert_menu(ui, &resp, Source::BillLine(id));
        if resp.clicked() {
            self.open_statement(Some(id));
        }
        let inner = rect.shrink(self.fund_pad());
        let mut c = top_down(ui, inner);
        let mut fix = false;
        c.horizontal(|ui| {
            ui.set_height(32.0);
            ui.spacing_mut().item_spacing.x = 14.0;
            let i = if acc.kind == AccountKind::Cash { Icon::Banknote } else { Icon::Landmark };
            tile(ui, i, TileKind::Brand, 32.0);
            let name = ui
                .add(egui::Label::new(rt(acc.name.as_str(), 17.0, 620.0, p.ink)).truncate().sense(Sense::click()))
                .on_hover_text(t!("See the statement of {account}", account = acc.name))
                .on_hover_cursor(CursorIcon::PointingHand);
            if name.clicked() {
                self.open_statement(Some(id));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                fix = icon_button(ui, Icon::Pencil, &t!("Fix the balance of {account}", account = acc.name), false).clicked();
            });
        });
        c.add_space(if l.short() { 9.0 } else { 18.0 });
        let size = l.vw(2.7).clamp(28.0, 44.0);
        c.label(big(money_text(bal), size, if bal < 0 { p.bad } else { p.ink }).extra_letter_spacing(-1.3));
        c.add_space(6.0);
        let sub = if self.month != Self::current_month() {
            t!("End of {month}: {amount}", month = month_in_text(self.month.1), amount = money_text(self.data.account_balance(id, last_day(self.month))))
        } else {
            acc.kind.label().to_string()
        };
        c.label(rt(sub, 13.0, 420.0, p.sub));

        let bh = if l.short() { 33.0 } else { 38.0 };
        let ar = Rect::from_min_max(pos2(inner.left(), inner.bottom() - bh), inner.max);
        let thirds = split_cols(ar, &[1.0, 1.0, 1.0], 7.0);
        let icons = !l.compact();
        let font = if l.compact() { 12.0 } else { 13.0 };
        let mut clicked = None;
        for (i, (style, icon, label)) in [
            (Btn::Inc, Icon::Plus, t!("Income")),
            (Btn::Out, Icon::Plus, t!("Expense")),
            (Btn::Transfer, Icon::ArrowLeftRight, t!("Move")),
        ]
        .into_iter()
        .enumerate()
        {
            let mut u = child(ui, thirds[i], Layout::left_to_right(Align::Center));
            if ActionButton::new(style, label).icon(icon).show_icon(icons).font(font).h(bh).w(thirds[i].width()).show(&mut u).clicked() {
                clicked = Some(i);
            }
        }
        if clicked.is_some() || fix {
            self.open_statement(Some(id));
        }
        match clicked {
            Some(0) => self.new_entry(Kind::Income, Some(id)),
            Some(1) => self.new_entry(Kind::Expense, Some(id)),
            _ if fix => self.open(Dialog::Mov(MovForm::new(&self.data, MovMode::Adjust, Some(id)))),
            Some(_) => self.open(Dialog::Mov(MovForm::new(&self.data, MovMode::Transfer, Some(id)))),
            None => {}
        }
    }

    /// Movements of the month in one account, or in all of them (None), from newest to
    /// oldest, with the balance after each one.
    pub(super) fn statement(&self, acc: Option<u64>) -> Vec<Line> {
        let name = |id: Option<u64>| self.data.account_name(id);
        let mut all = Vec::new();
        for t in self.data.transactions.iter().filter(|t| acc.is_none() || t.account_id == acc) {
            // an unpaid bill did not touch the money
            let Some(date) = t.when() else { continue };
            all.push(Line {
                date,
                order: t.id,
                description: t.description.clone(),
                account: name(t.account_id),
                kind: t.kind.label(),
                color: if t.kind == Kind::Income { |p| p.good } else { |p| p.bad },
                value: t.signed(),
                moved: None,
                balance: 0,
                tx_id: Some(t.id),
                transfer_id: None,
            });
        }
        for t in self.data.transfers.iter().filter(|t| acc.is_none() || t.from == acc || t.to == acc) {
            let between = t.from.is_some() && t.to.is_some();
            let description = match acc {
                Some(_) if between && t.from == acc => t!("{name} (to {account})", name = t.name(), account = name(t.to)),
                Some(_) if between => t!("{name} (from {account})", name = t.name(), account = name(t.from)),
                _ => t.name(),
            };
            let value = match acc {
                Some(id) => t.effect_on(id),
                None if between => 0,
                None if t.to.is_some() => t.amount_cents,
                None => -t.amount_cents,
            };
            all.push(Line {
                date: t.date,
                order: t.id,
                description,
                account: if between { format!("{} → {}", name(t.from), name(t.to)) } else { name(t.to.or(t.from)) },
                kind: if between { t.kind_label() } else { t!("Adjustment") },
                color: if between { |p| p.brand } else { |p| p.warn },
                value,
                moved: (acc.is_none() && between).then_some(t.amount_cents),
                balance: 0,
                tx_id: None,
                transfer_id: Some(t.id),
            });
        }
        all.sort_by(|a, b| a.date.cmp(&b.date).then(a.order.cmp(&b.order)));
        let mut bal = 0;
        for l in all.iter_mut() {
            bal += l.value;
            l.balance = bal;
        }
        let mut v: Vec<Line> = all.into_iter().filter(|l| (l.date.year(), l.date.month()) == self.month).collect();
        v.reverse();
        v
    }
}
