//! The mascot: mood according to the money, entrance with a hop and continuous motion.
//!
//! The body is a mesh that sways, stretches and squashes all the time, so the motion is as
//! smooth as the screen. The face comes from the expression sheets (assets/mascot/face-*.png):
//! 16 frames in 4 × 4 with an identical body, where only eyes, eyebrows and mouth change.

use eframe::egui::{self, pos2, vec2, Color32, Image, ImageSource, Mesh, Pos2, Rect, Stroke, TextureId, Ui};
pub use buckme_core::mood::Mood;
use std::f32::consts::TAU;

fn face(mood: Mood) -> ImageSource<'static> {
    match mood {
        Mood::Sad => egui::include_image!("../../assets/mascot/face-sad.png"),
        Mood::Grumpy => egui::include_image!("../../assets/mascot/face-grumpy.png"),
        Mood::Happy => egui::include_image!("../../assets/mascot/face-happy.png"),
        Mood::Rich => egui::include_image!("../../assets/mascot/face-rich.png"),
    }
}

/// Only the face, in a small circle.
pub fn little_face(ui: &Ui, middle: Pos2, radius: f32, mood: Mood, backdrop: Color32) {
    ui.painter().circle_filled(middle, radius, backdrop);
    // the face inside the first frame of the sheet
    let uv = Rect::from_min_size(pos2(0.0193, 0.0464), vec2(0.2273, 0.2273));
    Image::new(face(mood)).show_loading_spinner(false).uv(uv).corner_radius(radius).paint_at(ui, Rect::from_center_size(middle, vec2(radius, radius) * 2.0));
}

/// End of the entrance, in seconds.
const ENTRANCE: f32 = 1.1;

/// Body shape at a given moment. All in fractions of its height, with the feet still.
#[derive(Clone, Copy, Debug)]
struct Pose {
    /// How far the top goes sideways.
    tilt: f32,
    /// Relative height; the width compensates, like rubber.
    stretch: f32,
    /// Distance from the ground (negative: still below it).
    rise: f32,
}

impl Pose {
    fn em(mood: Mood, t: f32) -> Pose {
        let wave = |period: f32, phase: f32| ((t / period + phase) * TAU).sin();
        let mut p = match mood {
            Mood::Sad => Pose { tilt: 0.022 * wave(5.2, 0.0), stretch: 0.985 + 0.02 * wave(3.6, 0.0), rise: 0.0 },
            Mood::Grumpy => {
                // from time to time it shakes its head
                let c = (t - ENTRANCE).max(0.0) % 5.5;
                let no = if (2.6..3.9).contains(&c) { ((c - 2.6) / 1.3 * TAU / 2.0).sin() * ((c - 2.6) / 0.43 * TAU).sin() } else { 0.0 };
                Pose { tilt: 0.012 * wave(4.4, 0.0) + 0.075 * no, stretch: 1.0 + 0.016 * wave(1.9, 0.0), rise: 0.0 }
            }
            Mood::Happy => {
                // dance: a hop to each side
                let step = wave(1.3, 0.0);
                Pose { tilt: 0.085 * step, stretch: 0.985 + 0.045 * (step * step), rise: 0.035 * step * step }
            }
            Mood::Rich => Pose { tilt: 0.04 * wave(3.8, 0.0), stretch: 1.0 + 0.018 * wave(1.9, 0.2), rise: 0.0 },
        };
        // Entrance: leaves the ground stretched, jumps, squashes on landing and settles like a spring.
        const JUMP: f32 = 0.5;
        let settle = ((t - JUMP) / (ENTRANCE - JUMP)).clamp(0.0, 1.0);
        p.tilt *= settle;
        p.rise *= settle;
        p.stretch = 1.0 + (p.stretch - 1.0) * settle;
        if t < JUMP {
            let k = t / JUMP;
            // parabola that starts 1.1 below the ground, goes 0.2 above it and returns to 0
            p.rise = if k < 0.62 { -1.1 + 1.3 * (1.0 - (1.0 - k / 0.62).powi(2)) } else { 0.2 * (1.0 - ((k - 0.62) / 0.38).powi(2)) };
            p.stretch = 1.0 + 0.16 * (k * TAU / 2.0).sin();
        } else {
            let m = t - JUMP;
            p.stretch -= 0.3 * (-6.5 * m).exp() * (13.0 * m).sin();
        }
        p
    }
}

/// Size of the coins and notes during the entrance: they grow, overshoot a bit and come back.
fn springs(t: f32) -> f32 {
    let t = t - 0.3;
    if t <= 0.0 { 0.0 } else { 1.0 - (-9.0 * t).exp() * (12.0 * t).cos() }
}

/// `uv` rectangle of the texture, with `f` taking (x, height) from 0..1 to the screen.
fn mesh_of(picture: TextureId, uv: Rect, f: impl Fn(f32, f32) -> Pos2) -> Mesh {
    const N: u32 = 12;
    let mut m = Mesh::with_texture(picture);
    for j in 0..=N {
        for i in 0..=N {
            let (x, y) = (i as f32 / N as f32, j as f32 / N as f32);
            m.vertices.push(egui::epaint::Vertex { pos: f(x, 1.0 - y), uv: uv.lerp_inside(vec2(x, y)), color: Color32::WHITE });
            if i < N && j < N {
                let a = j * (N + 1) + i;
                m.indices.extend([a, a + 1, a + N + 1, a + 1, a + N + 2, a + N + 1]);
            }
        }
    }
    m
}

/// Cell `n` of a 4 × 4 sheet, half a point inwards so it does not pick the color of its neighbor.
fn cell(n: u32, side: f32) -> Rect {
    Rect::from_min_size(pos2((n % 4) as f32, (n / 4) as f32) * 0.25, vec2(0.25, 0.25)).shrink(0.5 / side.max(1.0))
}

/// Where the body sits in each cell of the face sheets.
const FEET: f32 = 247.0 / 256.0;
const HEIGHT: f32 = 221.0 / 256.0;
const MIDDLE: f32 = 135.0 / 256.0;

/// Animated mascot, with its feet near the bottom of `area`.
pub fn mascot(ui: &Ui, area: Rect, mood: Mood) {
    // The entrance plays again when the mood changes or when coming back to the page.
    let ctx = ui.ctx();
    let (now, focused_id) = ctx.input(|i| (i.time, i.viewport().focused.unwrap_or(true)));
    let screen = ctx.cumulative_frame_nr();
    let id = ui.scope_id().with("mascot");
    let home = ctx.data_mut(|d| {
        let e = d.get_temp_mut_or_insert_with(id, || (mood, now, screen));
        if e.0 != mood || screen > e.2 + 1 {
            *e = (mood, now, screen);
        }
        e.2 = screen;
        e.1
    });
    // Without animations it stands still, already in place.
    let walks = super::transition::animate(ctx);
    let t = if walks { (now - home) as f32 } else { ENTRANCE + 1.0 };
    let load = |img: ImageSource<'static>| match Image::new(img).load_for_size(ctx, area.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture),
        _ => None,
    };
    let (Some(face), Some(cash_amount)) = (load(face(mood)), load(egui::include_image!("../../assets/mascot/money.png"))) else {
        // still loading: the entrance only starts when it can be seen
        ctx.data_mut(|d| d.remove::<(Mood, f64, u64)>(id));
        return;
    };

    // Body height and the ground point under it.
    let h = area.height() * if mood == Mood::Rich { 0.70 } else { 0.76 };
    let pe = pos2(area.center().x - h * if mood == Mood::Happy { 0.1 } else { 0.0 }, area.bottom() - h * 0.09);
    let pt = ui.painter();
    // Static money drawing: 2 × 2 cell, width and base position in body heights.
    let decoration = |n: u32, width: f32, x: f32, y: f32| {
        let k = springs(t);
        let base = pe + vec2(x, y) * h;
        let r = Rect::from_min_max(base - vec2(width / 2.0, width) * h * k, base + vec2(width / 2.0 * h * k, 0.0));
        let uv = Rect::from_min_size(pos2((n % 2) as f32, (n / 2) as f32) * 0.5, vec2(0.5, 0.5));
        pt.image(cash_amount.id, r, uv, Color32::WHITE);
    };

    let p = Pose::em(mood, t);
    if mood == Mood::Rich {
        decoration(2, 1.0, -0.42, -0.02);
        decoration(2, 1.0, 0.50, -0.02);
    }
    // The shadow shrinks when it goes up.
    let near = (1.0 - p.rise.abs() * 2.2).clamp(0.0, 1.0);
    pt.add(egui::epaint::EllipseShape::filled(pe + vec2(0.02, 0.01) * h, vec2(0.36, 0.045) * h * (0.6 + 0.4 * near), Color32::from_black_alpha((38.0 * near) as u8)));

    // The higher the point, the more it leans and the later: the stem of the "b" lags behind.
    let tilt: Vec<f32> = (0..=24).map(|i| Pose::em(mood, (t - i as f32 / 24.0 * 0.13).max(0.0)).tilt).collect();
    let cel = h / HEIGHT;
    let point = |x: f32, y: f32| {
        let (u, v) = ((x - MIDDLE) * cel, (y - (1.0 - FEET)) * cel);
        let alt = (v / h).max(0.0);
        let i = tilt[((alt * 24.0) as usize).min(24)] * (1.0 - (alt * 24.0).fract()) + tilt[((alt * 24.0) as usize + 1).min(24)] * (alt * 24.0).fract();
        pe + vec2(u / p.stretch.sqrt() + i * alt.powf(1.2) * h, -v * p.stretch - p.rise * h)
    };
    // While it leaves the ground, the lower part does not show yet.
    let body = if p.rise < 0.0 { pt.with_clip_rect(pt.clip_rect().intersect(Rect::everything_above(pe.y + 0.03 * h))) } else { pt.clone() };
    body.add(mesh_of(face.id, cell(mood.frame(t - ENTRANCE), face.size.x), point));

    match mood {
        Mood::Sad => decoration(0, 0.34, 0.40, 0.12),
        Mood::Happy => decoration(1, 0.52, 0.55, 0.10),
        Mood::Rich => {
            decoration(3, 0.50, -0.56, 0.10);
            decoration(1, 0.32, 0.72, 0.10);
            smoke(pt, point(CIGAR.0, CIGAR.1), h, t);
        }
        Mood::Grumpy => {}
    }

    // Still when the window is in the background, so the computer does no useless work.
    if walks && (focused_id || t < ENTRANCE) {
        ctx.request_repaint_after(std::time::Duration::from_millis(if t < ENTRANCE { 10 } else { 25 }));
    }
}

/// Thread of smoke that rises from the tip of the cigar and fades.
fn smoke(pt: &egui::Painter, tip: Pos2, h: f32, t: f32) {
    let strength = ((t - ENTRANCE) / 0.8).clamp(0.0, 1.0);
    const N: usize = 28;
    let em = |i: usize| {
        let k = i as f32 / N as f32;
        tip + vec2((k * 9.0 - t * 2.4).sin() * 0.05 * k.sqrt() + 0.05 * k, -0.62 * k) * h
    };
    for i in 0..N {
        let k = i as f32 / N as f32;
        let color = Color32::from_rgb(0xf4, 0xf1, 0xf8).gamma_multiply(strength * 0.95 * (1.0 - k) * (k * 8.0).min(1.0));
        pt.line_segment([em(i), em(i + 1)], Stroke::new(h * (0.022 + 0.03 * k), color));
    }
}

/// Tip of the cigar in the face cell (x, height).
const CIGAR: (f32, f32) = (0.97, 0.215);

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [Mood; 4] = [Mood::Sad, Mood::Grumpy, Mood::Happy, Mood::Rich];

    /// Between two frames at 40 per second nothing can visibly jump.
    #[test]
    fn motion_is_continuous_and_never_stops() {
        for h in EVERY {
            let poses: Vec<Pose> = (0..1200).map(|i| Pose::em(h, i as f32 * 0.025)).collect();
            assert!(poses[0].rise < -1.0, "starts below the floor");
            for (i, w) in poses.windows(2).enumerate() {
                let (di, from, ds) = (w[1].tilt - w[0].tilt, w[1].stretch - w[0].stretch, w[1].rise - w[0].rise);
                let entering = i < 48;
                assert!(di.abs() < 0.04 && from.abs() < 0.09 && ds.abs() < if entering { 0.25 } else { 0.02 }, "{h:?} jumps at {i}: {w:?}");
                assert!(entering || w[1].rise >= 0.0);
            }
            for j in poses[48..].chunks(20) {
                assert!(j.iter().any(|p| (p.stretch - j[0].stretch).abs() + (p.tilt - j[0].tilt).abs() > 0.002), "{h:?} stopped");
            }
        }
    }
}
