//! Exchange: today's money in other currencies, the converter and the right-click menu.

use super::*;
use crate::exchange::{how_long_ago, currency, main_currency, Currency, CURRENCIES};
use crate::util::parse_decimal;
use egui::{Align2, CornerRadius, Popup, Stroke};

/// Which money is being converted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Everything,
    Bank,
    CashHand,
    BillLine(u64),
}

/// What is selected on the Exchange page.
pub struct Choices {
    pub source: Source,
    pub currency: &'static str,
    amount: String,
    from: &'static str,
    to: &'static str,
}

impl Choices {
    /// Currency in which the money is shown converted.
    pub fn choose(&mut self, code: &str) {
        if let Some(m) = currency(code) {
            self.currency = m.code;
        }
    }
}

impl Default for Choices {
    fn default() -> Self {
        Choices { source: Source::Everything, currency: "USD", amount: "100,00".into(), from: "USD", to: "BRL" }
    }
}

/// "de hoje às 18:41" or "de 26/12 às 17:59".
fn time(when: i64) -> String {
    let Some(t) = chrono::DateTime::from_timestamp(when, 0).map(|t| t.with_timezone(&Local)) else { return String::new() };
    let day = if t.date_naive() == Local::now().date_naive() { "de hoje".to_string() } else { t.format("de %d/%m").to_string() };
    format!("{day} às {}", t.format("%H:%M"))
}

fn percent(v: f64) -> String {
    format!("{}{}%", if v >= 0.005 { "+" } else { "" }, format!("{v:.2}").replace('.', ",").replace("-0,00", "0,00"))
}

fn currency_combo(ui: &mut Ui, id: &str, amount: &mut &'static str, h: f32) {
    let name = |m: &Currency| format!("{} ({})", m.name, m.symbol);
    combo(ui, id, &currency(amount).map(name).unwrap_or_default(), h, |ui| {
        for m in &CURRENCIES {
            ui.selectable_value(amount, m.code, name(m));
        }
    });
}

impl FinApp {
    fn money_of(&self, source: Source) -> i64 {
        let today = Local::now().date_naive();
        match source {
            Source::Everything => self.data.balance_until(today),
            Source::Bank => self.data.balance_by_kind(AccountKind::Bank, today),
            Source::CashHand => self.data.balance_by_kind(AccountKind::Cash, today),
            Source::BillLine(id) => self.data.account_balance(id, today),
        }
    }

    /// Never converts to the main currency itself, nor from an account that is gone.
    fn fix_choices(&mut self) {
        let e = &mut self.choices;
        if e.currency == main_currency().code {
            e.currency = if main_currency().code == "USD" { "BRL" } else { "USD" };
        }
        if matches!(e.source, Source::BillLine(id) if self.data.account(Some(id)).is_none()) {
            e.source = Source::Everything;
        }
    }

    pub(super) fn exchange_page(&mut self, ui: &mut Ui) {
        self.fix_choices();
        let g = self.lay.gap();
        let row = take_row(ui, self.view_h);
        let cols = split_cols(row, &[1.3, 1.0], g);
        let top = (cols[0].height() - 246.0 - g).max(220.0);
        let (card, rest) = cols[0].split_top_bottom_at_y(cols[0].top() + top);
        self.money_in(ui, card);
        self.converter(ui, rest.with_min_y(rest.top() + g));
        self.other_currencies(ui, cols[1]);
    }

    /// Purple card with the money in the selected currency.
    fn money_in(&mut self, ui: &mut Ui, rect: Rect) {
        let bottom = rect.height() < 260.0;
        hero_card(ui, rect, true);
        let i = rect.shrink2(vec2(26.0, if bottom { 16.0 } else { 22.0 }));
        let mut fonts = vec![(Source::Everything, "Todo o dinheiro".to_string()), (Source::Bank, "No banco".into()), (Source::CashHand, "Na mão".into())];
        if let Source::BillLine(id) = self.choices.source {
            fonts.push((self.choices.source, self.data.account_name(Some(id))));
        }
        let names: Vec<&str> = fonts.iter().map(|f| f.1.as_str()).collect();
        let sel = fonts.iter().position(|f| f.0 == self.choices.source).unwrap_or(0);
        let mut c = child(ui, Rect::from_min_size(i.min, vec2(i.width(), 39.0)), Layout::left_to_right(Align::Center));
        if let Some(n) = segment(&mut c, &names, sel, SegStyle::Brand, None, true) {
            self.choices.source = fonts[n].0;
        }

        let cents = self.money_of(self.choices.source);
        let (target, base) = (currency(self.choices.currency).unwrap_or(&CURRENCIES[1]), main_currency());
        let cot = &self.exchange.quotes;
        let amount = cot.convert(cents as f64 / 100.0, base.code, target.code);
        let text = amount.map_or("…".to_string(), |v| target.write(v));
        // long values, as in bitcoin, shrink to fit
        let mut size = if bottom { 42.0 } else { 54.0 };
        let measure = |size: f32| {
            let mut j = egui::text::LayoutJob::default();
            j.append(&text, 0.0, text_format(size, 720.0, PURE_WHITE, -size * 0.03));
            ui.painter().layout_job(j)
        };
        let mut v = measure(size);
        if v.size().x > i.width() {
            size *= i.width() / v.size().x * 0.99;
            v = measure(size);
        }
        let y = i.center().y - v.size().y * 0.5 - 2.0;
        let (x, base_y) = (i.right(), y + v.size().y);
        text_at(ui, pos2(x, y - 2.0), Align2::RIGHT_BOTTOM, format!("Em {}", target.name.to_lowercase()), 14.0, 560.0, HERO_TEXT);
        ui.painter().galley(pos2(x - v.size().x, y), v, PURE_WHITE);
        let price = match cot.convert(1.0, target.code, base.code) {
            Some(p) => format!("1 {} = {}", target.symbol, base.write_price(p)),
            None if self.exchange.failed => "Sem conexão com as cotações".into(),
            None => "Buscando a cotação".into(),
        };
        pill(ui, pos2(x, base_y + 2.0), Align2::RIGHT_TOP, Some(Icon::Coins), &price, PURE_WHITE);

        let mut split_columns = vec![(format_money(cents), format!("Em {}", base.name.to_lowercase()))];
        if let Some(d) = cot.change_pct(target.code, base.code) {
            split_columns.push((percent(d), format!("{} no dia", target.name)));
        }
        let mut x = i.right();
        for (v, label) in split_columns {
            let a = text_at(ui, pos2(x, i.bottom()), Align2::RIGHT_BOTTOM, v, 16.0, 660.0, PURE_WHITE);
            let b = text_at(ui, pos2(x, a.top() - 1.0), Align2::RIGHT_BOTTOM, label, 12.0, 520.0, HERO_TEXT);
            x = a.left().min(b.left()) - 28.0;
        }
    }

    fn converter(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        card(ui, rect);
        let mut c = top_down(ui, rect.shrink2(vec2(24.0, 16.0)));
        let head = take_row(&mut c, 32.0);
        text_at(&c, pos2(head.left(), head.center().y), Align2::LEFT_CENTER, "Conversor", 17.0, 650.0, p.ink);
        let mut b = child(&mut c, head, Layout::right_to_left(Align::Center));
        let swap = ActionButton::new(Btn::Link, "Inverter").icon(Icon::ArrowLeftRight).font(13.0).show(&mut b).clicked();
        c.spacing_mut().item_spacing.y = 6.0;
        let e = &mut self.choices;
        two(
            &mut c,
            14.0,
            |ui| labeled(ui, "Valor", |ui| { text_input(ui, &mut e.amount, "0,00", 42.0); }),
            |ui| labeled(ui, "De", |ui| currency_combo(ui, "converter_from", &mut e.from, 42.0)),
        );
        c.add_space(12.0);
        let amount = parse_decimal(&e.amount);
        let result = amount.and_then(|v| self.exchange.quotes.convert(v, e.from, e.to));
        let (text, color) = match (amount, result) {
            (None, _) => ("Digite um valor".to_string(), p.sub),
            (_, None) => ("Sem cotação agora".into(), p.sub),
            (_, Some(r)) => (currency(e.to).map(|m| m.write(r)).unwrap_or_default(), p.brand),
        };
        two(
            &mut c,
            14.0,
            |ui| {
                labeled(ui, "Vale", |ui| {
                    let r = take_row(ui, 42.0);
                    ui.painter().rect_filled(r, CornerRadius::same(8), p.tint);
                    let g = galley(ui, text, if result.is_some() { 17.0 } else { 13.0 }, 660.0, color);
                    let pt = ui.painter().with_clip_rect(r.shrink(4.0));
                    pt.galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, color);
                })
            },
            |ui| labeled(ui, "Para", |ui| currency_combo(ui, "converter_to", &mut e.to, 42.0)),
        );
        if swap {
            // the result becomes the new amount, to go back and forth
            if let (Some(r), Some(m)) = (result, currency(e.to)) {
                e.amount = m.write(r).trim_start_matches(m.symbol).trim().into();
            }
            std::mem::swap(&mut e.from, &mut e.to);
        }
    }

    fn other_currencies(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        card(ui, rect);
        let inner = rect.shrink2(vec2(20.0, 16.0));
        let mut c = top_down(ui, inner);
        let base = main_currency();
        let cents = self.money_of(self.choices.source);
        let head = take_row(&mut c, 32.0);
        text_at(&c, pos2(head.left() + 4.0, head.center().y), Align2::LEFT_CENTER, "Em outras moedas", 17.0, 650.0, p.ink);
        let mut b = child(&mut c, head, Layout::right_to_left(Align::Center));
        let fetching = self.exchange.fetching();
        if icon_button_sized(&mut b, Icon::RefreshCw, "Atualizar cotações", false, !fetching, 32.0, 16.0).clicked() {
            self.exchange.refresh();
        }
        let age = self.exchange.age();
        let (state, color) = match age {
            _ if fetching => ("Atualizando…".into(), p.sub),
            Some(s) if self.exchange.failed => (format!("Sem conexão, atualizado {}", how_long_ago(s)), p.warn),
            Some(s) => (format!("Atualizado {}", how_long_ago(s)), p.sub),
            None if self.exchange.failed => ("Sem conexão".into(), p.warn),
            None => (String::new(), p.sub),
        };
        b.add_space(2.0);
        b.label(rt(state, 12.0, 500.0, color));
        if let Some(s) = age {
            // the text changes by itself every minute
            c.ctx().request_repaint_after(Duration::from_secs((60 - s % 60) as u64));
        }
        c.add_space(8.0);

        let pe = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 46.0), inner.max);
        let list = Rect::from_min_max(pos2(inner.left(), c.cursor().top()), pos2(inner.right(), pe.top() - 8.0));
        let mut l = child(&mut c, list, Layout::top_down(Align::Min));
        egui::ScrollArea::vertical().id_salt("currencies").auto_shrink([false; 2]).show(&mut l, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for m in CURRENCIES.iter().filter(|m| m.code != base.code) {
                let r = take_row(ui, 56.0);
                let r = Rect::from_min_max(r.min, pos2(r.right() - 8.0, r.bottom() - 4.0));
                let sel = m.code == self.choices.currency;
                let resp = ui.interact(r, ui.scope_id().with(m.code), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, sel, m.name));
                if sel || resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(12), if sel { p.tint } else { p.soft });
                }
                if resp.clicked() {
                    self.choices.currency = m.code;
                }
                self.currency_row(ui, r.shrink2(vec2(10.0, 0.0)), m, cents);
            }
        });

        let cot = &self.exchange.quotes;
        let banknote = match (cot.when(self.choices.currency, base.code), self.exchange.failed) {
            (Some(q), _) => format!("Preço do mercado {}, sem taxas de banco.", time(q)),
            (None, true) => "Sem conexão. Tento de novo em um minuto.".into(),
            (None, false) => "Buscando as cotações…".into(),
        };
        hline(&c, pe.top(), pe.left(), pe.right());
        text_at(&c, pos2(pe.left() + 4.0, pe.bottom() - 17.0), Align2::LEFT_BOTTOM, banknote, 12.0, 480.0, p.sub);
        let pace = format!("Atualiza sozinho a cada {} minutos.", self.exchange.minutes);
        text_at(&c, pos2(pe.left() + 4.0, pe.bottom()), Align2::LEFT_BOTTOM, pace, 12.0, 480.0, p.sub);
    }

    /// A currency: name and price on the left, converted money and change on the right.
    fn currency_row(&self, ui: &Ui, r: Rect, m: &Currency, cents: i64) {
        let p = pal(ui);
        let base = main_currency();
        let cot = &self.exchange.quotes;
        let y = r.center().y;
        text_at(ui, pos2(r.left(), y - 1.0), Align2::LEFT_BOTTOM, m.name, 14.0, 600.0, p.ink);
        let price = cot.convert(1.0, m.code, base.code).map(|v| format!("1 {} = {}", m.symbol, base.write_price(v)));
        text_at(ui, pos2(r.left(), y + 2.0), Align2::LEFT_TOP, price.unwrap_or_else(|| m.code.into()), 12.0, 480.0, p.sub);
        let amount = cot.convert(cents as f64 / 100.0, base.code, m.code).map_or("…".into(), |v| m.write(v));
        match cot.change_pct(m.code, base.code) {
            Some(v) => {
                text_at(ui, pos2(r.right(), y - 1.0), Align2::RIGHT_BOTTOM, amount, 14.5, 640.0, p.ink);
                let color = if v >= 0.005 { p.good } else if v <= -0.005 { p.bad } else { p.sub };
                text_at(ui, pos2(r.right(), y + 2.0), Align2::RIGHT_TOP, percent(v), 12.0, 560.0, color);
            }
            None => {
                text_at(ui, pos2(r.right(), y), Align2::RIGHT_CENTER, amount, 14.5, 640.0, p.ink);
            }
        }
    }

    /// Right click on a balance: how much it is worth in other currencies.
    pub(super) fn convert_menu(&mut self, ui: &Ui, resp: &egui::Response, source: Source) {
        const SHORT_LABELS: [&str; 5] = ["USD", "EUR", "GBP", "BTC", "BRL"];
        let p = pal(ui);
        let cents = self.money_of(source);
        let frame = Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(10))
            .shadow(ui.visuals().popup_shadow);
        let choice = Popup::context_menu(resp).frame(frame).show(|ui| {
            ui.set_width(270.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let r = take_row(ui, 30.0);
            text_at(ui, pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, format!("{} hoje vale", format_money(cents)), 13.0, 560.0, p.sub);
            let mut choice = None;
            for m in SHORT_LABELS.into_iter().filter(|c| *c != main_currency().code).take(4).filter_map(currency) {
                let r = take_row(ui, 50.0);
                let resp = ui.interact(r, ui.scope_id().with(m.code), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, format!("Converter em {}", m.name.to_lowercase())));
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(10), p.tint);
                }
                self.currency_row(ui, r.shrink2(vec2(10.0, 0.0)), m, cents);
                if resp.clicked() {
                    choice = Some(m.code);
                }
            }
            ui.add_space(6.0);
            let r = take_row(ui, 34.0);
            hline(ui, r.top(), r.left(), r.right());
            let mut c = child(ui, r.with_min_y(r.top() + 6.0), Layout::centered_and_justified(egui::Direction::LeftToRight));
            if ActionButton::new(Btn::Link, "Ver mais moedas").font(13.0).h(26.0).show(&mut c).clicked() {
                choice = Some(self.choices.currency);
            }
            choice
        });
        if let Some(code) = choice.and_then(|r| r.inner) {
            Popup::close_all(ui.ctx());
            self.choices.source = source;
            self.choices.currency = code;
            self.go(Tab::Exchange);
        }
    }

    // ------------------------------------------------------------------ main currency

    pub(super) fn currency_dialog(&self, ctx: &egui::Context, new_version: &mut &'static str) -> Out {
        let (close, res) = modal(ctx, "dlg_currency", "Moeda principal", 460.0, false, |ui| {
            let p = pal(ui);
            ui.add(egui::Label::new(rt("É a moeda em que o app escreve todos os valores, em todos os seus aparelhos.", 13.0, 420.0, p.text)).wrap());
            ui.add_space(14.0);
            labeled(ui, "Moeda", |ui| {
                let name = |m: &Currency| format!("{} ({})", m.name, m.symbol);
                combo(ui, "main_currency", &currency(new_version).map(name).unwrap_or_default(), 42.0, |ui| {
                    for m in CURRENCIES.iter().filter(|m| m.can_be_main()) {
                        ui.selectable_value(new_version, m.code, name(m));
                    }
                })
            });
            let has = !self.data.transactions.is_empty() || !self.data.transfers.is_empty();
            if has && *new_version != main_currency().code {
                ui.add_space(12.0);
                let notice = format!(
                    "Os valores já lançados não são convertidos: {} passa a ser {}. Para só ver quanto vale, use a página Câmbio.",
                    format_money(10000),
                    currency(new_version).map(|m| m.write(100.0)).unwrap_or_default(),
                );
                ui.add(egui::Label::new(rt(notice, 12.5, 500.0, p.warn)).wrap());
            }
            modal_footer(ui, "Usar esta moeda", Btn::Primary, false)
        });
        finish(close, res, ctx)
    }

    pub(super) fn switch_main_currency(&mut self, new_version: &str) -> bool {
        if self.data.currency != new_version {
            self.data.currency = new_version.into();
            self.dirty = true;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_texts() {
        assert_eq!(percent(0.746), "+0,75%");
        assert_eq!(percent(-0.58), "-0,58%");
        assert_eq!(percent(-0.001), "0,00%");
        assert!(time(Local::now().timestamp()).starts_with("de hoje às "));
        // noon in UTC is still the same day here and on the build servers
        assert!(time(12 * 3600).starts_with("de 01/01 às "));
    }
}
