//! Transactions: balance, income and expenses of the month, CSV, search, filters and paginated table.

use super::*;
use crate::model::{payment_name, without_accents};

const COLS: [Col; 7] = [
    col_n(key!("Date"), 149.0),
    col(key!("Description"), 250.0),
    col(key!("Category"), 210.0),
    col(key!("Account"), 129.0),
    col(key!("Payment"), 131.0),
    col_n(key!("Amount"), 138.0),
    col_r(key!("Actions"), 93.0),
];

/// Metric card (Transactions and Categories). Returns the index of the clicked action.
pub(super) struct Metric<'a> {
    pub hero: bool,
    pub icon: Icon,
    pub tile: TileKind,
    pub label: &'a str,
    pub value: i64,
    pub hint: String,
    pub hint_bad: bool,
    pub actions: &'a [(Btn, Icon, &'a str)],
}

impl FinApp {
    pub(super) fn metric_row_h(&self) -> f32 {
        let l = self.lay;
        if l.tiny() {
            180.0
        } else {
            l.vh(28.0).clamp(210.0, 280.0)
        }
    }

    pub(super) fn metric_card(&self, ui: &mut Ui, rect: Rect, m: Metric) -> Option<usize> {
        let p = pal(ui);
        let l = self.lay;
        if m.hero {
            hero_card(ui, rect, false);
        } else {
            card(ui, rect);
        }
        let pad = if l.tiny() {
            vec2(18.0, 14.0)
        } else if l.w < 1160.0 {
            vec2(17.0, 17.0)
        } else {
            Vec2::splat(l.vw(1.8).clamp(18.0, 30.0))
        };
        let inner = rect.shrink2(pad);
        let mut c = top_down(ui, inner);
        let fg = if m.hero { PURE_WHITE } else { p.ink };
        let font = if l.w < 1160.0 { 14.0 } else { 15.0 };
        c.horizontal(|ui| {
            ui.set_height(32.0);
            ui.spacing_mut().item_spacing.x = 11.0;
            if m.hero {
                icon(ui, m.icon, 21.0, PURE_WHITE);
            } else {
                tile(ui, m.icon, m.tile, 32.0);
            }
            ui.label(rt(m.label, font, 580.0, fg));
        });
        c.add_space(if l.tiny() { 7.0 } else { 14.0 });
        let size = if l.tiny() { 29.0 } else { l.vw(2.75).clamp(28.0, 46.0) };
        let vc = if m.hero {
            PURE_WHITE
        } else if m.value < 0 {
            p.bad
        } else {
            p.ink
        };
        c.label(big(money_text(m.value), size, vc).extra_letter_spacing(-1.4));
        c.add_space(if l.tiny() { 3.0 } else { 5.0 });
        let hc = if m.hero {
            HERO_HINT
        } else if m.hint_bad {
            p.bad
        } else {
            p.sub
        };
        c.label(rt(m.hint, if l.w < 1160.0 { 12.0 } else { 13.0 }, 420.0, hc));

        let bh = if l.short() { 33.0 } else { 38.0 };
        let ar = Rect::from_min_max(pos2(inner.left(), inner.bottom() - bh), inner.max);
        let mut a = child(ui, ar, Layout::left_to_right(Align::Center));
        a.spacing_mut().item_spacing.x = 8.0;
        let small = l.w < 1160.0;
        let mut clicked = None;
        for (i, (style, ic, label)) in m.actions.iter().enumerate() {
            let b = ActionButton::new(*style, label)
                .icon(*ic)
                .show_icon(!small)
                .h(bh)
                .font(if small { 12.0 } else { 13.0 })
                .pad(if small { 8.0 } else { 12.0 });
            if b.show(&mut a).clicked() {
                clicked = Some(i);
            }
        }
        clicked
    }

    pub(super) fn records_frame(&self, ui: &Ui) -> Frame {
        let p = pal(ui);
        let l = self.lay;
        let m = if l.tiny() {
            Margin { left: 20, right: 20, top: 12, bottom: 8 }
        } else if l.w < 1160.0 {
            Margin { left: 12, right: 12, top: 14, bottom: 10 }
        } else {
            Margin { left: 20, right: 20, top: 18, bottom: 12 }
        };
        Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(m)
    }

    /// How many rows fit in the table without scrolling the screen.
    pub(super) fn rows_that_fit(&self, used: f32, row_h: f32) -> usize {
        let l = self.lay;
        let frame = if l.tiny() { 20.0 } else { 30.0 };
        let tools = 39.0 + if l.tiny() { 10.0 } else { 16.0 };
        let free = self.view_h - used - frame - tools - 35.0 - 9.0 - 32.0 - 4.0;
        ((free / row_h).floor() as usize).max(3)
    }

    pub(super) fn transactions_page(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let l = self.lay;
        let top0 = ui.cursor().top();
        let ym = self.month;
        let (inc, exp) = self.data.month_totals(ym);
        let count = |k: Kind| self.data.transactions.iter().filter(|t| t.ym() == ym && t.kind == k).count();
        let (n_inc, n_exp) = (count(Kind::Income), count(Kind::Expense));
        let plural = |n: usize| tn!(n, "{n} transaction", "{n} transactions");

        // ---------------------------------------------------------- cards
        let row = take_row(ui, self.metric_row_h());
        let cols = split_cols(row, &[1.0, 1.0, 1.0], l.gap());
        let a0 = self.metric_card(
            ui,
            cols[0],
            Metric {
                hero: true,
                icon: Icon::Scale,
                tile: TileKind::Hero,
                label: t!("Balance of the month"),
                value: inc - exp,
                hint: t!("{transactions} in {month}", transactions = plural(n_inc + n_exp), month = month_in_text(ym.1)),
                hint_bad: false,
                actions: &[(Btn::White, Icon::Download, t!("Export CSV")), (Btn::Glass, Icon::Upload, t!("Import CSV"))],
            },
        );
        let a1 = self.metric_card(
            ui,
            cols[1],
            Metric {
                hero: false,
                icon: Icon::ArrowDownLeft,
                tile: TileKind::Good,
                label: t!("Money in"),
                value: inc,
                hint: plural(n_inc),
                hint_bad: false,
                actions: &[(Btn::Inc, Icon::Plus, t!("Income"))],
            },
        );
        let a2 = self.metric_card(
            ui,
            cols[2],
            Metric {
                hero: false,
                icon: Icon::ArrowUpRight,
                tile: TileKind::Bad,
                label: t!("Money out"),
                value: exp,
                hint: plural(n_exp),
                hint_bad: false,
                actions: &[(Btn::Out, Icon::Plus, t!("Expense"))],
            },
        );
        match a0 {
            Some(0) => self.export_csv(),
            Some(_) => self.import_csv(),
            None => {}
        }
        if a1.is_some() {
            self.new_entry(Kind::Income, None);
        }
        if a2.is_some() {
            self.new_entry(Kind::Expense, None);
        }
        ui.add_space(l.gap());

        // ---------------------------------------------------------- table
        let q = without_accents(self.search.trim());
        let mut rows: Vec<&Transaction> = self
            .data
            .transactions
            .iter()
            .filter(|t| self.all_months || t.ym() == ym)
            .filter(|t| self.filter_kind.is_none_or(|k| t.kind == k))
            .filter(|t| self.filter_cat.is_none_or(|c| t.category_id == c))
            .filter(|t| self.filter_account.is_none() || t.account_id == self.filter_account)
            .filter(|t| {
                q.is_empty()
                    || without_accents(&t.description).contains(&q)
                    || without_accents(&t.notes).contains(&q)
                    || without_accents(&self.data.category_name(t.category_id)).contains(&q)
            })
            .collect();
        rows.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
        self.tx_sorting.apply(&mut rows, |i, t, column| match column {
            "Date" => SortKey::Number(-(i as i64)),
            "Description" => SortKey::text(&t.description),
            "Category" => SortKey::text(&self.data.category_name(t.category_id)),
            "Account" => SortKey::text(&self.data.account_name(t.account_id)),
            "Payment" => SortKey::text(payment_name(&t.payment)),
            "Amount" => SortKey::Number(t.signed()),
            _ => SortKey::Nothing,
        });
        let filtered = self.filter_kind.is_some()
            || !self.search.trim().is_empty()
            || self.filter_cat.is_some()
            || self.filter_account.is_some()
            || self.all_months;
        let advanced = self.filter_cat.is_some() || self.filter_account.is_some() || self.all_months;

        let row_h = if l.tiny() { 39.0 } else { 47.0 };
        let used = ui.cursor().top() - top0;
        let per_page = self.rows_that_fit(used, row_h);
        let pages = rows.len().div_ceil(per_page).max(1);
        self.tx_page = self.tx_page.min(pages - 1);
        let editing = match &self.dialog {
            Some(Dialog::Tx(f)) => f.editing,
            _ => None,
        };

        let mut page = self.tx_page;
        let mut sort = self.tx_sorting;
        let mut kind_click = None;
        let mut open_filters = false;
        let mut clear = false;
        let mut edit = None;
        let mut del = None;
        let mut search = std::mem::take(&mut self.search);
        let search_before = search.clone();
        self.records_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // tools
            let tr = take_row(ui, 39.0);
            let mut left = child(ui, tr, Layout::left_to_right(Align::Center));
            let sel = match self.filter_kind {
                None => 0,
                Some(Kind::Income) => 1,
                Some(Kind::Expense) => 2,
            };
            kind_click = segment(&mut left, &[t!("All"), t!("Money in"), t!("Money out")], sel, SegStyle::Brand, None, l.w < 1160.0);
            let mut right = child(ui, tr, Layout::right_to_left(Align::Center));
            right.spacing_mut().item_spacing.x = if l.w < 1160.0 { 7.0 } else { 12.0 };
            let label = &if advanced { format!("{} •", t!("Filters")) } else { t!("Filters").to_string() };
            if ActionButton::new(Btn::Default, label).icon(Icon::SlidersHorizontal).show(&mut right).clicked() {
                open_filters = true;
            }
            search_box(&mut right, &mut search, t!("Search transactions"), l.vw(19.0).clamp(188.0, 340.0));
            ui.add_space(if l.tiny() { 10.0 } else { 16.0 });

            let t = Table::new(ui, &COLS, row_h, l.w < 1160.0);
            let fs = t.font();
            if t.header(ui, 35.0, &mut sort) {
                page = 0;
            }
            if rows.is_empty() {
                ui.add_space(50.0);
                ui.vertical_centered(|ui| {
                    ui.label(rt(t!("No transactions found."), 13.0, 450.0, p.sub));
                    if filtered && ActionButton::new(Btn::Link, t!("Clear filters")).show(ui).clicked() {
                        clear = true;
                    }
                });
                ui.add_space(50.0);
                return;
            }
            for tx in rows.iter().skip(page * per_page).take(per_page) {
                let open = t.clickable_row(ui, tx.id, editing == Some(tx.id), &t!("Open {name}", name = tx.description), |i, ui| match i {
                    0 => {
                        cell_text(ui, format_date(tx.date), fs, 420.0, p.text);
                    }
                    1 => {
                        let name = if tx.to_pay() { format!("{} · {}", tx.description, t!("unpaid")) } else { tx.description.clone() };
                        let r = cell_text(ui, name, fs, 630.0, p.ink);
                        if !tx.notes.is_empty() {
                            r.on_hover_text(tx.notes.as_str());
                        }
                    }
                    2 => {
                        dot(ui, color32(self.data.category_color(tx.category_id)));
                        cell_text(ui, self.data.category_name(tx.category_id), fs, 420.0, p.text);
                    }
                    3 => {
                        dot(ui, color32(self.data.account_color(tx.account_id)));
                        cell_text(ui, self.data.account_name(tx.account_id), fs, 420.0, p.text);
                    }
                    4 => {
                        let pg = if tx.payment.is_empty() { "—" } else { payment_name(&tx.payment) };
                        cell_text(ui, pg, fs, 420.0, p.text);
                    }
                    5 => {
                        let c = if tx.kind == Kind::Income { p.good } else { p.bad };
                        cell_text(ui, signed_money_text(tx.signed()), fs, 650.0, c);
                    }
                    _ => {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if icon_button(ui, Icon::Trash2, &t!("Delete {name}", name = tx.description), true).clicked() {
                            del = Some(tx.id);
                        }
                        if icon_button(ui, Icon::Pencil, &t!("Edit {name}", name = tx.description), false).clicked() {
                            edit = Some(tx.id);
                        }
                    }
                });
                if open {
                    edit = Some(tx.id);
                }
            }
            ui.add_space(9.0);
            let total = rows.len();
            let balance: i64 = rows.iter().map(|t| t.signed()).sum();
            pager(ui, &mut page, pages, |ui| {
                let mut s = plural(total);
                if filtered {
                    s.push_str(&format!(" · {} {}", t!("Balance"), money_text(balance)));
                }
                ui.label(rt(s, 12.0, 450.0, p.sub));
                if filtered && ActionButton::new(Btn::Link, t!("Clear filters")).show(ui).clicked() {
                    clear = true;
                }
            });
        });
        if search != search_before {
            page = 0;
        }
        self.search = search;
        self.tx_page = page;
        self.tx_sorting = sort;
        if let Some(i) = kind_click {
            self.filter_kind = match i {
                1 => Some(Kind::Income),
                2 => Some(Kind::Expense),
                _ => None,
            };
            self.tx_page = 0;
        }
        if clear {
            self.clear_filters();
        }
        if open_filters {
            let f = FilterForm { cat: self.filter_cat, acc: self.filter_account, all: self.all_months };
            self.open(Dialog::Filters(f));
        }
        if let Some(id) = edit {
            self.open_entry(id);
        }
        if let Some(id) = del {
            self.open(Dialog::Confirm(Confirm::DeleteTx(id)));
        }
    }
}
