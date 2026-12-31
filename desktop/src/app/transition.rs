//! Interface motion: cascading page changes, dialogs that open and
//! close and highlights that slide.
//!
//! Pages do not know they are being animated. They draw as usual and,
//! while the change lasts, the shapes of the frame are moved and faded,
//! card by card, with the ones of the previous page leaving on top.

use eframe::egui::{self, emath::TSTransform, epaint::ClippedShape, layers::ShapeIdx, vec2, Color32, Id, LayerId, Pos2, Rect, Shape, TextureId, Vec2};
use std::sync::Arc;

/// Duration of the old page leaving, of each card entering and of the whole cascade.
const EXIT: f32 = 0.13;
const ENTRANCE: f32 = 0.34;
const CASCADE: f32 = 0.17;
const WAIT: f32 = 0.07;

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Page,
    TopBar,
}

/// Holds the images (icons) of a stored drawing: without this, egui frees the ones
/// the new page does not use, and they would vanish halfway through the exit.
struct ImageRefs(egui::Context, Vec<TextureId>);

impl ImageRefs {
    fn hold<'a>(ctx: &egui::Context, shapes: impl Iterator<Item = &'a ClippedShape>) -> Self {
        fn merge(s: &Shape, ids: &mut Vec<TextureId>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| merge(s, ids)),
                s => ids.push(s.texture_id()),
            }
        }
        let mut ids = Vec::new();
        shapes.for_each(|f| merge(&f.shape, &mut ids));
        let manager = ctx.tex_manager();
        let mut manager = manager.write();
        ids.retain(|id| *id != TextureId::default() && manager.meta(*id).is_some());
        ids.iter().for_each(|id| manager.retain(*id));
        ImageRefs(ctx.clone(), ids)
    }
}

impl Drop for ImageRefs {
    fn drop(&mut self) {
        let manager = self.0.tex_manager();
        let mut manager = manager.write();
        self.1.iter().for_each(|id| manager.free(*id));
    }
}

fn animate_key() -> Id {
    Id::NULL.with("animations")
}

/// User preference: with animations off, everything goes straight to the end.
pub fn animate(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(animate_key())).unwrap_or(true)
}

pub fn enable_animations(ctx: &egui::Context, yes: bool) {
    ctx.data_mut(|d| d.insert_temp(animate_key(), yes));
}

struct Swap {
    home: f64,
    /// Direction of the movement: the new page comes from that side.
    dir: Vec2,
    /// Only what is inside moves (e.g. below the Dashboard tabs).
    area: Rect,
    /// The last frame of the old page: `[page, header]`.
    before: [Vec<ClippedShape>; 2],
    _images: ImageRefs,
}

#[derive(Default)]
pub struct Transition {
    ctx: egui::Context,
    now: f64,
    last: [Vec<ClippedShape>; 2],
    swap: Option<Swap>,
}

impl Transition {
    pub fn frame(&mut self, ctx: &egui::Context) {
        self.ctx = ctx.clone();
        self.now = ctx.input(|i| i.time);
        if self.swap.as_ref().is_some_and(|t| self.now - t.home > (WAIT + CASCADE + ENTRANCE) as f64) {
            self.swap = None;
        }
        if self.swap.is_some() {
            ctx.request_repaint();
        }
    }

    pub fn start(&mut self, dir: Vec2, area: Rect) {
        if !animate(&self.ctx) {
            return;
        }
        let _images = ImageRefs::hold(&self.ctx, self.last.iter().flatten());
        self.swap = Some(Swap { home: self.now, dir, area, before: self.last.clone(), _images });
    }

    #[cfg(test)]
    pub fn moving(&self) -> bool {
        self.swap.is_some()
    }

    /// Called after drawing: animates what entered the layer from `since` on.
    pub fn apply(&mut self, ctx: &egui::Context, layer: LayerId, since: ShapeIdx, window: Rect, part: Phase) {
        let incoming: Vec<ClippedShape> = ctx.graphics_mut(|g| g.entry(layer).all_entries().skip(since.0).cloned().collect());
        if let Some(t) = &self.swap {
            ctx.request_repaint();
            let time = (self.now - t.home) as f32;
            let before = &t.before[part as usize];
            ctx.graphics_mut(|g| {
                let list = g.entry(layer);
                let mut stopped = Vec::new();
                for group in group_layers(&incoming, if part == Phase::Page { t.area } else { Rect::EVERYTHING }) {
                    // What did not change between the pages stays in place.
                    if group.items.iter().all(|(i, r)| contains(before, &incoming[*i], *r)) {
                        stopped.extend(group.items);
                        continue;
                    }
                    let (transform, alpha) = entrance(t.dir, time, &group, window, part);
                    for (i, _) in group.items {
                        list.mutate_shape(ShapeIdx(since.0 + i), |s| mover(s, transform, alpha, window));
                    }
                }
                let k = time / EXIT;
                if k < 1.0 {
                    let area = if part == Phase::Page { t.area } else { Rect::EVERYTHING };
                    let transform = TSTransform::from_translation(-t.dir * 18.0 * k * k);
                    for old in before {
                        let r = old.shape.visual_bounding_rect();
                        // `inside` first: an empty text field has no size, and
                        // egui aborts the app when comparing positions that do not exist.
                        if !inside(area, r, old.clip_rect) || stopped.iter().any(|(i, q)| *q == r && incoming[*i] == *old) {
                            continue;
                        }
                        let mut s = old.clone();
                        mover(&mut s, transform, 1.0 - k, window);
                        let place = list.add(s.clip_rect, Shape::Noop);
                        list.mutate_shape(place, |new| *new = s);
                    }
                }
            });
        }
        self.last[part as usize] = incoming;
    }
}

struct Group {
    boxed: Rect,
    card: bool,
    items: Vec<(usize, Rect)>,
}

fn inside(area: Rect, r: Rect, clip: Rect) -> bool {
    let visible = r.intersect(clip);
    r.is_finite() && visible.is_finite() && visible.width() >= 0.0 && visible.height() >= 0.0 && area.expand(0.5).contains_rect(visible)
}

/// Joins each card with what was drawn on top of it, so they move as one piece.
fn group_layers(shapes: &[ClippedShape], area: Rect) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (i, s) in shapes.iter().enumerate() {
        let r = s.shape.visual_bounding_rect();
        if !inside(area, r, s.clip_rect) {
            continue;
        }
        if let Some(g) = groups.iter_mut().find(|g| g.card && g.boxed.contains(r.center())) {
            g.items.push((i, r));
        } else {
            groups.push(Group { boxed: r, card: r.width() >= 150.0 && r.height() >= 40.0, items: vec![(i, r)] });
        }
    }
    groups
}

fn contains(shapes: &[ClippedShape], s: &ClippedShape, r: Rect) -> bool {
    shapes.iter().any(|f| {
        let q = f.shape.visual_bounding_rect();
        q.is_finite() && f.clip_rect == s.clip_rect && q == r && f.shape == s.shape
    })
}

fn entrance(dir: Vec2, time: f32, g: &Group, window: Rect, part: Phase) -> (TSTransform, f32) {
    let c = g.boxed.center();
    let queue = if part == Phase::TopBar {
        0.0
    } else {
        let y = ((g.boxed.top() - window.top()) / window.height().max(1.0)).clamp(0.0, 1.0);
        let x = ((c.x - window.left()) / window.width().max(1.0)).clamp(0.0, 1.0);
        0.7 * y + 0.3 * x
    };
    let k = ((time - WAIT - queue * CASCADE) / ENTRANCE).clamp(0.0, 1.0);
    let far = if part == Phase::TopBar { 14.0 } else { 34.0 };
    let walks = 1.0 - overshoot(k);
    let scale = if g.card { 1.0 - 0.035 * walks } else { 1.0 };
    let middle = c.to_vec2();
    let t = TSTransform::new(middle * (1.0 - scale) + dir * far * walks, scale);
    (t, ease_out((k * 1.7).min(1.0)))
}

/// Arrives, goes slightly past the place and comes back.
pub fn overshoot(k: f32) -> f32 {
    const S: f32 = 1.1;
    let k = k - 1.0;
    1.0 + (S + 1.0) * k * k * k + S * k * k
}

pub fn ease_out(k: f32) -> f32 {
    1.0 - (1.0 - k).powi(3)
}

fn mover(s: &mut ClippedShape, t: TSTransform, alpha: f32, window: Rect) {
    if t != TSTransform::IDENTITY {
        // The clip moves along, without leaving the page area.
        s.clip_rect = t.mul_rect(s.clip_rect).intersect(window);
        s.transform_after_tessellation = t * s.transform_after_tessellation;
    }
    if alpha < 1.0 {
        erase(&mut s.shape, alpha.max(0.0));
    }
}

fn erase(s: &mut Shape, alpha: f32) {
    match s {
        Shape::Vec(v) => v.iter_mut().for_each(|s| erase(s, alpha)),
        Shape::Text(t) => t.opacity_factor *= alpha,
        s => egui::epaint::shape_transform::adjust_colors(s, move |c| {
            if *c != Color32::PLACEHOLDER {
                *c = c.gamma_multiply(alpha);
            }
        }),
    }
}

// ---------------------------------------------------------------------- dialogs

/// The last drawing of the open dialog, so it can leave with motion.
type Snapshot = Option<Arc<(Id, Vec<ClippedShape>)>>;

fn sort_key() -> Id {
    Id::NULL.with("dialog")
}

/// Called by `modal` after drawing: it grows on opening. Item 0 is the dark backdrop.
pub fn open_modal(ctx: &egui::Context, layer: LayerId, frame: Rect) {
    // In the first frame egui only measures, and the dialog has no size yet.
    if !frame.is_finite() || !frame.is_positive() || !animate(ctx) {
        return;
    }
    let shot: Vec<ClippedShape> = ctx.graphics_mut(|g| g.entry(layer).all_entries().cloned().collect());
    ctx.data_mut(|d| d.insert_temp::<Snapshot>(sort_key(), Some(Arc::new((layer.id, shot)))));
    let (now, frame_no) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let id = layer.id.with("opened");
    let (home, _) = ctx.data(|d| d.get_temp::<(f64, u64)>(id)).filter(|(_, n)| n + 2 >= frame_no).unwrap_or((now, frame_no));
    ctx.data_mut(|d| d.insert_temp(id, (home, frame_no)));
    let k = (now - home) as f32 / 0.24;
    if k < 1.0 {
        let t = growth(frame.center(), 0.92 + 0.08 * overshoot(k), 14.0 * (1.0 - ease_out(k)));
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let end = list.next_idx();
            if end.0 > 1 {
                list.transform_after_rounding_range(ShapeIdx(1), end, t);
            }
        });
        ctx.request_repaint();
    }
}

fn growth(middle: Pos2, scale: f32, goes_down: f32) -> TSTransform {
    TSTransform::new(middle.to_vec2() * (1.0 - scale) + vec2(0.0, goes_down), scale)
}

/// The dialog that was just closed, fading away.
#[derive(Default)]
pub struct Leaving(Option<(f64, Arc<(Id, Vec<ClippedShape>)>, ImageRefs)>);

impl Leaving {
    /// `draw` shows the current dialog, if there is one.
    pub fn track(&mut self, ctx: &egui::Context, draw: impl FnOnce()) {
        let before = ctx.data_mut(|d| d.remove_temp::<Snapshot>(sort_key())).flatten();
        draw();
        let after = ctx.data(|d| d.get_temp::<Snapshot>(sort_key())).flatten();
        let now = ctx.input(|i| i.time);
        if let Some(f) = before.filter(|a| after.as_ref().is_none_or(|d| d.0 != a.0)) {
            let images = ImageRefs::hold(ctx, f.1.iter());
            self.0 = Some((now, f, images));
        }
        let Some((home, shot, _)) = &self.0 else { return };
        let k = (now - home) as f32 / 0.14;
        ctx.request_repaint();
        if k >= 1.0 {
            self.0 = None;
            return;
        }
        let boxed = shot.1.get(1).map(|s| s.shape.visual_bounding_rect()).filter(|r| r.is_finite());
        let middle = boxed.unwrap_or(ctx.content_rect()).center();
        let t = growth(middle, 1.0 - 0.05 * k, 8.0 * k);
        ctx.graphics_mut(|g| {
            let list = g.entry(LayerId::new(egui::Order::Foreground, sort_key()));
            for (i, s) in shot.1.iter().enumerate() {
                let mut s = s.clone();
                mover(&mut s, if i == 0 { TSTransform::IDENTITY } else { t }, 1.0 - k, Rect::EVERYTHING);
                let place = list.add(s.clip_rect, Shape::Noop);
                list.mutate_shape(place, |new| *new = s);
            }
        });
    }
}

// ---------------------------------------------------------------------- highlights

const SLIDE: f32 = 0.26;

/// Where a segment going from `from` to `target` is after `t` seconds. It travels
/// whole: it stretches only a little on the way, no matter how far it goes.
fn segment(from: (f32, f32), target: (f32, f32), t: f32) -> (f32, f32) {
    let k = (t / SLIDE).clamp(0.0, 1.0);
    let smooth = k * k * (3.0 - 2.0 * k);
    let walks = smooth + (ease_out(k) - smooth) * 0.6;
    let (a, b) = (egui::lerp(from.0..=target.0, walks), egui::lerp(from.1..=target.1, walks));
    let far = (target.0 + target.1 - from.0 - from.1) / 2.0;
    let stretch = (far.abs() * 0.12).min((b - a) * 0.22) * (k * std::f32::consts::PI).sin();
    // the extra tip lags behind
    if far > 0.0 { (a - stretch, b) } else { (a, b + stretch) }
}

/// A highlight (start, end) that slides to its target.
pub fn slide(ctx: &egui::Context, id: Id, target: (f32, f32)) -> (f32, f32) {
    if !animate(ctx) {
        return target;
    }
    #[derive(Clone, Copy)]
    struct State {
        from: (f32, f32),
        target: (f32, f32),
        home: f64,
    }
    let now = ctx.input(|i| i.time);
    let mut e = ctx.data(|d| d.get_temp(id)).unwrap_or(State { from: target, target, home: now - 1.0 });
    let place = |e: &State| segment(e.from, e.target, (now - e.home) as f32);
    if e.target != target {
        e = State { from: place(&e), target, home: now };
    }
    ctx.data_mut(|d| d.insert_temp(id, e));
    if now - e.home < SLIDE as f64 {
        ctx.request_repaint();
    }
    place(&e)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From Exchange to Settings the highlight used to become a bar over the whole menu.
    #[test]
    fn highlight_does_not_become_a_bar_on_long_jumps() {
        for (from, target) in [((276.0, 316.0), (653.0, 693.0)), ((653.0, 693.0), (0.0, 40.0)), ((46.0, 86.0), (92.0, 132.0))] {
            assert_eq!(segment(from, target, 0.0), from);
            assert_eq!(segment(from, target, 1.0), target);
            let mut before = from.0;
            for q in 0..=30 {
                let (a, b) = segment(from, target, q as f32 / 30.0 * SLIDE);
                assert!((39.9..=49.0).contains(&(b - a)), "tamanho {} no quadro {q}", b - a);
                assert!(if target.0 > from.0 { a >= before - 5.0 } else { a <= before + 0.1 }, "voltou no quadro {q}");
                before = a;
            }
        }
    }
}
