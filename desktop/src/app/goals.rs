//! Settings, Mascot tab: how much money it takes to change its mood. Each goal is
//! a slider with the face of that mood; the three never get out of order.

use super::settings::titled_card;
use super::mascot::little_face;
use super::*;
use buckme_core::mood::{set_goal, place, value_at, Goals, DEFAULT_GOALS};

const BROKE: f32 = 64.0;
const GOAL: f32 = 108.0;
const RADIUS: f32 = 22.0;

/// The goal being dragged and how the three would end up.
type Dragging = Option<(usize, Goals)>;

impl FinApp {
    pub(super) fn mascot_tab(&mut self, ui: &mut Ui, cols: &[Rect]) {
        let id = egui::Id::unique("goals_dragging");
        let before: Dragging = ui.data(|d| d.get_temp(id)).flatten();
        let goals = before.map_or(self.data.goals, |a| a.1);
        let mut now: Dragging = None;
        let mut store: Option<Goals> = None;
        let total = self.data.balance_until(Local::now().date_naive());

        let (x, mut y) = (cols[0].x_range(), cols[0].top());
        let top = 62.0 + BROKE + 3.0 * GOAL + 46.0;
        titled_card(ui, x, &mut y, t!("Mascot goals"), top, |ui| {
            let p = pal(ui);
            let r = take_row(ui, BROKE);
            hline(ui, r.top(), r.left(), r.right());
            little_face(ui, pos2(r.left() + 20.0, r.center().y), 20.0, Mood::Sad, p.tint);
            text_at(ui, pos2(r.left() + 52.0, r.center().y), egui::Align2::LEFT_CENTER, Mood::Sad.name(), 14.0, 600.0, p.ink);
            text_at(ui, r.right_center(), egui::Align2::RIGHT_CENTER, t!("Less than {amount}", amount = money_text(goals[0])), 13.5, 500.0, p.sub);

            for i in 0..3 {
                let mood = Mood::EVERY[i + 1];
                let r = take_row(ui, GOAL);
                hline(ui, r.top(), r.left(), r.right());
                text_at(ui, pos2(r.left(), r.top() + 29.0), egui::Align2::LEFT_CENTER, mood.name(), 14.0, 600.0, p.ink);
                if let Some(v) = typed_value(ui, Rect::from_min_size(pos2(r.right() - 150.0, r.top() + 12.0), vec2(150.0, 34.0)), mood, goals[i]) {
                    store = Some(set_goal(self.data.goals, i, v));
                }

                let area = Rect::from_min_max(pos2(r.left(), r.top() + 50.0), pos2(r.right(), r.bottom() - 8.0));
                let resp = ui.interact(area, ui.scope_id().with(("goal", i)), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::slider(true, goals[i] as f64 / 100.0, mood.name()));
                let (from, until_date, middle) = (area.left() + RADIUS + 2.0, area.right() - RADIUS - 2.0, area.center().y);
                if let Some(m) = resp.interact_pointer_pos() {
                    let latest_ones = set_goal(self.data.goals, i, value_at((m.x - from) / (until_date - from)));
                    if resp.drag_stopped() || resp.clicked() {
                        store = Some(latest_ones);
                    } else if resp.dragged() {
                        now = Some((i, latest_ones));
                    }
                } else if let (true, Some((_, latest_ones))) = (resp.drag_stopped(), before) {
                    store = Some(latest_ones);
                }

                // the little face slides from one round value to the next
                let time = if animate(ui.ctx()) { 0.14 } else { 0.0 };
                let k = ui.ctx().animate_value_with_time(resp.id.with("place"), place(goals[i]), time);
                let grab = ui.ctx().animate_bool_with_time(resp.id.with("grab"), resp.dragged() || resp.hovered(), time);
                let px = egui::lerp(from..=until_date, k);
                let strip = Rect::from_min_max(pos2(from, middle - 3.5), pos2(until_date, middle + 3.5));
                let corner = egui::CornerRadius::same(4);
                ui.painter().rect_filled(strip, corner, p.tint);
                ui.painter().rect_filled(Rect::from_min_max(strip.min, pos2(px, strip.bottom())), corner, p.accent);
                let today = egui::lerp(from..=until_date, place(total));
                ui.painter().vline(today, middle - 10.0..=middle + 10.0, egui::Stroke::new(2.0, p.sub));
                let c = pos2(px, middle - 2.0 * grab);
                let radius = RADIUS - 3.0 + 3.0 * grab;
                ui.painter().circle_filled(c, radius + 2.5, p.accent);
                little_face(ui, c, radius, mood, p.tint);
            }
            let r = take_row(ui, 46.0);
            hline(ui, r.top(), r.left(), r.right());
            let mut c = child(ui, r, Layout::left_to_right(Align::Center));
            if goals == DEFAULT_GOALS {
                c.label(rt(t!("The little mark is how much you have today."), 12.5, 440.0, p.sub));
            } else if ActionButton::new(Btn::Link, t!("Back to the original ones")).icon(Icon::RefreshCw).font(13.0).show(&mut c).clicked() {
                store = Some(DEFAULT_GOALS);
            }
        });

        let r = Rect::from_x_y_ranges(cols[1].x_range(), cols[1].top()..=y);
        card(ui, r);
        let p = pal(ui);
        let mood = before.map_or(Mood::from(total, &goals), |(i, _)| Mood::EVERY[i + 1]);
        let i = r.shrink(14.0);
        let dashboard = Rect::from_min_max(i.min, pos2(i.right(), i.bottom() - 92.0));
        ui.painter().rect_filled(dashboard, egui::CornerRadius::same(10), p.soft);
        let area = Rect::from_center_size(dashboard.center(), vec2(dashboard.width() - 36.0, (dashboard.height() - 40.0).min(300.0)));
        mascot(ui, area, mood);
        let cx = i.center().x;
        let (title, banknote) = match before {
            Some((n, _)) => (mood.name().to_string(), t!("From {amount} on", amount = money_text(goals[n]))),
            None => (mood.name().to_string(), t!("Today, with {amount}", amount = money_text(total))),
        };
        text_at(ui, pos2(cx, dashboard.bottom() + 14.0), egui::Align2::CENTER_TOP, title, 20.0, 680.0, p.brand);
        text_at(ui, pos2(cx, dashboard.bottom() + 42.0), egui::Align2::CENTER_TOP, banknote, 13.5, 500.0, p.ink);
        text_at(ui, pos2(cx, i.bottom()), egui::Align2::CENTER_BOTTOM, t!("Drag a face or type the amount."), 12.0, 450.0, p.sub);

        ui.data_mut(|d| d.insert_temp(id, now));
        if let Some(m) = store.filter(|m| *m != self.data.goals) {
            self.data.goals = m;
            self.dirty = true;
        }
    }
}

/// The goal value, which can also be typed. Returns the new one when leaving the field.
fn typed_value(ui: &mut Ui, r: Rect, mood: Mood, amount: i64) -> Option<i64> {
    let id = ui.scope_id().with(("value", mood.name()));
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| money_text(amount));
    let mut c = child(ui, r.expand2(vec2(-1.0, 6.0)).translate(vec2(0.0, 5.0)), Layout::top_down(Align::Min));
    let resp = text_input(&mut c, &mut text, "", r.height());
    let name = t!("Amount for {mood}", mood = mood.name());
    resp.widget_info(|| {
        let mut i = egui::WidgetInfo::text_edit(true, &text, &text, "");
        i.label = Some(name.clone());
        i
    });
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    resp.lost_focus().then(|| parse_money(&text)).flatten().filter(|v| *v > 0 && *v != amount)
}
