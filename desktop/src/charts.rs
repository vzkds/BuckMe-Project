//! Charts drawn directly with the egui painter (donut and bars), in the app style.

use crate::app::theme::{galley, pal};
use crate::t;
use crate::util::{format_money, format_money_short, nice_ceil};
use eframe::egui::{self, epaint::Mesh, lerp, pos2, Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub struct Slice {
    pub label: String,
    pub value: i64,
    pub color: Color32,
}

/// Whole percentage ("40%").
pub fn pct(part: i64, total: i64) -> String {
    if total == 0 {
        return "0%".into();
    }
    format!("{:.0}%", part as f64 / total as f64 * 100.0)
}

/// Gap between the slices, equally wide from inside to outside, and the visible
/// part of the smallest slice (in hundredths of the donut radius, like the rest).
const GAP: f32 = 2.6;
const SMALLEST: f32 = 2.4;
const CORNER: f32 = 4.0;
const INNER: f32 = 69.5;
const OUTER: f32 = 94.5;

/// Start and end of each slice, in radians from the top. Very small ones
/// get a minimum so they show, taken from the larger ones.
fn angles(amounts: &[i64]) -> Vec<(f32, f32)> {
    let v: Vec<f64> = amounts.iter().map(|v| *v.max(&0) as f64).collect();
    let n = v.iter().filter(|v| **v > 0.0).count().max(1) as f64;
    let min = (((GAP + SMALLEST) / INNER) as f64).min(std::f64::consts::PI / n);
    let mut compact = vec![false; v.len()];
    let by_value = loop {
        let k = compact.iter().filter(|p| **p).count() as f64;
        let rest: f64 = v.iter().zip(&compact).filter(|(_, p)| !**p).map(|(v, _)| v).sum();
        let f = (std::f64::consts::TAU - k * min) / rest.max(1.0);
        let mut changed = false;
        for (v, p) in v.iter().zip(&mut compact) {
            if *v > 0.0 && !*p && v * f < min {
                *p = true;
                changed = true;
            }
        }
        if !changed {
            break f;
        }
    };
    let mut a = 0.0;
    v.iter()
        .zip(&compact)
        .map(|(v, p)| {
            let from = a;
            a += if *p { min } else { v * by_value };
            (from as f32, a as f32)
        })
        .collect()
}

/// A slice with rounded corners. egui does not smooth mesh edges, so it is
/// surrounded by a one pixel strip (`px`) that fades from the color to transparent.
#[allow(clippy::too_many_arguments)]
fn slice(c: Pos2, ri: f32, ro: f32, (a0, a1): (f32, f32), gap: f32, corner: f32, px: f32, color: Color32) -> Mesh {
    // The largest corner that still fits the inner tip, which is the narrowest.
    let s = ((a1 - a0) / 2.0).min(FRAC_PI_2).sin();
    let fits = if s < 0.999 { (s * ri - gap / 2.0) / (1.0 - s) } else { corner };
    let corner = corner.min(fits).min((ro - ri) / 2.0).max(0.0);
    let n = ((a1 - a0) * ro / 2.0).ceil().max(2.0) as usize;
    const N: usize = 6;

    // Each side of the edge: an inset skeleton and the outward direction at every point.
    let side = |r: f32, turn: f32| -> Vec<(Pos2, Vec2)> {
        let indent = ((gap / 2.0 + corner) / r).clamp(0.0, 1.0).asin().min((a1 - a0) / 2.0);
        let (from, until_date) = (a0 + indent, a1 - indent);
        let point = |a: f32, normal: f32| (c + Vec2::angled(a) * r, Vec2::angled(normal));
        // `turn` is 0 on the outer side and half a turn on the inner one.
        let end = a1 + FRAC_PI_2 - if turn == 0.0 { 0.0 } else { TAU };
        let mut pts: Vec<_> = (0..N).map(|k| point(from, lerp(a0 - FRAC_PI_2..=from - turn, k as f32 / N as f32))).collect();
        pts.extend((0..=n).map(|k| lerp(from..=until_date, k as f32 / n as f32)).map(|a| point(a, a - turn)));
        pts.extend((1..=N).map(|k| point(until_date, lerp(until_date - turn..=end, k as f32 / N as f32))));
        pts
    };
    let mut m = Mesh::default();
    for ((qf, nf), (qd, nd)) in side(ro - corner, 0.0).into_iter().zip(side(ri + corner, PI)) {
        m.colored_vertex(qf + nf * (corner + px / 2.0), Color32::TRANSPARENT);
        m.colored_vertex(qf + nf * (corner - px / 2.0), color);
        m.colored_vertex(qd + nd * (corner - px / 2.0), color);
        m.colored_vertex(qd + nd * (corner + px / 2.0), Color32::TRANSPARENT);
    }
    let mut frame = |a: u32, b: u32, c: u32, d: u32| {
        m.add_triangle(a, b, c);
        m.add_triangle(b, d, c);
    };
    let last = (2 * N + n) as u32 * 4;
    for i in (0..last).step_by(4) {
        for k in 0..3 {
            frame(i + k, i + k + 1, i + k + 4, i + k + 5);
        }
    }
    // The two straight ends, between one slice and the next.
    for i in [0, last] {
        frame(i, i + 1, i + 3, i + 2);
    }
    m
}

/// Donut inside `rect` (square). Returns the clicked slice.
pub fn donut(ui: &mut egui::Ui, rect: Rect, slices: &[Slice], center_size: f32) -> Option<usize> {
    let p = pal(ui);
    let resp = ui.interact(rect, ui.scope_id().with("donut"), Sense::click());
    let painter = ui.painter();
    let c = rect.center();
    let unit = rect.width().min(rect.height()) / 200.0;
    let total: i64 = slices.iter().map(|s| s.value.max(0)).sum();
    // egui puts the outline outside the radius
    let full = |color| painter.circle_stroke(c, INNER * unit, Stroke::new((OUTER - INNER) * unit, color));
    if total <= 0 {
        full(p.soft);
        return None;
    }
    let angles = angles(&slices.iter().map(|s| s.value).collect::<Vec<_>>());

    let mut hovered = None;
    if let Some(pt) = resp.hover_pos() {
        let d = pt - c;
        let dist = d.length() / unit;
        if (64.0..=99.0).contains(&dist) {
            let mut ang = d.y.atan2(d.x) + FRAC_PI_2;
            if ang < 0.0 {
                ang += TAU;
            }
            hovered = angles.iter().position(|(from, until_date)| ang >= *from && ang < *until_date);
        }
    }

    let px = 1.0 / ui.ctx().pixels_per_point();
    let single = slices.iter().filter(|s| s.value > 0).count() == 1;
    for (i, s) in slices.iter().enumerate().filter(|(_, s)| s.value > 0) {
        if single {
            full(s.color);
            continue;
        }
        // The slice under the mouse grows a little on both sides.
        let grow = 3.0 * ui.ctx().animate_bool_with_time(resp.id.with(i), hovered == Some(i), 0.1);
        let (from, until_date) = angles[i];
        let back_again = (from - FRAC_PI_2, until_date - FRAC_PI_2);
        painter.add(Shape::mesh(slice(c, (INNER - grow) * unit, (OUTER + grow) * unit, back_again, GAP * unit, CORNER * unit, px, s.color)));
    }

    let (l1, l2) = match hovered {
        Some(i) => (format!("{} · {}", slices[i].label, pct(slices[i].value, total)), format_money(slices[i].value)),
        None => (t!("Total spent").to_string(), format_money(total)),
    };
    let g1 = galley(ui, l1, 12.0, 450.0, p.sub);
    let g2 = galley(ui, l2, center_size, 640.0, p.ink);
    let h = g1.size().y + 5.0 + g2.size().y;
    let top = c.y - h / 2.0;
    ui.painter().galley(pos2(c.x - g1.size().x / 2.0, top), g1.clone(), p.sub);
    ui.painter().galley(pos2(c.x - g2.size().x / 2.0, top + g1.size().y + 5.0), g2, p.ink);

    if hovered.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        hovered
    } else {
        None
    }
}

/// A ring that fills from the top, with round ends. `radius` is the outer one.
pub fn gauge(ui: &egui::Ui, c: Pos2, radius: f32, thick: f32, part: f32, track: Color32, color: Color32) {
    let painter = ui.painter();
    let middle = radius - thick / 2.0;
    // egui puts the outline outside the radius
    painter.circle_stroke(c, radius - thick, Stroke::new(thick, track));
    if part >= 0.999 {
        painter.circle_stroke(c, radius - thick, Stroke::new(thick, color));
    } else if part > 0.0 {
        // the minimum is a whole dot
        let dot_badge = 2.0 * (thick / 2.0 / middle).asin() + 0.02;
        let until_date = (part * TAU).max(dot_badge);
        let px = 1.0 / ui.ctx().pixels_per_point();
        painter.add(Shape::mesh(slice(c, radius - thick, radius, (-FRAC_PI_2, until_date - FRAC_PI_2), 0.0, thick / 2.0, px, color)));
    }
}

/// Income × expense bars: (label, income, expenses). Draws axis, bars and months.
pub fn monthly_bars(ui: &mut egui::Ui, rect: Rect, data: &[(String, i64, i64)], label_w: f32) {
    let p = pal(ui);
    let painter = ui.painter().clone();
    let plot = Rect::from_min_max(pos2(rect.left() + label_w, rect.top()), rect.max);
    let max_v = data.iter().map(|d| d.1.max(d.2)).max().unwrap_or(0);
    let top_v = nice_ceil(max_v.max(1_000_000));

    for i in 0..=4 {
        let v = top_v * i / 4;
        let y = plot.bottom() - plot.height() * i as f32 / 4.0;
        painter.extend(Shape::dashed_line(
            &[pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, p.line),
            4.0,
            3.0,
        ));
        let g = galley(ui, format_money_short(v), 11.0, 450.0, p.sub);
        painter.galley(pos2(plot.left() - 10.0 - g.size().x, y - g.size().y / 2.0), g, p.sub);
    }

    let n = data.len().max(1);
    let gw = plot.width() / n as f32;
    let bw = gw * 0.24;
    let h = |v: i64| plot.height() * (v.max(0) as f32 / top_v as f32);
    let resp = ui.interact(plot, ui.scope_id().with("bars"), Sense::hover());
    let hovered = resp.hover_pos().map(|pt| (((pt.x - plot.left()) / gw) as usize).min(n - 1));
    let top_round = CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 };

    for (i, (label, inc, exp)) in data.iter().enumerate() {
        let x0 = plot.left() + gw * i as f32;
        let cx = x0 + gw / 2.0;
        if hovered == Some(i) {
            painter.rect_filled(Rect::from_min_max(pos2(x0, plot.top()), pos2(x0 + gw, plot.bottom())), 0.0, p.soft);
        }
        painter.rect_filled(
            Rect::from_min_max(pos2(cx - 2.5 - bw, plot.bottom() - h(*inc)), pos2(cx - 2.5, plot.bottom())),
            top_round,
            p.green,
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(cx + 2.5, plot.bottom() - h(*exp)), pos2(cx + 2.5 + bw, plot.bottom())),
            top_round,
            p.red,
        );
        let g = galley(ui, label.as_str(), 12.0, 450.0, p.sub);
        painter.galley(pos2(cx - g.size().x / 2.0, plot.bottom() + 0.05 * plot.height() + 2.0), g, p.sub);
    }

    if let Some(i) = hovered {
        let (label, inc, exp) = &data[i];
        let (inc, exp) = (*inc, *exp);
        resp.on_hover_ui_at_pointer(|ui| {
                ui.label(crate::app::theme::rt(label.as_str(), 13.0, 600.0, p.ink));
                ui.label(crate::app::theme::rt(format!("{} {}", t!("Money in"), format_money(inc)), 12.0, 450.0, p.good));
                ui.label(crate::app::theme::rt(format!("{} {}", t!("Money out"), format_money(exp)), 12.0, 450.0, p.bad));
                ui.label(crate::app::theme::rt(format!("{} {}", t!("Balance"), crate::util::money_text(inc - exp)), 12.0, 450.0, p.text));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_close_the_circle_and_small_ones_show() {
        for v in [vec![1, 1], vec![180_000, 110_027, 43_589, 900, 1], vec![0, 5, 0, 1_000_000], vec![1; 300], vec![7]] {
            let a = angles(&v);
            assert!((a.last().unwrap().1 - TAU).abs() < 1e-3, "{v:?}: {a:?}");
            for (i, w) in v.iter().enumerate() {
                let sweep = a[i].1 - a[i].0;
                assert_eq!(sweep > 0.0, *w > 0);
                assert!(*w == 0 || v.len() > 100 || sweep >= (GAP + SMALLEST) / INNER - 1e-4);
            }
        }
        // without small slices, the proportion is exact
        assert!((angles(&[30, 10])[0].1 - TAU * 0.75).abs() < 1e-4);
    }

    /// From the smallest to the largest: stays between the radii and out of its neighbors' space.
    #[test]
    fn slice_stays_in_place() {
        for sweep in [(GAP + SMALLEST) / INNER, 0.2, 1.0, 3.0, 5.0, 6.2] {
            let (a0, a1) = (0.4, 0.4 + sweep);
            let m = slice(Pos2::ZERO, INNER, OUTER, (a0, a1), GAP, CORNER, 1.0, Color32::RED);
            assert!(m.is_valid());
            for v in m.vertices.iter().filter(|v| v.color == Color32::RED) {
                let p = v.pos.to_vec2();
                assert!(p.length() > INNER && p.length() < OUTER, "{sweep}: {p:?}");
                for (a, sign) in [(a0, 1.0), (a1, -1.0)] {
                    let d = Vec2::angled(a);
                    if p.dot(d) > 0.0 {
                        let far = (d.x * p.y - d.y * p.x) * sign;
                        assert!(far > GAP / 2.0 || sweep > PI && far < -GAP / 2.0, "{sweep}: {p:?} {far}");
                    }
                }
            }
        }
    }
}
