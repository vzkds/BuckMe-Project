//! Home page, like a bank app: the current month, the next ones and the total
//! still to be paid. Cash and bank balances are in the header.

use super::*;

pub(super) fn bill_count(n: usize) -> String {
    match n {
        0 => t!("No bills").into(),
        n => tn!(n, "{n} bill", "{n} bills"),
    }
}

/// "January" strong and "2027" faded, on the same line.
pub(super) fn month_heading(ui: &Ui, pos: egui::Pos2, ym: YearMonth, size: f32) {
    let p = pal(ui);
    let r = text_at(ui, pos, egui::Align2::LEFT_TOP, month_name(ym.1), size, 660.0, p.ink);
    let year = (size * 0.55).max(12.0);
    text_at(ui, pos2(r.right() + 8.0, r.bottom() - size * 0.12), egui::Align2::LEFT_BOTTOM, ym.0.to_string(), year, 600.0, p.sub);
}

/// Card that is clickable as a whole, with a name for screen readers.
pub(super) fn card_button(ui: &mut Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, name: String) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
    let p = pal(ui);
    card_bg(ui, rect, p.card, egui::Stroke::new(1.0, if resp.hovered() { p.sub } else { p.line }));
    resp
}

impl FinApp {
    /// Money in cash and in the bank, at the top right.
    pub(super) fn header_balances(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let today = Local::now().date_naive();
        ui.spacing_mut().item_spacing.x = 24.0;
        let bank = self.data.balance_by_kind(AccountKind::Bank, today);
        let cash_id = self.data.balance_by_kind(AccountKind::Cash, today);
        let everything = (bank.max(0) + cash_id.max(0)).max(1) as f32;
        let radius = if self.lay.short() { 19.0 } else { 22.0 };
        let mut open = false;
        // from right to left
        for (icon, color, label, v, source) in [(Icon::LogoB, PURPLE_B, t!("In the bank"), bank, Source::Bank), (Icon::WalletMark, WALLET_GREEN, t!("In cash"), cash_id, Source::CashHand)] {
            let amount = galley(ui, money_text(v), 17.0, 680.0, if v < 0 { p.bad } else { p.ink });
            let title = galley(ui, label, 12.0, 520.0, p.sub);
            let x = radius * 2.0 + 10.0;
            let (r, resp) = ui.allocate_exact_size(vec2(x + amount.size().x.max(title.size().x), radius * 2.0), Sense::click());
            let name = format!("{label}: {}", money_text(v));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
            let part = v.max(0) as f32 / everything;
            let resp = resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(t!("{percent}% of your money. Click to see the accounts, or right-click to convert.", percent = (part * 100.0).round()));
            ring(ui, pos2(r.left() + radius, r.center().y), radius, icon, color, part);
            let y = r.center().y - (title.size().y + amount.size().y) / 2.0;
            let y2 = y + title.size().y;
            ui.painter().galley(pos2(r.left() + x, y), title, p.sub);
            ui.painter().galley(pos2(r.left() + x, y2), amount, p.ink);
            open |= resp.clicked();
            self.convert_menu(ui, &resp, source);
        }
        if open {
            self.go(Tab::Accounts);
        }
    }

    pub(super) fn go_to_bills(&mut self, ym: YearMonth) {
        self.go(Tab::Bills);
        self.month = ym;
    }

    pub(super) fn home(&mut self, ui: &mut Ui) {
        let l = self.lay;
        let g = l.gap();
        let weights = [1.75, 1.0];
        let between = if l.short() { 14.0 } else { 22.0 };
        let top_h = (self.view_h * 0.5).clamp(258.0, 370.0);

        let row = take_row(ui, top_h);
        let cols = split_cols(row, &weights, g);
        let bh = if l.short() { 40.0 } else { 46.0 };
        let (card, buttons) = cols[0].split_top_bottom_at_y(cols[0].bottom() - bh - 12.0);
        self.this_month_card(ui, card);
        self.actions(ui, Rect::from_min_max(pos2(buttons.left(), buttons.bottom() - bh), buttons.max));
        self.your_money(ui, cols[1]);
        ui.add_space(between);

        let row = take_row(ui, (self.view_h - top_h - between).max(236.0));
        let cols = split_cols(row, &weights, g);
        self.next_months(ui, cols[0]);
        self.future_total(ui, cols[1]);
    }

    /// The purple card of the game: the month on the left and what is left to pay on the right.
    fn this_month_card(&mut self, ui: &mut Ui, rect: Rect) {
        let bottom = rect.height() < 235.0;
        let month = Self::current_month();
        let f = self.data.bills_in(month);
        let overdue_total = self.data.overdue(month);
        let name = t!("Open the bills of {month}", month = month_label_in_text(month));
        let resp = ui
            .interact(rect, ui.scope_id().with("this_month"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
        hero_card(ui, rect, true);

        let i = rect.shrink2(vec2(26.0, if bottom { 16.0 } else { 22.0 }));
        let r = text_at(ui, i.min, egui::Align2::LEFT_TOP, month_name(month.1), 20.0, 600.0, PURE_WHITE);
        let arrow = Rect::from_center_size(pos2(i.right() - 6.0, r.center().y), Vec2::splat(16.0));
        paint_icon(ui, Icon::ChevronRight, arrow, PURE_WHITE);
        text_at(ui, pos2(arrow.left() - 3.0, r.center().y), egui::Align2::RIGHT_CENTER, t!("See bills"), 13.0, 560.0, PURE_WHITE);

        // big value and what it means, against the right side
        let size = if bottom { 42.0 } else { 54.0 };
        let v = ui.painter().layout_job({
            let mut j = egui::text::LayoutJob::default();
            j.append(&money_text(f.missing()), 0.0, text_format(size, 720.0, PURE_WHITE, -size * 0.03));
            j
        });
        let y = i.top() + (i.height() - 40.0) * 0.5 - v.size().y * 0.5 + 4.0;
        let base = y + v.size().y;
        ui.painter().galley(pos2(i.right() - v.size().x, y), v, PURE_WHITE);
        let sub = match (f.installments, f.open_count) {
            (0, _) => t!("No bills"),
            (_, 0) => t!("All paid"),
            _ => t!("To pay"),
        };
        let e = pill(ui, pos2(i.right(), base + 2.0), egui::Align2::RIGHT_TOP, Some(Icon::Receipt), sub, PURE_WHITE);
        if overdue_total.open_count > 0 {
            let t = t!("+ {amount} overdue", amount = money_text(overdue_total.missing()));
            pill(ui, pos2(e.left() - 8.0, e.top()), egui::Align2::RIGHT_TOP, None, &t, egui::Color32::from_rgb(0xff, 0xd9, 0x7a));
        }

        let mut x = i.right();
        for (v, label) in [(money_text(f.total), t!("Total")), (money_text(f.paid), t!("Already paid")), (f.installments.to_string(), t!("Bills"))] {
            let a = text_at(ui, pos2(x, i.bottom()), egui::Align2::RIGHT_BOTTOM, v, 16.0, 660.0, PURE_WHITE);
            let b = text_at(ui, pos2(x, a.top() - 1.0), egui::Align2::RIGHT_BOTTOM, label, 12.0, 520.0, HERO_TEXT);
            x = a.left().min(b.left()) - 28.0;
        }
        if resp.clicked() {
            self.go_to_bills(month);
        }
    }

    fn actions(&mut self, ui: &mut Ui, rect: Rect) {
        for (i, (r, (style_of, text))) in split_cols(rect, &[1.0, 1.0], 10.0)
            .into_iter()
            .zip([
                (Btn::Inc, t!("Income")),
                (Btn::Out, t!("Expense")),
            ])
            .enumerate()
        {
            let mut c = child(ui, r, Layout::left_to_right(Align::Center));
            if ActionButton::new(style_of, text).icon(Icon::Plus).font(14.5).h(r.height()).w(r.width()).show(&mut c).clicked() {
                self.new_entry(if i == 0 { Kind::Income } else { Kind::Expense }, None);
            }
        }
    }

    /// The mascot, in the mood of how much money there is today.
    fn your_money(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        let total = self.data.balance_until(Local::now().date_naive());
        let mood = Mood::from(total, &self.data.goals);
        let resp = card_button(ui, rect, "your_money", format!("{}: {}. {}", t!("Your money"), money_text(total), mood.name()));
        let i = rect.shrink(14.0);
        let dashboard = Rect::from_min_max(i.min, pos2(i.right(), i.bottom() - 112.0));
        let backdrop = match (mood, self.dark) {
            (Mood::Rich, false) => egui::Color32::from_rgb(0xff, 0xef, 0xb8),
            (Mood::Rich, true) => egui::Color32::from_rgb(0x4a, 0x3c, 0x1c),
            _ => p.soft,
        };
        ui.painter().rect_filled(dashboard, egui::CornerRadius::same(10), backdrop);
        // room above and on the sides so it can move without being cut
        let area = Rect::from_min_max(dashboard.min + vec2(18.0, dashboard.height() * 0.09), dashboard.max - vec2(18.0, 8.0));
        mascot(ui, area, mood);

        let cx = i.center().x;
        let t = text_at(ui, pos2(cx, dashboard.bottom() + 8.0), egui::Align2::CENTER_TOP, money_text(total), 25.0, 700.0, if total < 0 { p.bad } else { p.brand });
        let bar = Rect::from_min_size(pos2(i.left(), t.bottom() + 6.0), vec2(i.width(), 5.0));
        ui.painter().rect_filled(bar, egui::CornerRadius::same(2), p.tint);
        let part = mood.next(&self.data.goals).map_or(1.0, |m| (total.max(0) as f32 / m as f32).min(1.0));
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * part, 5.0)), egui::CornerRadius::same(2), p.brand);
        let banknote = match mood.next(&self.data.goals) {
            Some(m) => t!("Your money · next mood at {amount}", amount = money_text(m)),
            None => t!("Your money").into(),
        };
        text_at(ui, pos2(cx, bar.bottom() + 5.0), egui::Align2::CENTER_TOP, banknote, 12.0, 500.0, p.sub);
        pill(ui, pos2(cx, i.bottom()), egui::Align2::CENTER_BOTTOM, Some(Icon::PiggyBank), mood.name(), p.brand);
        self.convert_menu(ui, &resp, Source::Everything);
        if resp.clicked() {
            self.go(Tab::Accounts);
        }
    }

    fn next_months(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), 26.0));
        text_at(ui, pos2(rect.left() + 2.0, head.center().y), egui::Align2::LEFT_CENTER, t!("Next months"), 17.0, 650.0, p.ink);
        let mut b = child(ui, head, Layout::right_to_left(Align::Center));
        let every = ActionButton::new(Btn::Link, t!("See all months")).icon(Icon::ChevronRight).font(13.0).show(&mut b).clicked();
        let top = head.bottom() + 10.0;
        let g = 10.0;
        // 3 to 6 months, depending on the window height
        let n = (((rect.bottom() - top + g) / (64.0 + g)).floor() as i32).clamp(3, 6);
        let h = ((rect.bottom() - top - (n - 1) as f32 * g) / n as f32).min(84.0);
        let mut open = None;
        for i in 0..n {
            let ym = add_months(Self::current_month(), i + 1);
            let f = self.data.bills_in(ym);
            let r = Rect::from_min_size(pos2(rect.left(), top + i as f32 * (h + g)), vec2(rect.width(), h));
            if card_button(ui, r, ("month", ym), t!("Open the bills of {month}", month = month_label_in_text(ym))).clicked() {
                open = Some(ym);
            }
            let x = r.left() + 22.0;
            month_heading(ui, pos2(x, r.center().y - 21.0), ym, 16.0);
            text_at(ui, pos2(x, r.center().y + 4.0), egui::Align2::LEFT_TOP, bill_count(f.installments), 12.5, 480.0, p.sub);
            let color = if f.installments == 0 { p.sub } else { p.ink };
            text_at(ui, pos2(r.right() - 22.0, r.center().y), egui::Align2::RIGHT_CENTER, money_text(f.missing()), 17.0, 650.0, color);
        }
        if let Some(ym) = open {
            self.go_to_bills(ym);
        } else if every {
            self.go_to_bills(Self::current_month());
        }
    }

    fn future_total(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        text_at(ui, pos2(rect.left() + 2.0, rect.top() + 13.0), egui::Align2::LEFT_CENTER, t!("Total of future bills"), 17.0, 650.0, p.ink);
        let r = Rect::from_min_max(pos2(rect.left(), rect.top() + 36.0), rect.max);
        card(ui, r);
        let f = self.data.committed();
        let has = self.data.balance_until(Local::now().date_naive());
        let last = self.data.transactions.iter().filter(|t| t.to_pay()).map(|t| t.ym()).max();
        let mut c = top_down(ui, r.shrink2(vec2(24.0, 20.0)));
        c.spacing_mut().interact_size.y = 16.0;
        c.label(big(money_text(f.missing()), if rect.width() < 300.0 { 27.0 } else { 34.0 }, p.ink));
        c.add_space(4.0);
        let sub = match last {
            Some(ym) => t!("{bills} until {month}", bills = bill_count(f.open_count), month = month_label_in_text(ym)),
            None => t!("Nothing to pay.").into(),
        };
        c.add(egui::Label::new(rt(sub, 13.0, 500.0, p.sub)).wrap());
        c.add_space(14.0);
        let y = c.cursor().top();
        hline(&c, y, r.left() + 24.0, r.right() - 24.0);
        c.add_space(14.0);
        for (label, v) in [(t!("You have today"), has), (t!("After paying it all"), has - f.missing())] {
            c.horizontal(|ui| {
                ui.label(rt(label, 13.0, 500.0, p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(rt(money_text(v), 14.0, 640.0, if v < 0 { p.bad } else { p.ink }));
                });
            });
            c.add_space(8.0);
        }
    }
}
