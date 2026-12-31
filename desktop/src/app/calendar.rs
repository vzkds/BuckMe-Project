//! The calendar that opens in date fields and in the month picker.

use super::theme::*;
use super::widgets::*;
use crate::t;
use crate::util::*;
use buckme_core::i18n::formats;
use chrono::{Datelike, Duration, Local, NaiveDate};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Margin, Popup, PopupCloseBehavior, Rect, Response, Sense,
    SetOpenCommand, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, Role,
};

const WIDTH: f32 = 252.0;
const LETTERS: f32 = 24.0;
const DAY: Vec2 = vec2(WIDTH / 7.0, 33.0);
const BODY: f32 = LETTERS + 6.0 * DAY.y;
/// Seconds the new month takes to come in.
const SLIDE: f64 = 0.22;
const YEARS: std::ops::RangeInclusive<i32> = 1950..=2150;

/// What the open calendar is showing.
#[derive(Clone, Copy)]
struct ViewKey {
    month: YearMonth,
    /// Shows the twelve months of the year instead of the days.
    months: bool,
    dir: f32,
    since: f64,
}

impl ViewKey {
    fn em(month: YearMonth, months: bool) -> Self {
        ViewKey { month, months, dir: 0.0, since: 0.0 }
    }

    fn go_to(&mut self, ui: &Ui, month: YearMonth) {
        if YEARS.contains(&month.0) && month != self.month {
            self.dir = if month > self.month { 1.0 } else { -1.0 };
            self.since = ui.input(|i| i.time);
            self.month = month;
        }
    }
}

fn month_from(d: NaiveDate) -> YearMonth {
    (d.year(), d.month())
}

fn read(ui: &Ui, id: Id) -> Option<ViewKey> {
    ui.ctx().data(|d| d.get_temp(id))
}

fn store(ui: &Ui, id: Id, v: ViewKey) {
    ui.ctx().data_mut(|d| d.insert_temp(id, v));
}

/// Shows how to write a date, whatever the language.
pub fn date_example() -> String {
    NaiveDate::from_ymd_opt(Local::now().year(), 12, 31).map(format_date).unwrap_or_default()
}

/// Date field: type it, or click and pick from the calendar.
/// `until_date` is the last day that can be picked.
pub fn date_field(ui: &mut Ui, text: &mut String, h: f32, until_date: Option<NaiveDate>) {
    let p = pal(ui);
    let margin_y = ((h - 16.0) / 2.0).max(4.0) as i8;
    let r = ui.add(
        TextEdit::singleline(text)
            .hint_text(rt(date_example(), 13.0, 400.0, p.sub))
            .font(egui::FontId::proportional(13.0))
            .text_color(p.ink)
            .margin(Margin { left: 12, right: 38, top: margin_y, bottom: margin_y })
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, h)),
    );
    let id = r.id.with("calendar");
    let open = Popup::is_id_open(ui.ctx(), id);
    let target = Rect::from_center_size(pos2(r.rect.right() - 20.0, r.rect.center().y), Vec2::splat(28.0));
    let button = ui.interact(target, id.with("button"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("Open the calendar")));
    let color = if open || button.hovered() { p.brand } else { p.sub };
    paint_icon(ui, Icon::CalendarDays, Rect::from_center_size(target.center(), Vec2::splat(16.0)), color);

    let reading = parse_date(text).filter(|d| YEARS.contains(&d.year()));
    // Typing and pressing Enter or Tab moves on without the calendar in the way.
    let advanced = ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Tab));
    let sql = if button.clicked() {
        Some(SetOpenCommand::Bool(!open))
    } else if r.clicked() {
        Some(SetOpenCommand::Bool(true))
    } else if open && advanced {
        Some(SetOpenCommand::Bool(false))
    } else {
        None
    };
    if !open && sql.is_some() {
        store(ui, id, ViewKey::em(month_from(reading.unwrap_or_else(|| Local::now().date_naive())), false));
    } else if let (true, Some(d), Some(mut v)) = (r.changed(), reading, read(ui, id)) {
        v.go_to(ui, month_from(d));
        v.months = false;
        store(ui, id, v);
    }
    let chosen = window(ui, &r, id, sql).show(|ui| days(ui, id, reading, until_date)).and_then(|r| r.inner);
    if let Some(d) = chosen {
        *text = format_date(d);
        Popup::close_id(ui.ctx(), id);
    }
}

/// The twelve months of the year, opened by `button`. `account` gives the dot color and the
/// hint of the months that have bills.
pub fn choose_month(ui: &Ui, button: &Response, current: YearMonth, account: impl Fn(YearMonth) -> Option<(Color32, String)>) -> Option<YearMonth> {
    let id = button.id.with("calendar");
    let sql = button.clicked().then(|| SetOpenCommand::Bool(!Popup::is_id_open(ui.ctx(), id)));
    if sql.is_some() {
        store(ui, id, ViewKey::em(current, true));
    }
    let chosen = window(ui, button, id, sql)
        .align(egui::RectAlign::BOTTOM)
        .show(|ui| {
            let mut v = read(ui, id).unwrap_or(ViewKey::em(current, true));
            ui.set_width(WIDTH);
            top(ui, &mut v);
            let mut chosen = months(ui, &v, current, &account);
            let today = month_from(Local::now().date_naive());
            if footer(ui, t!("Current month")) {
                chosen = Some(today);
            }
            store(ui, id, v);
            chosen
        })
        .and_then(|r| r.inner);
    if chosen.is_some() {
        Popup::close_id(ui.ctx(), id);
    }
    chosen
}

fn window<'a>(ui: &Ui, near: &Response, id: Id, sql: Option<SetOpenCommand>) -> Popup<'a> {
    let p = pal(ui);
    Popup::from_response(near).id(id).open_memory(sql).close_behavior(PopupCloseBehavior::CloseOnClickOutside).gap(6.0).frame(
        Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(12))
            .shadow(ui.visuals().popup_shadow),
    )
}

/// Arrows and, between them, the month (which opens the months of the year) or the year.
fn top(ui: &mut Ui, v: &mut ViewKey) {
    let p = pal(ui);
    let r = take_row(ui, 32.0);
    let (step, before, after) = if v.months { (12, t!("Previous year"), t!("Next year")) } else { (1, t!("Previous month"), t!("Next month")) };
    let side = |ui: &mut Ui, x: f32, icon, tip| {
        let mut c = child(ui, Rect::from_min_size(pos2(x, r.top()), Vec2::splat(32.0)), egui::Layout::left_to_right(egui::Align::Center));
        icon_button(&mut c, icon, tip, false).clicked()
    };
    let back_again = side(ui, r.left(), Icon::ChevronLeft, before);
    let advances = side(ui, r.right() - 32.0, Icon::ChevronRight, after);
    if back_again || advances {
        v.go_to(ui, add_months(v.month, if advances { step } else { -step }));
    }
    if v.months {
        text_at(ui, r.center(), Align2::CENTER_CENTER, v.month.0.to_string(), 14.0, 640.0, p.ink);
    } else {
        let t = r.shrink2(vec2(40.0, 1.0));
        let b = ui.interact(t, ui.scope_id().with("title"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        b.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("Pick the month")));
        if b.hovered() {
            ui.painter().rect_filled(t, CornerRadius::same(8), p.soft);
        }
        text_at(ui, t.center(), Align2::CENTER_CENTER, month_label(v.month), 14.0, 640.0, p.ink);
        if b.clicked() {
            v.months = true;
        }
    }
    ui.add_space(4.0);
}

fn footer(ui: &mut Ui, text: &str) -> bool {
    ui.add_space(6.0);
    let r = take_row(ui, 30.0);
    hline(ui, r.top(), r.left(), r.right());
    let r = Rect::from_min_max(pos2(r.left(), r.top() + 6.0), r.max);
    let mut c = child(ui, r, egui::Layout::centered_and_justified(egui::Direction::LeftToRight));
    ActionButton::new(Btn::Link, text).font(13.0).h(24.0).show(&mut c).clicked()
}

/// Body area, with the content coming in from the side of the movement.
fn body(ui: &mut Ui, v: &ViewKey) -> (Ui, Rect) {
    let r = take_row(ui, BODY);
    let mut c = ui.new_child(UiBuilder::new().max_rect(r));
    c.set_clip_rect(r.expand(2.0).intersect(ui.clip_rect()));
    let k = ((ui.input(|i| i.time) - v.since) / SLIDE).clamp(0.0, 1.0) as f32;
    if k < 1.0 {
        ui.ctx().request_repaint();
        c.multiply_opacity(k);
    }
    (c, r.translate(vec2(v.dir * 56.0 * (1.0 - k).powi(3), 0.0)))
}

/// A clickable cell, for a day or a month.
fn cell(ui: &Ui, r: Rect, name: String, sel: bool, today: bool, can_spend: bool) -> Response {
    let p = pal(ui);
    let resp = ui.interact(r, ui.scope_id().with(&name), if can_spend { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::selected(Role::Button, can_spend, sel, name.as_str()));
    let (radius, inside) = (CornerRadius::same(9), r.shrink(1.5));
    if sel {
        ui.painter().rect_filled(inside, radius, p.accent);
    } else {
        if can_spend && resp.hovered() {
            ui.painter().rect_filled(inside, radius, p.tint);
        }
        if today {
            ui.painter().rect_stroke(inside, radius, Stroke::new(1.5, p.accent), StrokeKind::Inside);
        }
    }
    if can_spend {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn days(ui: &mut Ui, id: Id, sel: Option<NaiveDate>, until_date: Option<NaiveDate>) -> Option<NaiveDate> {
    let p = pal(ui);
    let today = Local::now().date_naive();
    let mut v = read(ui, id).unwrap_or(ViewKey::em(month_from(sel.unwrap_or(today)), false));
    ui.set_width(WIDTH);
    let mut chosen = None;
    top(ui, &mut v);
    if v.months {
        if let Some(m) = months(ui, &v, v.month, &|_| None) {
            v = ViewKey::em(m, false);
        }
    } else {
        let (c, r) = body(ui, &v);
        let monday_first = formats().monday_first;
        for i in 0..7 {
            let letter = &formats().weekdays[(i + monday_first as usize) % 7];
            let middle = pos2(r.left() + (i as f32 + 0.5) * DAY.x, r.top() + LETTERS / 2.0);
            text_at(&c, middle, Align2::CENTER_CENTER, letter, 11.5, 560.0, p.sub);
        }
        let first = NaiveDate::from_ymd_opt(v.month.0, v.month.1, 1).unwrap_or(today);
        let weekday = if monday_first { first.weekday().num_days_from_monday() } else { first.weekday().num_days_from_sunday() };
        let start = first - Duration::days(weekday as i64);
        for i in 0..42 {
            let d = start + Duration::days(i as i64);
            let corner = r.min + vec2((i % 7) as f32 * DAY.x, LETTERS + (i / 7) as f32 * DAY.y);
            let can_spend = until_date.is_none_or(|a| d <= a);
            let checked = sel == Some(d);
            let resp = cell(&c, Rect::from_min_size(corner, DAY), format_date(d), checked, d == today, can_spend);
            let (weight, color) = match (checked, can_spend, month_from(d) == v.month) {
                (true, ..) => (650.0, p.on_accent),
                (_, false, _) => (420.0, p.sub.gamma_multiply(0.4)),
                (_, _, true) => (520.0, p.ink),
                _ => (420.0, p.sub.gamma_multiply(0.75)),
            };
            text_at(&c, resp.rect.center(), Align2::CENTER_CENTER, d.day().to_string(), 13.0, weight, color);
            if resp.clicked() {
                chosen = Some(d);
            }
        }
    }
    if footer(ui, t!("Today")) {
        chosen = Some(today);
    }
    store(ui, id, v);
    chosen
}

fn months(ui: &mut Ui, v: &ViewKey, sel: YearMonth, account: &dyn Fn(YearMonth) -> Option<(Color32, String)>) -> Option<YearMonth> {
    let p = pal(ui);
    let today = month_from(Local::now().date_naive());
    let (c, r) = body(ui, v);
    let size = vec2(WIDTH / 3.0, BODY / 4.0);
    let mut chosen = None;
    for i in 0..12 {
        let ym = (v.month.0, i as u32 + 1);
        let corner = r.min + vec2((i % 3) as f32 * size.x, (i / 3) as f32 * size.y);
        let checked = ym == sel;
        let mut resp = cell(&c, Rect::from_min_size(corner, size), month_label(ym), checked, ym == today, true);
        let middle = resp.rect.center();
        text_at(&c, middle, Align2::CENTER_CENTER, month_name(ym.1), 13.0, if checked { 650.0 } else { 520.0 }, if checked { p.on_accent } else { p.ink });
        if let Some((color, tip)) = account(ym) {
            c.painter().circle_filled(middle + vec2(0.0, 15.0), 2.5, if checked { p.on_accent } else { color });
            resp = resp.on_hover_text(tip);
        }
        if resp.clicked() {
            chosen = Some(ym);
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};

    struct Screen {
        text: String,
        close: bool,
    }

    fn screen(text: &str, until_date: Option<NaiveDate>) -> Harness<'static, Screen> {
        let home = Screen { text: text.into(), close: false };
        Harness::builder().with_size(vec2(700.0, 600.0)).with_step_dt(0.05).build_ui_state(
            move |ui, t: &mut Screen| {
                let ctx = ui.ctx().clone();
                egui_extras::install_image_loaders(&ctx);
                let (close, _) = modal(&ctx, "test", "Test", 440.0, false, |ui| {
                    date_field(ui, &mut t.text, 42.0, until_date);
                });
                t.close |= close;
            },
            home,
        )
    }

    fn click_on(j: &mut Harness<Screen>, name: &str) {
        j.get_by_label(name).click();
        j.run_steps(8);
    }

    #[test]
    fn picking_the_day_with_the_mouse() {
        let mut j = screen("01/10/2027", None);
        j.run_steps(4);
        assert!(j.query_by_label("01/20/2027").is_none(), "starts closed");
        click_on(&mut j, "Open the calendar");
        click_on(&mut j, "01/20/2027");
        assert_eq!(j.state().text, "01/20/2027");
        assert!(j.query_by_label("01/20/2027").is_none(), "picked, closed");

        // another month with the arrow, and another year with the title
        click_on(&mut j, "Open the calendar");
        click_on(&mut j, "Next month");
        click_on(&mut j, "02/28/2027");
        assert_eq!(j.state().text, "02/28/2027");
        click_on(&mut j, "Open the calendar");
        click_on(&mut j, "Pick the month");
        click_on(&mut j, "Next year");
        click_on(&mut j, "February 2028");
        click_on(&mut j, "02/29/2028");
        assert_eq!(j.state().text, "02/29/2028");
    }

    #[test]
    fn esc_closes_only_the_calendar() {
        let mut j = screen("text without a date", None);
        j.run_steps(4);
        click_on(&mut j, "Open the calendar");
        assert!(j.query_by_label("Pick the month").is_some(), "opens in the current month");
        j.key_press(egui::Key::Escape);
        j.run_steps(4);
        assert!(j.query_by_label("Pick the month").is_none());
        assert!(!j.state().close, "the dialog behind stays open");
        j.key_press(egui::Key::Escape);
        j.run_steps(4);
        assert!(j.state().close);
        assert_eq!(j.state().text, "text without a date");
    }

    #[test]
    fn days_after_the_limit_are_blocked() {
        let mut j = screen("01/10/2027", NaiveDate::from_ymd_opt(2027, 1, 15));
        j.run_steps(4);
        click_on(&mut j, "Open the calendar");
        click_on(&mut j, "01/16/2027");
        assert_eq!(j.state().text, "01/10/2027");
        click_on(&mut j, "01/15/2027");
        assert_eq!(j.state().text, "01/15/2027");
    }
}
