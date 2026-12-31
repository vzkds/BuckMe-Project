//! Dashboard: how much can still be spent, the month in sentences, limits, charts and top expenses.

use super::*;
use super::summary::{Batch, Summary, Tone};
use crate::charts::{self, Slice};
use crate::model::{payment_name, Status};
use std::collections::HashMap;

/// Color of each status: text and ring (or bar).
pub(super) fn colors(p: &Pal, s: Status) -> (Color32, Color32) {
    match s {
        Status::Exceeded => (p.bad, p.red),
        Status::Safe => (p.warn, p.yellow),
        Status::CanSpend => (p.good, p.green),
    }
}

impl FinApp {
    pub(super) fn dashboard(&mut self, ui: &mut Ui) {
        let l = self.lay;
        let top0 = ui.cursor().top();
        let r = Summary::from(&self.data, self.month, Local::now().date_naive());

        let g = if l.short() { 10.0 } else { l.vh(1.75).clamp(10.0, 18.0) };
        let top_h = if l.short() { l.vh(37.0).clamp(232.0, 274.0) } else { l.vh(36.0).clamp(232.0, 390.0) };
        let tabs_h = if l.short() { 34.0 } else { l.vh(5.0).clamp(34.0, 48.0) };

        let row = take_row(ui, top_h);
        let cols = split_cols(row, &[1.2, 1.0], if l.w < 1140.0 { 12.0 } else { 20.0 });
        self.i_can_spend(ui, cols[0], &r);
        self.month_phrases(ui, cols[1], &r);

        ui.add_space(g);
        let font = if l.w < 1140.0 { 13.0 } else { 14.0 };
        if let Some(i) = underline_tabs(ui, &[t!("Limits"), t!("Charts"), t!("Biggest expenses")], self.dashboard_tab, tabs_h, font) {
            if i != self.dashboard_tab {
                let dir = if i > self.dashboard_tab { 1.0 } else { -1.0 };
                self.transition.start(vec2(dir, 0.0), Rect::everything_below(ui.cursor().top()));
            }
            self.dashboard_tab = i;
        }
        ui.add_space(g);

        let h = (self.view_h - (ui.cursor().top() - top0)).max(236.0);
        let exp = r.spent + r.missing;
        match self.dashboard_tab {
            0 => self.limits_card(ui, h, &r),
            1 => {
                let row = take_row(ui, h);
                let cols = split_cols(row, &[1.0, 1.0], l.gap());
                self.where_card(ui, cols[0], exp);
                self.bars_card(ui, cols[1]);
            }
            _ => self.biggest_card(ui, exp),
        }
    }

    // ------------------------------------------------------------------ how much can I spend

    fn i_can_spend(&mut self, ui: &mut Ui, rect: Rect, r: &Summary) {
        let l = self.lay;
        hero_card(ui, rect, false);
        let pad = if l.short() { vec2(22.0, 16.0) } else { vec2(l.vw(2.3).clamp(22.0, 44.0), l.vh(3.0).clamp(18.0, 36.0)) };
        let i = rect.shrink2(pad);
        let top = Rect::from_min_size(i.min, vec2(i.width(), 22.0));
        let mut c = child(ui, top, Layout::left_to_right(Align::Center));
        c.spacing_mut().item_spacing.x = 8.0;
        icon(&mut c, Icon::Wallet, 20.0, HERO_TEXT);
        c.label(rt(r.title(), 15.0, 560.0, HERO_TEXT));

        // below, where the number comes from
        let mut numbers = vec![(t!("Received"), r.received), (t!("Spent"), r.spent), (t!("To pay"), r.missing)];
        if l.w >= 1140.0 {
            numbers.push((t!("I have today"), r.i_have));
        }
        let mut x = i.left();
        let step = i.width() / numbers.len() as f32;
        for (name, v) in numbers {
            let b = text_at(ui, pos2(x, i.bottom()), egui::Align2::LEFT_BOTTOM, money_text(v), if l.w < 1140.0 { 15.0 } else { 17.0 }, 650.0, PURE_WHITE);
            text_at(ui, pos2(x, b.top() - 2.0), egui::Align2::LEFT_BOTTOM, name, 12.0, 520.0, HERO_TEXT);
            x += step;
        }

        // the big number in the middle of the remaining space
        let size = if l.short() { 46.0 } else { l.vw(4.3).min(l.vh(6.8)).clamp(44.0, 76.0) };
        let mut j = egui::text::LayoutJob::default();
        j.append(&money_text(r.amount()), 0.0, text_format(size, 720.0, PURE_WHITE, -size * 0.03));
        let amount = ui.painter().layout_job(j);
        let banknote = galley(ui, r.explanation(), if l.w < 1140.0 { 13.0 } else { 14.5 }, 540.0, HERO_TEXT);
        let block_height = amount.size().y + banknote.size().y + 2.0;
        let middle = (top.bottom() + i.bottom() - 40.0) / 2.0;
        let y = middle - block_height / 2.0;
        let y2 = y + amount.size().y + 2.0;
        ui.painter().galley(pos2(i.left(), y), amount, PURE_WHITE);
        ui.painter().galley(pos2(i.left(), y2), banknote, HERO_TEXT);
    }

    // ------------------------------------------------------------------ the month in sentences

    fn month_phrases(&mut self, ui: &mut Ui, rect: Rect, r: &Summary) {
        let p = pal(ui);
        let l = self.lay;
        card(ui, rect);
        let i = rect.shrink2(if l.short() { vec2(14.0, 14.0) } else { vec2(18.0, 18.0) });
        text_at(ui, pos2(i.left() + 8.0, i.top()), egui::Align2::LEFT_TOP, t!("{month} in short", month = month_name(self.month.1)), 15.0, 600.0, p.ink);

        let area = Rect::from_min_max(pos2(i.left(), i.top() + 28.0), i.max);
        let phrases = r.phrases();
        let n = ((area.height() / 44.0).floor() as usize).clamp(1, 4).min(phrases.len());
        let h = (area.height() / n as f32).min(60.0);
        let mut batch = None;
        for (k, f) in phrases.iter().take(n).enumerate() {
            let row = Rect::from_min_size(pos2(area.left(), area.top() + h * k as f32), vec2(area.width(), h));
            let resp = ui.interact(row, ui.scope_id().with(("phrase", k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}. {}", f.title, f.banknote)));
            if resp.hovered() {
                ui.painter().rect_filled(row.shrink2(vec2(0.0, 1.0)), egui::CornerRadius::same(10), p.soft);
            }
            let (icon, backdrop, color) = match f.tone_name {
                Tone::Fine => (Icon::Check, p.positive, p.good),
                Tone::Safe => (Icon::Scale, p.soft, p.warn),
                Tone::Bad => (Icon::ArrowUpRight, p.negative, p.bad),
                Tone::Neutral => (Icon::ChartPie, p.tint, p.brand),
            };
            let q = Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), Vec2::splat(30.0));
            ui.painter().rect_filled(q, egui::CornerRadius::same(10), backdrop);
            paint_icon(ui, icon, q.shrink(7.0), color);
            let x = q.right() + 12.0;
            let pt = ui.painter().with_clip_rect(Rect::from_min_max(pos2(x, row.top()), pos2(row.right() - 6.0, row.bottom())));
            let width = row.right() - 6.0 - x;
            let a = galley_within(ui, &f.title, 14.0, 620.0, p.ink, width);
            let b = galley_within(ui, &f.banknote, 12.0, 450.0, p.sub, width);
            if a.elided || b.elided {
                resp.clone().on_hover_text(format!("{}. {}", f.title, f.banknote));
            }
            let y = row.center().y - (a.size().y + b.size().y + 1.0) / 2.0;
            let y2 = y + a.size().y + 1.0;
            pt.galley(pos2(x, y), a, p.ink);
            pt.galley(pos2(x, y2), b, p.sub);
            if resp.clicked() {
                batch = Some(f.batch);
            }
        }

        match batch {
            Some(Batch::Bills) => {
                // the month of the oldest overdue bill
                let today = Local::now().date_naive();
                let month = self.data.transactions.iter().filter(|t| t.to_pay() && t.date < today).map(|t| t.ym()).min();
                self.go_to_bills(month.unwrap_or(self.month));
            }
            Some(Batch::CategoryName(id)) => self.go_to_transactions(Some(Kind::Expense), Some(id)),
            Some(Batch::Transactions) => self.go_to_transactions(None, None),
            Some(Batch::OwnLimits) => self.open_limits(),
            None => {}
        }
    }

    // ------------------------------------------------------------------ limits

    /// When the tab opens, the circles fill from zero: 0 to 1.
    fn filling_since(&self, ui: &Ui) -> f32 {
        if !transition::animate(ui.ctx()) {
            return 1.0;
        }
        let id = egui::Id::unique("rings");
        let (frame, now) = (ui.ctx().cumulative_frame_nr(), ui.input(|i| i.time));
        // (last frame they were seen, when they started, month)
        let before: Option<(u64, f64, YearMonth)> = ui.data(|d| d.get_temp(id));
        let start = before.filter(|a| a.0 + 1 >= frame && a.2 == self.month).map_or(now, |a| a.1);
        ui.data_mut(|d| d.insert_temp(id, (frame, start, self.month)));
        let k = ((now - start) / 0.8).clamp(0.0, 1.0) as f32;
        if k < 1.0 {
            ui.ctx().request_repaint();
        }
        transition::ease_out(k)
    }

    /// One circle per category: it fills with what was spent, and shows what is left in the middle.
    fn limits_card(&mut self, ui: &mut Ui, h: f32, r: &Summary) {
        let p = pal(ui);
        let l = self.lay;
        let pad = if l.short() { vec2(20.0, 14.0) } else { vec2(26.0, 20.0) };
        let with_limit: i64 = r.limits.iter().map(|l| l.spent).sum();
        let outside = r.spent + r.missing - with_limit;
        let footer = if outside > 0 && !r.limits.is_empty() { 26.0 } else { 0.0 };

        // How many fit side by side, and the rows with similar counts.
        const NAMES: f32 = 48.0;
        let n = r.limits.len().max(1);
        let wide = ui.available_width() - pad.x * 2.0;
        let lines = n.div_ceil(((wide / 132.0) as usize).max(1));
        let split_columns = n.div_ceil(lines);
        let min = if l.short() { 150.0 } else { 172.0 };
        let fixed = pad.y * 2.0 + 38.0 + footer;
        let rect = take_row(ui, h.max(fixed + lines as f32 * min));
        card(ui, rect);
        let i = rect.shrink2(pad);
        let head = Rect::from_min_size(i.min, vec2(i.width(), 28.0));
        text_at(ui, head.left_center(), egui::Align2::LEFT_CENTER, if r.month < r.current { t!("How each limit ended") } else { t!("How much I can spend on each thing") }, 17.0, 640.0, p.ink);
        let mut b = child(ui, head, Layout::right_to_left(Align::Center));
        let mut adjust = !r.limits.is_empty() && ActionButton::new(Btn::Link, t!("Adjust limits")).icon(Icon::SlidersHorizontal).show(&mut b).clicked();

        if r.limits.is_empty() {
            let c = pos2(i.center().x, (head.bottom() + i.bottom()) / 2.0);
            text_at(ui, pos2(c.x, c.y - 26.0), egui::Align2::CENTER_BOTTOM, t!("Choose how much you want to spend per month in each category."), 14.0, 520.0, p.text);
            text_at(ui, pos2(c.x, c.y - 4.0), egui::Align2::CENTER_BOTTOM, t!("What is left in one month goes to the next."), 13.0, 450.0, p.sub);
            let mut b = child(ui, Rect::from_center_size(pos2(c.x, c.y + 30.0), vec2(170.0, 38.0)), Layout::left_to_right(Align::Center));
            adjust |= ActionButton::new(Btn::Primary, t!("Set limits")).icon(Icon::Plus).w(170.0).h(38.0).show(&mut b).clicked();
        }

        let mut goto = None;
        let grade = Rect::from_min_max(pos2(i.left(), head.bottom() + 10.0), pos2(i.right(), i.bottom() - footer));
        let q = vec2((grade.width() / split_columns as f32).min(230.0), grade.height() / lines as f32);
        let radius = ((q.y - NAMES - 14.0) / 2.0).min(q.x / 2.0 - 18.0).clamp(40.0, 72.0);
        let thick = (radius * 0.17).clamp(8.0, 13.0);
        let filling = self.filling_since(ui);
        for (k, lim) in r.limits.iter().enumerate() {
            let (row, column) = (k / split_columns, k % split_columns);
            let in_this = (n - row * split_columns).min(split_columns);
            let x = grade.center().x + (column as f32 - in_this as f32 / 2.0) * q.x;
            let q = Rect::from_min_size(pos2(x, grade.top() + q.y * row as f32), q);
            let left_over = lim.left_over();
            let (color, full) = colors(&p, lim.status());
            let state = match lim.status() {
                Status::Exceeded => t!("over the limit"),
                Status::Safe if left_over == 0 => t!("all used"),
                _ if r.month < r.current => t!("left over"),
                Status::Safe => t!("almost out"),
                Status::CanSpend => t!("can spend"),
            };
            let resp = ui.interact(q, ui.scope_id().with(("limit", lim.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {state} {}", lim.name, format_money(left_over.abs()))));
            if resp.hovered() {
                ui.painter().rect_filled(q.shrink(2.0), egui::CornerRadius::same(14), p.soft);
            }

            let top = radius * 2.0 + NAMES;
            let c = pos2(q.center().x, q.top() + (q.height() - top) / 2.0 + radius);
            let track = if resp.hovered() { p.line } else { p.soft };
            charts::gauge(ui, c, radius, thick, lim.fraction() * filling, track, full);

            // the value shrinks until it fits inside the ring
            let inside = (radius - thick) * 2.0 - 12.0;
            let mut size = radius * 0.36;
            let mut v = galley(ui, whole_money_text(left_over.abs()), size, 680.0, p.ink);
            if v.size().x > inside {
                size *= inside / v.size().x;
                v = galley(ui, whole_money_text(left_over.abs()), size, 680.0, p.ink);
            }
            let e = galley(ui, state, (radius * 0.2).clamp(9.5, 12.0), 600.0, color);
            let y = c.y - (v.size().y + e.size().y) / 2.0;
            let y2 = y + v.size().y;
            ui.painter().galley(pos2(c.x - v.size().x / 2.0, y), v, p.ink);
            ui.painter().galley(pos2(c.x - e.size().x / 2.0, y2), e, color);

            // below, the name and how much was used
            let mut name = galley(ui, lim.name.as_str(), 14.0, 620.0, p.ink);
            let fits = q.width() - 27.0;
            if name.size().x > fits {
                name = galley(ui, lim.name.as_str(), (14.0 * fits / name.size().x).max(11.5), 620.0, p.ink);
            }
            let w = name.size().x + 15.0;
            let y = c.y + radius + 12.0;
            let x = (c.x - w / 2.0).max(q.left() + 6.0);
            ui.painter().circle_filled(pos2(x + 4.0, y + name.size().y / 2.0), 4.0, color32(lim.color));
            ui.painter().with_clip_rect(q.shrink2(vec2(4.0, 0.0))).galley(pos2(x + 15.0, y), name, p.ink);
            let spent = t!("{value} of {total}", value = whole_money_text(lim.spent), total = whole_money_text(lim.total()));
            text_at(ui, pos2(c.x, y + 19.0), egui::Align2::CENTER_TOP, spent, 12.0, 460.0, p.sub);

            if resp.clicked() {
                goto = Some(lim.id);
            }
            resp.on_hover_ui(|ui| {
                ui.label(rt(t!("Spent {value} of {total}", value = format_money(lim.spent), total = format_money(lim.total())), 13.0, 600.0, p.ink));
                if lim.leftover != 0 {
                    let amount = format_money(lim.leftover.abs());
                    let (t, c) = if lim.leftover > 0 { (t!("{amount} left over from before", amount = amount), p.good) } else { (t!("{amount} overspent before", amount = amount), p.bad) };
                    ui.label(rt(t!("Monthly limit: {amount}", amount = format_money(lim.monthly)), 12.0, 450.0, p.sub));
                    ui.label(rt(t, 12.0, 560.0, c));
                }
            });
        }
        if footer > 0.0 {
            let t = t!("{amount} went to categories without a limit this month.", amount = format_money(outside));
            text_at(ui, i.left_bottom(), egui::Align2::LEFT_BOTTOM, t, 12.0, 450.0, p.sub);
        }
        if adjust {
            self.open_limits();
        }
        if let Some(id) = goto {
            self.go_to_transactions(Some(Kind::Expense), Some(Some(id)));
        }
    }

    // ------------------------------------------------------------------ charts

    fn chart_inner(&self, rect: Rect) -> Rect {
        let l = self.lay;
        let py = if l.short() { 12.0 } else { l.vh(2.4).clamp(14.0, 28.0) };
        let px = l.vw(1.65).clamp(14.0, 32.0);
        rect.shrink2(vec2(px, py))
    }

    fn chart_head(&self, ui: &mut Ui, inner: Rect, title: &str, right: impl FnOnce(&mut Ui)) {
        let p = pal(ui);
        let hr = Rect::from_min_size(inner.min, vec2(inner.width(), 26.0));
        let mut h = child(ui, hr, Layout::left_to_right(Align::Center));
        h.label(rt(title, 17.0, 630.0, p.ink).extra_letter_spacing(-0.38));
        let mut r = child(ui, hr, Layout::right_to_left(Align::Center));
        right(&mut r);
    }

    fn where_card(&mut self, ui: &mut Ui, rect: Rect, exp: i64) {
        let p = pal(ui);
        let l = self.lay;
        card(ui, rect);
        let inner = self.chart_inner(rect);
        let mut view = false;
        self.chart_head(ui, inner, t!("Where the money went"), |ui| {
            view = ActionButton::new(Btn::Link, t!("See expenses")).icon(Icon::ChevronRight).show(ui).clicked();
        });
        if view {
            self.go_to_transactions(Some(Kind::Expense), None);
        }
        let body = Rect::from_min_max(pos2(inner.left(), inner.top() + 36.0), inner.max);
        if exp == 0 {
            text_at(ui, body.center(), egui::Align2::CENTER_CENTER, t!("No expenses this month."), 13.0, 450.0, p.sub);
            return;
        }
        let by_cat = self.data.expenses_by_category(self.month);
        let slices: Vec<Slice> = by_cat
            .iter()
            .map(|(id, v)| Slice { label: self.data.category_name(*id), value: *v, color: color32(self.data.category_color(*id)) })
            .collect();
        let ring = (body.width() * if l.w < 1140.0 { 0.36 } else { 0.42 }).min(300.0).min(body.height());
        let ring_rect = Rect::from_center_size(pos2(body.left() + ring / 2.0, body.center().y), Vec2::splat(ring));
        let center_size = if l.w < 1140.0 { 13.0 } else { 19.0 };
        let mut goto = charts::donut(ui, ring_rect, &slices, center_size).map(|i| by_cat[i].0);

        // legend: up to 6 categories
        let lx = ring_rect.right() + body.width() * if l.w < 1140.0 { 0.03 } else { 0.05 };
        let legend = Rect::from_min_max(pos2(lx, body.top()), body.max);
        let n = slices.len().min(6);
        let item_h = (legend.height() / n.max(1) as f32).min(46.0);
        let top = legend.center().y - item_h * n as f32 / 2.0;
        let fs = if l.w < 1140.0 { 11.0 } else { 12.0 };
        for (i, s) in slices.iter().take(6).enumerate() {
            let r = Rect::from_min_size(pos2(legend.left(), top + item_h * i as f32), vec2(legend.width(), item_h));
            let resp = ui
                .interact(r, ui.scope_id().with(("legend", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(t!("See the transactions of this category"));
            if resp.hovered() {
                ui.painter().rect_filled(r.shrink2(vec2(0.0, 2.0)), egui::CornerRadius::same(8), p.soft);
            }
            let cy = r.center().y;
            ui.painter().circle_filled(pos2(r.left() + 3.0 + 4.5, cy), 4.5, s.color);
            let pct_r = text_at(ui, pos2(r.right() - 3.0, cy), egui::Align2::RIGHT_CENTER, charts::pct(s.value, exp), fs, 450.0, p.sub);
            let val_r = text_at(ui, pos2(pct_r.left() - (34.0 - pct_r.width()).max(6.0) - 8.0, cy), egui::Align2::RIGHT_CENTER, format_money(s.value), fs, 650.0, p.ink);
            let name_w = (val_r.left() - 10.0 - (r.left() + 19.0)).max(10.0);
            let g = galley(ui, s.label.as_str(), fs, 450.0, p.text);
            let clip = Rect::from_min_size(pos2(r.left() + 19.0, r.top()), vec2(name_w, r.height()));
            ui.painter().with_clip_rect(clip).galley(pos2(clip.left(), cy - g.size().y / 2.0), g, p.text);
            if resp.clicked() {
                goto = Some(by_cat[i].0);
            }
        }
        if let Some(cat) = goto {
            self.go_to_transactions(Some(Kind::Expense), Some(cat));
        }
    }

    fn bars_card(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        let l = self.lay;
        card(ui, rect);
        let inner = self.chart_inner(rect);
        self.chart_head(ui, inner, t!("Money in × money out"), |ui| {
            ui.label(rt(t!("Last 6 months"), 12.0, 450.0, p.sub));
        });
        let history: Vec<(String, i64, i64)> = (0..6)
            .rev()
            .map(|i| {
                let m = add_months(self.month, -i);
                let (a, b) = self.data.month_totals(m);
                (month_short(m.1).to_string(), a, b)
            })
            .collect();
        let plot_top = inner.top() + 26.0 + if l.short() { 18.0 } else { l.vh(3.3).clamp(17.0, 40.0) };
        let legend_h = 18.0;
        let below = if l.short() { 31.0 } else { l.vh(4.6).clamp(30.0, 54.0) };
        let plot = Rect::from_min_max(pos2(inner.left(), plot_top), pos2(inner.right(), inner.bottom() - legend_h - below));
        charts::monthly_bars(ui, plot, &history, if l.w < 1140.0 { 60.0 } else { 65.0 });

        let lr = Rect::from_min_max(pos2(inner.left(), inner.bottom() - legend_h), inner.max);
        let fs = if l.w < 1140.0 { 11.0 } else { 12.0 };
        let mut a = child(ui, lr, Layout::left_to_right(Align::Center));
        a.spacing_mut().item_spacing.x = 6.0;
        dot(&mut a, p.green);
        a.label(rt(t!("Money in"), fs, 450.0, p.sub));
        a.add_space(6.0);
        dot(&mut a, p.red);
        a.label(rt(t!("Money out"), fs, 450.0, p.sub));
        let (ti, te) = history.iter().fold((0, 0), |acc, h| (acc.0 + h.1, acc.1 + h.2));
        let mut b = child(ui, lr, Layout::right_to_left(Align::Center));
        b.spacing_mut().item_spacing.x = 8.0;
        b.label(rt(signed_money_text(ti - te), fs, 650.0, if ti >= te { p.good } else { p.bad }));
        b.label(rt(t!("Balance of the 6 months"), fs, 450.0, p.sub));
    }

    // ------------------------------------------------------------------ top expenses

    fn wide_frame(&self, ui: &Ui) -> Frame {
        let p = pal(ui);
        let pad = if self.lay.compact() { Margin::symmetric(16, 16) } else { Margin::symmetric(30, 24) };
        Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(pad)
    }

    fn wide_head(ui: &mut Ui, title: &str, link: &str) -> bool {
        let p = pal(ui);
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            ui.label(rt(title, 17.0, 630.0, p.ink).extra_letter_spacing(-0.38));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clicked = ActionButton::new(Btn::Link, link).icon(Icon::ChevronRight).show(ui).clicked();
            });
        });
        clicked
    }

    fn biggest_card(&mut self, ui: &mut Ui, exp: i64) {
        let p = pal(ui);
        let ym = self.month;
        let mut month_tx: Vec<&Transaction> =
            self.data.transactions.iter().filter(|t| t.ym() == ym && t.kind == Kind::Expense).collect();
        month_tx.sort_by(|a, b| b.amount_cents.cmp(&a.amount_cents));
        let rows: Vec<(u64, String, [u8; 3], String, i64)> = month_tx
            .iter()
            .take(5)
            .map(|t| (t.id, t.description.clone(), self.data.category_color(t.category_id), format_date(t.date), t.amount_cents))
            .collect();
        // numbers of the month
        let today = Local::now().date_naive();
        let days = if ym == (today.year(), today.month()) { today.day() } else { days_in_month(ym) };
        let mut per_day: HashMap<NaiveDate, i64> = HashMap::new();
        let mut per_pay: HashMap<String, i64> = HashMap::new();
        for t in &month_tx {
            *per_day.entry(t.date).or_default() += t.amount_cents;
            *per_pay.entry(t.payment.clone()).or_default() += t.amount_cents;
        }
        let n_tx = month_tx.len();
        drop(month_tx);
        let mut all = false;
        let mut open = None;
        self.wide_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            all = Self::wide_head(ui, t!("Biggest expenses of the month"), t!("See all"));
            ui.add_space(12.0);
            if rows.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| ui.label(rt(t!("No expenses this month."), 14.0, 450.0, p.sub)));
                ui.add_space(30.0);
            }
            for (id, desc, color, date, v) in &rows {
                let r = take_row(ui, 42.0);
                let resp = row_as_button(ui, r, id, &t!("Open {name}", name = desc));
                if resp.hovered() || resp.has_focus() {
                    ui.painter().rect_filled(r, egui::CornerRadius::ZERO, p.soft);
                }
                if resp.clicked() {
                    open = Some(*id);
                }
                hline(ui, r.bottom() - 0.5, r.left(), r.right());
                let mut c = child(ui, r, Layout::left_to_right(Align::Center));
                c.spacing_mut().item_spacing.x = 8.0;
                dot(&mut c, color32(*color));
                cell_text(&mut c, desc.as_str(), 14.0, 630.0, p.ink);
                let mut rr = child(ui, r, Layout::right_to_left(Align::Center));
                rr.spacing_mut().item_spacing.x = 16.0;
                rr.add(egui::Label::new(rt(format_money(*v), 14.0, 650.0, p.ink)).selectable(false));
                rr.add(egui::Label::new(rt(date.as_str(), 12.0, 450.0, p.sub)).selectable(false));
            }
        });
        if all {
            self.go_to_transactions(Some(Kind::Expense), None);
        }
        if let Some(id) = open {
            self.open_entry(id);
        }
        if n_tx == 0 {
            return;
        }
        let best_day = per_day.iter().max_by_key(|x| *x.1).map(|(d, _)| format_date(*d)).unwrap_or_default();
        let best_pay = per_pay
            .iter()
            .filter(|x| !x.0.is_empty())
            .max_by_key(|x| *x.1)
            .map(|(p, _)| payment_name(p).to_string())
            .unwrap_or_else(|| "—".into());
        let stats = [
            (t!("Average per day"), format_money(exp / days.max(1) as i64)),
            (t!("Day of highest spending"), best_day),
            (t!("Most used payment"), best_pay),
            (t!("Number of expenses"), n_tx.to_string()),
        ];
        ui.add_space(self.lay.gap());
        let r = take_row(ui, 78.0);
        card(ui, r);
        let cols = split_cols(r.shrink2(vec2(20.0, 16.0)), &[1.0, 1.0, 1.0, 1.0], 16.0);
        for (c, (label, value)) in cols.iter().zip(stats) {
            let mut u = top_down(ui, *c);
            u.label(rt(label, 12.0, 450.0, p.sub));
            u.add_space(6.0);
            u.label(rt(value, 16.0, 650.0, p.ink));
        }
    }
}
