//! The side menu: it opens with the "b" taking a little run and dropping the letters of
//! "buckme", one by one. The page names follow right behind.

use super::theme::Icon;
use super::transition::{animate, overshoot, ease_out};
use eframe::egui::{self, epaint::Vertex, pos2, vec2, Color32, CornerRadius, Mesh, Pos2, Rect, Ui};

/// How long, in seconds, the letters and names take to arrive, and to leave.
const ARRIVAL: f32 = 0.5;
const EXIT: f32 = 0.15;

/// Where each letter of "buckme" starts and ends in the drawing, from 0 to 1.
const LETTERS: [f32; 7] = [0.0, 0.145, 0.301, 0.445, 0.591, 0.847, 1.0];
/// Width of the text divided by its height, as in the SVG.
pub const TEXT_RATIO: f32 = 970.0 / 175.0;

#[derive(Clone, Copy)]
pub struct Menu {
    pub open: bool,
    before: bool,
    /// From 0 (icons only) to 1 (with names), moved by a spring without oscillation.
    width: f32,
    velocity: f32,
    /// Time since the letters started to arrive; back to zero on closing.
    letters: f32,
    /// Seconds since the last click on the logo.
    since: f32,
}

impl Menu {
    pub const CLOSED: Menu = Menu { open: false, before: false, width: 0.0, velocity: 0.0, letters: 0.0, since: 9.0 };

    pub fn new(open: bool) -> Menu {
        Menu { open, ..Menu::CLOSED }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn frame(&mut self, ctx: &egui::Context) {
        if !animate(ctx) {
            let k = self.open as u8 as f32;
            *self = Menu { open: self.open, before: self.open, width: k, letters: k * ARRIVAL, ..Menu::CLOSED };
            return;
        }
        if self.advance(ctx.input(|i| i.stable_dt).min(1.0 / 30.0)) {
            ctx.request_repaint();
        }
    }

    /// Advances the animation; returns false when everything is already still.
    fn advance(&mut self, dt: f32) -> bool {
        if self.open != self.before {
            self.before = self.open;
            self.since = 0.0;
        }
        let target = self.open as u8 as f32;
        let end = target * ARRIVAL;
        if self.width == target && self.letters == end && self.since > 0.6 {
            return false;
        }
        self.since += dt;
        self.letters = if self.open { (self.letters + dt).min(end) } else { (self.letters - dt * ARRIVAL / EXIT).max(0.0) };
        const STIFFNESS: f32 = 17.0;
        let x = self.width - target;
        let (e, a) = ((-STIFFNESS * dt).exp(), self.velocity + STIFFNESS * x);
        self.width = target + (x + a * dt) * e;
        self.velocity = (self.velocity - STIFFNESS * a * dt) * e;
        if (self.width - target).abs() < 0.002 {
            (self.width, self.velocity) = (target, 0.0);
        }
        true
    }

    /// How much of the name in row `i` has arrived: (opacity, distance left).
    pub fn name(&self, i: usize) -> (f32, f32) {
        self.arriving(0.08 + 0.03 * i as f32)
    }

    fn arriving(&self, wait: f32) -> (f32, f32) {
        let k = ((self.letters - wait) / 0.2).clamp(0.0, 1.0);
        (ease_out(k), 1.0 - overshoot(k))
    }

    /// The "b" of the game. On opening it gathers momentum, runs and brakes; on closing, it turns around.
    pub fn symbol(&self, ui: &Ui, rect: Rect, color: Color32) {
        let (walks, tilt) = if self.open {
            (
                keyframes(self.since, &[(0.0, 0.0), (0.08, -3.0), (0.2, 6.0), (0.36, -1.0), (0.5, 0.0)]),
                keyframes(self.since, &[(0.0, 0.0), (0.08, -0.14), (0.2, 0.3), (0.36, -0.07), (0.5, 0.0)]),
            )
        } else {
            (
                keyframes(self.since, &[(0.0, 0.0), (0.1, -4.0), (0.24, 1.2), (0.36, 0.0)]),
                keyframes(self.since, &[(0.0, 0.0), (0.1, -0.22), (0.24, 0.07), (0.36, 0.0)]),
            )
        };
        let r = rect.translate(vec2(walks, 0.0));
        let slanted = |x: f32, y: f32| pos2(x + (r.center().y - y) * tilt, y);

        // The three streaks on the left of the "b" stretch while it runs.
        let q = ((self.since - 0.09) / 0.32).clamp(0.0, 1.0);
        if self.open && q > 0.0 && q < 1.0 {
            let side = r.width() / 663.0;
            for (x, y, size) in [(64.0, 20.6, 0.7), (77.5, 209.0, 0.5), (35.0, 410.9, 1.0)] {
                let tip = slanted(r.left() + (x + 27.0) * side, r.top() + (y + 14.0) * side);
                let far = 15.0 * size * (q * std::f32::consts::PI).sin();
                let streak = Rect::from_min_max(tip - vec2(far + 20.6 * side, 20.6 * side), tip + vec2(0.0, 20.6 * side));
                ui.painter().rect_filled(streak, CornerRadius::same(2), color.gamma_multiply(0.75 * (1.0 - q)));
            }
        }
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| slanted(p.x, p.y));
        paint(ui, Icon::LogoB, rect, |m| patch(m, corners, 0.0, 1.0, color));
    }

    /// "buckme" in the letters of the game, each one coming from behind the "b".
    pub fn text(&self, ui: &Ui, rect: Rect, color: Color32) {
        if self.letters <= 0.0 {
            return;
        }
        paint(ui, Icon::LogoText, rect, |m| {
            for (i, x) in LETTERS.windows(2).enumerate() {
                let (alpha, missing) = self.arriving(0.1 + 0.035 * i as f32);
                if alpha <= 0.0 {
                    continue;
                }
                let r = Rect::from_x_y_ranges(rect.left() + x[0] * rect.width()..=rect.left() + x[1] * rect.width(), rect.y_range());
                let r = Rect::from_center_size(r.center() + vec2(-16.0, 5.0) * missing, r.size() * (1.0 - 0.35 * missing));
                patch(m, [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], x[0], x[1], color.gamma_multiply(alpha));
            }
        });
    }
}

/// A value that goes through (time, value), speeding up and slowing down between them.
fn keyframes(t: f32, points: &[(f32, f32)]) -> f32 {
    for p in points.windows(2) {
        let ((t0, a), (t1, b)) = (p[0], p[1]);
        if t < t1 {
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return a + (b - a) * k * k * (3.0 - 2.0 * k);
        }
    }
    points.last().map_or(0.0, |p| p.1)
}

fn paint(ui: &Ui, icon: Icon, rect: Rect, build: impl FnOnce(&mut Mesh)) {
    if let Ok(egui::load::TexturePoll::Ready { texture }) = egui::Image::new(icon.source()).load_for_size(ui.ctx(), rect.size()) {
        let mut m = Mesh::with_texture(texture.id);
        build(&mut m);
        ui.painter().add(m);
    }
}

fn patch(m: &mut Mesh, corners: [Pos2; 4], u0: f32, u1: f32, color: Color32) {
    let i = m.vertices.len() as u32;
    for (pos, uv) in corners.into_iter().zip([pos2(u0, 0.0), pos2(u1, 0.0), pos2(u1, 1.0), pos2(u0, 1.0)]) {
        m.vertices.push(Vertex { pos, uv, color });
    }
    m.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens and closes without overshooting, even when changing its mind halfway.
    #[test]
    fn opens_and_closes_all_the_way() {
        let mut m = Menu::CLOSED;
        let advance = |m: &mut Menu, n: usize| {
            for _ in 0..n {
                m.advance(1.0 / 60.0);
                assert!((-0.02..=1.02).contains(&m.width), "{}", m.width);
            }
        };
        m.open = true;
        advance(&mut m, 6);
        assert!(m.width > 0.05 && m.width < 1.0);
        m.open = false;
        advance(&mut m, 3);
        m.open = true;
        advance(&mut m, 90);
        assert_eq!((m.width, m.name(6).0), (1.0, 1.0));
        m.open = false;
        advance(&mut m, 90);
        assert_eq!((m.width, m.name(0).0), (0.0, 0.0));
    }
}
