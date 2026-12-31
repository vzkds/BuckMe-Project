//! Bills: every month with bills and the bills of the selected month.

use super::home::{bill_count, card_button, month_heading};
use super::*;

impl FinApp {
    pub(super) fn bills(&mut self, ui: &mut Ui) {
        let row = take_row(ui, self.view_h);
        let cols = split_cols(row, &[1.0, 2.1], self.lay.gap());
        let before = self.month;
        self.month_list(ui, cols[0]);
        if self.month != before {
            // Only the bills change; their card and the list stay in place.
            let dir = if self.month > before { 1.0 } else { -1.0 };
            self.transition.start(vec2(0.0, dir), cols[1].shrink(4.0));
        }
        self.bills_of_the_month(ui, cols[1]);
    }

    fn month_list(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        let mut months: Vec<YearMonth> = self.data.transactions.iter().filter(|t| t.is_bill).map(|t| t.ym()).collect();
        months.extend([Self::current_month(), self.month]);
        months.sort();
        months.dedup();
        let mut c = child(ui, rect, Layout::top_down(Align::Min));
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("months").auto_shrink([false; 2]).show(&mut c, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for ym in months {
                let f = self.data.bills_in(ym);
                let r = take_row(ui, 66.0);
                let r = Rect::from_min_max(r.min, pos2(r.right() - 6.0, r.bottom()));
                let sel = ym == self.month;
                let resp = card_button(ui, r, ("bill_month", ym), t!("Bills of {month}", month = month_label_in_text(ym)));
                if sel {
                    card_bg(ui, r, p.tint, egui::Stroke::new(1.0, p.sub));
                }
                if resp.clicked() {
                    open = Some(ym);
                }
                // opens the list already at the selected month
                if sel && self.focus_month {
                    resp.scroll_to_me(Some(Align::Center));
                    self.focus_month = false;
                }
                let x = r.left() + 18.0;
                month_heading(ui, pos2(x, r.center().y - 20.0), ym, 15.0);
                text_at(ui, pos2(x, r.center().y + 3.0), egui::Align2::LEFT_TOP, bill_count(f.installments), 12.0, 480.0, p.sub);
                let (t, color) = if f.installments > 0 && f.open_count == 0 { (t!("Paid").to_string(), p.good) } else { (money_text(f.missing()), p.ink) };
                text_at(ui, pos2(r.right() - 16.0, r.center().y), egui::Align2::RIGHT_CENTER, t, 14.5, 640.0, color);
                ui.add_space(8.0);
            }
        });
        if let Some(ym) = open {
            self.month = ym;
        }
    }

    fn bills_of_the_month(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        card(ui, rect);
        let inner = rect.shrink2(vec2(24.0, 20.0));
        let f = self.data.bills_in(self.month);
        let mut c = top_down(ui, inner);

        let head = take_row(&mut c, 36.0);
        text_at(&c, pos2(head.left(), head.center().y), egui::Align2::LEFT_CENTER, month_label(self.month), 19.0, 650.0, p.ink);
        let mut b = child(&mut c, head, Layout::right_to_left(Align::Center));
        b.spacing_mut().item_spacing.x = 8.0;
        let new_bill = ActionButton::new(Btn::Primary, t!("Bill to pay")).icon(Icon::Plus).show(&mut b).clicked();
        let all_rows = f.open_count > 1 && ActionButton::new(Btn::Default, t!("Pay all")).icon(Icon::Check).show(&mut b).clicked();
        c.add_space(12.0);
        let r = take_row(&mut c, 42.0);
        for (r, (label, v, color)) in split_cols(r, &[1.0, 1.0, 1.0], 12.0).into_iter().zip([
            (t!("To pay"), f.missing(), p.ink),
            (t!("Already paid"), f.paid, p.good),
            (t!("Full amount"), f.total, p.ink),
        ]) {
            let a = text_at(&c, r.min, egui::Align2::LEFT_TOP, label, 12.0, 500.0, p.sub);
            text_at(&c, pos2(r.left(), a.bottom() + 2.0), egui::Align2::LEFT_TOP, money_text(v), 18.0, 650.0, color);
        }
        c.add_space(14.0);

        let today = Local::now().date_naive();
        let mut accounts: Vec<&Transaction> = self.data.transactions.iter().filter(|t| t.is_bill && t.ym() == self.month).collect();
        accounts.sort_by_key(|t| (t.paid_on.is_some(), t.date, t.id));
        let mut pay = None;
        let mut undo = None;
        let mut open = None;
        if accounts.is_empty() {
            c.add_space(40.0);
            c.vertical_centered(|ui| ui.label(rt(t!("No bills this month."), 13.5, 450.0, p.sub)));
        }
        egui::ScrollArea::vertical().id_salt(("accounts", self.month)).auto_shrink([false; 2]).show(&mut c, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for t in accounts {
                let r = take_row(ui, 54.0);
                let r = Rect::from_min_max(r.min, pos2(r.right() - 8.0, r.bottom()));
                let resp = row_as_button(ui, r, t.id, &t!("Open {name}", name = t.description));
                if resp.hovered() || resp.has_focus() {
                    ui.painter().rect_filled(r, egui::CornerRadius::ZERO, p.soft);
                }
                if resp.clicked() {
                    open = Some(Dialog::Tx(TxForm::edit(t)));
                }
                hline(ui, r.top(), r.left(), r.right());
                let mut d = child(ui, r, Layout::right_to_left(Align::Center));
                d.spacing_mut().item_spacing.x = 2.0;
                if icon_button(&mut d, Icon::Trash2, &t!("Delete {name}", name = t.description), true).clicked() {
                    open = Some(Dialog::Confirm(Confirm::DeleteTx(t.id)));
                }
                if icon_button(&mut d, Icon::Pencil, &t!("Edit {name}", name = t.description), false).clicked() {
                    open = Some(Dialog::Tx(TxForm::edit(t)));
                }
                d.add_space(6.0);
                if t.to_pay() {
                    if ActionButton::new(Btn::Inc, t!("Pay")).w(84.0).h(32.0).show(&mut d).clicked() {
                        pay = Some(t.id);
                    }
                } else if ActionButton::new(Btn::Default, t!("Undo")).w(84.0).h(32.0).show(&mut d).on_hover_text(t!("Marks it as unpaid again")).clicked() {
                    undo = Some(t.id);
                }
                d.add_space(10.0);
                let amount = d.add(egui::Label::new(rt(money_text(t.amount_cents), 14.5, 640.0, if t.to_pay() { p.ink } else { p.sub })).selectable(false)).rect;

                let middle = Rect::from_min_max(pos2(r.left(), r.top() + 9.0), pos2(amount.left() - 14.0, r.bottom()));
                let mut m = top_down(ui, middle);
                m.spacing_mut().item_spacing.y = 1.0;
                let (when, color) = match t.paid_on {
                    Some(d) => (t!("Paid on {date}", date = format_date(d)), p.good),
                    None if t.date < today => (t!("Was due on {date}", date = format_date(t.date)), p.warn),
                    None if t.date == today => (t!("Due today").into(), p.warn),
                    None => (t!("Due on {date}", date = format_date(t.date)), p.sub),
                };
                m.add(egui::Label::new(rt(t.description.as_str(), 13.5, 580.0, p.ink)).truncate().selectable(false));
                m.add(egui::Label::new(rt(format!("{when} · {}", self.data.category_name(t.category_id)), 12.0, 460.0, color)).truncate().selectable(false));
            }
        });
        if new_bill {
            self.new_bill();
        }
        if all_rows {
            let ids = self.data.transactions.iter().filter(|t| t.to_pay() && t.ym() == self.month).map(|t| t.id).collect();
            open = Some(Dialog::Pay(PayForm::new(&self.data, ids)));
        }
        if let Some(id) = pay {
            open = Some(Dialog::Pay(PayForm::new(&self.data, vec![id])));
        }
        if let Some(id) = undo {
            if let Some(t) = self.data.transactions.iter_mut().find(|t| t.id == id) {
                t.paid_on = None;
                let name = t.description.clone();
                self.set_status(t!("{name} is unpaid again.", name = name), false);
                self.dirty = true;
            }
        }
        if let Some(d) = open {
            self.open(d);
        }
    }
}
