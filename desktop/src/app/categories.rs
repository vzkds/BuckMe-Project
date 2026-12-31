//! Categories and limits: total limit, how much was used, what is left
//! and the category table with usage bars.

use super::transactions::Metric;
use super::dashboard::colors;
use super::*;
use crate::model::{without_accents, Limit};
use std::collections::HashMap;

const COLS_EXPENSE: [Col; 6] = [
    col(key!("Category"), 196.0),
    col_n(key!("Spent in the month"), 170.0),
    col_n(key!("Monthly limit"), 171.0),
    col_n(key!("Limit used"), 250.0),
    col(key!("Status"), 190.0),
    col_r(key!("Actions"), 93.0),
];

const COLS_INCOME: [Col; 4] = [
    col(key!("Category"), 330.0),
    col_n(key!("Received in the month"), 300.0),
    col_n(key!("Transactions"), 300.0),
    col_r(key!("Actions"), 93.0),
];

/// Bar with how much of the limit was used.
fn bar(ui: &Ui, r: Rect, l: &Limit) {
    let p = pal(ui);
    let radius = egui::CornerRadius::same((r.height() / 2.0) as u8);
    ui.painter().rect_filled(r, radius, p.soft);
    if l.fraction() > 0.0 {
        let w = (r.width() * l.fraction()).max(r.height());
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, r.height())), radius, colors(&p, l.status()).1);
    }
}

impl FinApp {
    pub(super) fn categories_page(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let l = self.lay;
        let top0 = ui.cursor().top();
        let ym = self.month;

        let mut spent: HashMap<Option<u64>, i64> = HashMap::new();
        let mut received: HashMap<Option<u64>, i64> = HashMap::new();
        let mut counts: HashMap<Option<u64>, usize> = HashMap::new();
        for t in self.data.transactions.iter().filter(|t| t.ym() == ym) {
            *counts.entry(t.category_id).or_default() += 1;
            match t.kind {
                Kind::Expense => *spent.entry(t.category_id).or_default() += t.amount_cents,
                Kind::Income => *received.entry(t.category_id).or_default() += t.amount_cents,
            }
        }
        let spent_of = |id: u64| spent.get(&Some(id)).copied().unwrap_or(0);

        // ---------------------------------------------------------- cards
        let limited: HashMap<u64, Limit> = self.data.limits(ym).into_iter().map(|l| (l.id, l)).collect();
        let limit: i64 = limited.values().map(|l| l.total()).sum();
        let leftover: i64 = limited.values().map(|l| l.leftover).sum();
        let used: i64 = limited.values().map(|l| l.spent).sum();
        let left = limit - used;
        let over = limited.values().filter(|l| l.left_over() < 0).count();
        let ratio = if limit > 0 { (used as f64 / limit as f64 * 100.0).round() as i64 } else { 0 };
        let n_lim = limited.len();

        let row = take_row(ui, self.metric_row_h());
        let cols = split_cols(row, &[1.0, 1.0, 1.0], l.gap());
        let a0 = self.metric_card(
            ui,
            cols[0],
            Metric {
                hero: true,
                icon: Icon::ChartPie,
                tile: TileKind::Hero,
                label: t!("Limit of the month"),
                value: limit,
                hint: match leftover {
                    0 => tn!(n_lim, "{n} category with a limit", "{n} categories with a limit"),
                    s if s > 0 => t!("With {amount} left over from before", amount = format_money(s)),
                    s => t!("Without {amount} overspent before", amount = format_money(-s)),
                },
                hint_bad: false,
                actions: &[(Btn::White, Icon::SlidersHorizontal, t!("Adjust limits"))],
            },
        );
        let a1 = self.metric_card(
            ui,
            cols[1],
            Metric {
                hero: false,
                icon: Icon::ArrowUpRight,
                tile: TileKind::Brand,
                label: t!("Total used"),
                value: used,
                hint: t!("{percent}% of the month limit", percent = ratio),
                hint_bad: false,
                actions: &[(Btn::Transfer, Icon::ArrowLeftRight, t!("See all expenses"))],
            },
        );
        let over_actions = [(Btn::Out, Icon::ChartPie, t!("See what went over"))];
        let ok_actions = [(Btn::Inc, Icon::ChartPie, t!("See limits"))];
        let a2 = self.metric_card(
            ui,
            cols[2],
            Metric {
                hero: false,
                icon: Icon::Wallet,
                tile: if left < 0 { TileKind::Bad } else { TileKind::Good },
                label: if left < 0 { t!("Over the limit") } else { t!("I can still spend") },
                value: left.abs(),
                hint: match over {
                    0 => t!("No limit was passed").into(),
                    n => tn!(n, "{n} category over the limit", "{n} categories over the limit"),
                },
                hint_bad: over > 0,
                actions: if over > 0 { &over_actions } else { &ok_actions },
            },
        );
        if a0.is_some() {
            self.open_limits();
        }
        if a1.is_some() {
            self.go_to_transactions(Some(Kind::Expense), None);
            return;
        }
        if a2.is_some() {
            self.cat_tab = if over > 0 { 3 } else { 0 };
            self.cat_page = 0;
        }
        ui.add_space(l.gap());

        // ---------------------------------------------------------- table
        let q = without_accents(self.cat_search.trim());
        let tab = self.cat_tab;
        let mut list: Vec<(u64, String, [u8; 3], i64, Kind)> = self
            .data
            .categories
            .iter()
            .filter(|c| q.is_empty() || without_accents(&c.name).contains(&q))
            .filter(|c| match tab {
                0 => c.kind == Kind::Expense && c.budget_cents > 0,
                1 => c.kind == Kind::Expense,
                2 => c.kind == Kind::Income,
                _ => limited.get(&c.id).is_some_and(|l| l.left_over() < 0),
            })
            .map(|c| (c.id, c.name.clone(), c.color, c.budget_cents, c.kind))
            .collect();
        self.cat_sorting.apply(&mut list, |_, (id, name, ..), column| {
            let of_limit = |f: fn(&Limit) -> i64| limited.get(id).map_or(SortKey::Nothing, |l| SortKey::Number(f(l)));
            match column {
                "Category" => SortKey::text(name),
                "Spent in the month" => SortKey::Number(spent_of(*id)),
                "Received in the month" => SortKey::Number(received.get(&Some(*id)).copied().unwrap_or(0)),
                "Transactions" => SortKey::Number(counts.get(&Some(*id)).copied().unwrap_or(0) as i64),
                "Monthly limit" => of_limit(|l| l.total()),
                "Limit used" => of_limit(|l| l.percent()),
                // from worst to best: the most exceeded, the ones near the end, the ones with room
                "Status" => of_limit(|l| l.status() as i64 * 1_000_000_000_000 + l.left_over()),
                _ => SortKey::Nothing,
            }
        });

        let row_h = if l.tiny() { 39.0 } else { 47.0 };
        let used_h = ui.cursor().top() - top0;
        let per_page = self.rows_that_fit(used_h, row_h);
        let pages = list.len().div_ceil(per_page).max(1);
        self.cat_page = self.cat_page.min(pages - 1);

        let mut page = self.cat_page;
        let mut sort = self.cat_sorting;
        let mut tab_click = None;
        let mut tabs = 0.0;
        let mut goto = None;
        let mut edit: Option<(u64, bool)> = None;
        let mut del = None;
        let mut clear = false;
        let mut search = std::mem::take(&mut self.cat_search);
        let search_before = search.clone();
        let small = l.w < 1160.0;
        self.records_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let tr = take_row(ui, 39.0);
            tabs = tr.bottom();
            let mut lft = child(ui, tr, Layout::left_to_right(Align::Center));
            tab_click = segment(&mut lft, &[t!("With a limit"), t!("Money out"), t!("Money in"), t!("Over the limit")], tab, SegStyle::Brand, None, small);
            let mut rgt = child(ui, tr, Layout::right_to_left(Align::Center));
            search_box(&mut rgt, &mut search, t!("Search categories"), l.vw(19.0).clamp(188.0, 340.0));
            ui.add_space(if l.tiny() { 10.0 } else { 16.0 });

            let cols: &[Col] = if tab == 2 { &COLS_INCOME } else { &COLS_EXPENSE };
            let t = Table::new(ui, cols, row_h, small);
            let fs = t.font();
            if t.header(ui, 35.0, &mut sort) {
                page = 0;
            }
            if list.is_empty() {
                ui.add_space(50.0);
                ui.vertical_centered(|ui| {
                    let msg = match tab {
                        0 if q.is_empty() => t!("No category has a limit. Use “Adjust limits” or the Money out tab."),
                        3 if q.is_empty() => t!("No category over the limit this month."),
                        _ => t!("No category found."),
                    };
                    ui.label(rt(msg, 13.0, 450.0, p.sub));
                    if !q.is_empty() && ActionButton::new(Btn::Link, t!("Clear search")).show(ui).clicked() {
                        clear = true;
                    }
                });
                ui.add_space(50.0);
                return;
            }
            for (id, name, color, lim, kind) in list.iter().skip(page * per_page).take(per_page) {
                let (id, lim, kind) = (*id, *lim, *kind);
                let n = if kind == Kind::Income { received.get(&Some(id)).copied().unwrap_or(0) } else { spent_of(id) };
                let own_limit = limited.get(&id);
                let last = cols.len() - 1;
                t.row(ui, id, false, |i, ui| {
                    if i == 0 {
                        ui.spacing_mut().item_spacing.x = 11.0;
                        dot(ui, color32(*color));
                        let r = ui
                            .add(egui::Label::new(rt(name.as_str(), fs, 590.0, p.ink)).truncate().sense(Sense::click()))
                            .on_hover_text(t!("See transactions"))
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if r.clicked() {
                            goto = Some((id, kind));
                        }
                    } else if i == last {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if icon_button(ui, Icon::Trash2, &t!("Delete {name}", name = name), true).clicked() {
                            del = Some(id);
                        }
                        if icon_button(ui, Icon::Pencil, &t!("Edit {name}", name = name), false).clicked() {
                            edit = Some((id, false));
                        }
                    } else if tab == 2 {
                        match i {
                            1 => {
                                cell_text(ui, format_money(n), fs, 650.0, p.ink);
                            }
                            _ => {
                                cell_text(ui, counts.get(&Some(id)).copied().unwrap_or(0).to_string(), fs, 450.0, p.text);
                            }
                        }
                    } else {
                        match i {
                            1 => {
                                cell_text(ui, format_money(n), fs, 650.0, if own_limit.is_some_and(|l| l.left_over() < 0) { p.bad } else { p.ink });
                            }
                            2 => {
                                let txt = if lim > 0 { format_money(lim) } else { format!("+ {}", t!("Set a limit")) };
                                if ActionButton::new(Btn::Link, &txt).font(fs).pad(0.0).show(ui).clicked() {
                                    edit = Some((id, true));
                                }
                                if let Some(l) = own_limit.filter(|l| l.leftover != 0) {
                                    let (color, tip) = if l.leftover > 0 { (p.good, t!("Left over from previous months")) } else { (p.bad, t!("Overspent in previous months")) };
                                    ui.add_space(if small { -4.0 } else { 6.0 });
                                    let t = signed_money_text(l.leftover);
                                    let t = if small { t.replacen(crate::exchange::main_currency().symbol(), "", 1).trim().replace("  ", " ") } else { t };
                                    ui.label(rt(t, fs - 1.0, 560.0, color)).on_hover_text(tip);
                                }
                            }
                            3 => {
                                if let Some(l) = own_limit {
                                    let w = ui.available_width();
                                    let pw = 37.0;
                                    let tw = (w - pw - 8.0).clamp(40.0, 230.0);
                                    let (r, _) = ui.allocate_exact_size(vec2(tw, 8.0), Sense::hover());
                                    bar(ui, r, l);
                                    let (pr, _) = ui.allocate_exact_size(vec2(pw, 16.0), Sense::hover());
                                    text_at(ui, pr.right_center(), egui::Align2::RIGHT_CENTER, format!("{}%", l.percent()), 12.0, 450.0, p.sub);
                                } else {
                                    cell_text(ui, "—", fs, 450.0, p.sub);
                                }
                            }
                            _ => {
                                let (txt, c) = match own_limit {
                                    None => (t!("No limit").to_string(), p.sub),
                                    Some(l) => {
                                        let t = match l.left_over() {
                                            0 => t!("All used").to_string(),
                                            v if v < 0 => t!("{amount} over", amount = format_money(-v)),
                                            v => t!("{amount} left", amount = format_money(v)),
                                        };
                                        (t, colors(&p, l.status()).0)
                                    }
                                };
                                cell_text(ui, txt, fs, 450.0, c);
                            }
                        }
                    }
                });
            }
            ui.add_space(9.0);
            let total = list.len();
            pager(ui, &mut page, pages, |ui| {
                ui.label(rt(tn!(total, "{n} category", "{n} categories"), 12.0, 450.0, p.sub));
            });
        });
        if search != search_before {
            page = 0;
        }
        self.cat_search = search;
        self.cat_page = page;
        self.cat_sorting = sort;
        if clear {
            self.cat_search.clear();
        }
        if let Some(i) = tab_click {
            if i != self.cat_tab {
                let dir = if i > self.cat_tab { 1.0 } else { -1.0 };
                self.transition.start(vec2(dir, 0.0), Rect::everything_below(tabs));
            }
            self.cat_tab = i;
            self.cat_page = 0;
        }
        if let Some((id, kind)) = goto {
            self.go_to_transactions(Some(kind), Some(Some(id)));
        }
        if let Some((id, focus_limit)) = edit {
            let mut f = CatForm::new(&self.data, Some(id), Kind::Expense);
            f.focus_limit = focus_limit;
            self.open(Dialog::Category(f));
        }
        if let Some(id) = del {
            self.open(Dialog::Confirm(Confirm::DeleteCat(id)));
        }
    }
}
