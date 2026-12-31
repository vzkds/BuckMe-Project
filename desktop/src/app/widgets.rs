#![allow(deprecated)] // Id::new: the replacement in egui 0.38 does not cover hashed ids yet
//! Visual components: buttons, cards, tabs, search, paginated table and dialogs.

use super::theme::*;
use super::transition::{open_modal, slide};
use crate::t;
use buckme_core::i18n::tr;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Label, Layout, Margin, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2,
};

// ---------------------------------------------------------------------- measures

/// Measures that change with the window size (like media queries).
#[derive(Clone, Copy, Default)]
pub struct Lay {
    pub w: f32,
    pub h: f32,
}

impl Lay {
    /// Width below ~1170 px: smaller spacing and fonts.
    pub fn compact(&self) -> bool {
        self.w < 1170.0
    }
    /// Short window (≤ 780 px).
    pub fn short(&self) -> bool {
        self.h <= 780.0
    }
    /// Very short window (≤ 740 px).
    pub fn tiny(&self) -> bool {
        self.h <= 740.0
    }
    pub fn vw(&self, f: f32) -> f32 {
        self.w * f / 100.0
    }
    pub fn vh(&self, f: f32) -> f32 {
        self.h * f / 100.0
    }
    pub fn pad(&self) -> f32 {
        if self.w < 1140.0 {
            14.0
        } else {
            26.0
        }
    }
    pub fn gap(&self) -> f32 {
        if self.w < 1140.0 {
            12.0
        } else {
            16.0
        }
    }
    pub fn header_h(&self) -> f32 {
        if self.short() {
            58.0
        } else {
            74.0
        }
    }
}

// ---------------------------------------------------------------------- helpers

pub fn child(ui: &mut Ui, rect: Rect, layout: Layout) -> Ui {
    let mut c = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    c.set_clip_rect(rect.intersect(ui.clip_rect()));
    c
}

pub fn top_down(ui: &mut Ui, rect: Rect) -> Ui {
    child(ui, rect, Layout::top_down(Align::Min))
}

/// Splits a strip into weighted columns with a gap between them.
pub fn split_cols(rect: Rect, weights: &[f32], gap: f32) -> Vec<Rect> {
    let total: f32 = weights.iter().sum();
    let free = rect.width() - gap * (weights.len().saturating_sub(1)) as f32;
    let mut x = rect.left();
    weights
        .iter()
        .map(|w| {
            let cw = free * w / total;
            let r = Rect::from_min_size(pos2(x, rect.top()), vec2(cw, rect.height()));
            x += cw + gap;
            r
        })
        .collect()
}

/// Reserves a full-width strip of the requested height.
pub fn take_row(ui: &mut Ui, h: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    r
}

pub fn card_bg(ui: &Ui, rect: Rect, fill: Color32, stroke: Stroke) {
    ui.painter().rect(rect, CornerRadius::same(16), fill, stroke, StrokeKind::Inside);
}

pub fn card(ui: &Ui, rect: Rect) {
    let p = pal(ui);
    card_bg(ui, rect, p.card, Stroke::new(1.0, p.line));
}

/// Rounded rectangle with color (and texture) per point and a soft edge.
fn mesh_of(rect: Rect, radius: f32, tex: egui::TextureId, color: impl Fn(Pos2) -> Color32, uv: impl Fn(Pos2) -> Pos2) -> egui::Mesh {
    const N: u32 = 10;
    let mut m = egui::Mesh::with_texture(tex);
    let mut v = |p: Pos2, c: Color32| m.vertices.push(egui::epaint::Vertex { pos: p, uv: uv(p), color: c });
    v(rect.center(), color(rect.center()));
    let r = rect.shrink(radius);
    for (k, c) in [r.right_bottom(), r.left_bottom(), r.left_top(), r.right_top()].into_iter().enumerate() {
        for i in 0..=N {
            let n = Vec2::angled((k as f32 + i as f32 / N as f32) * std::f32::consts::FRAC_PI_2);
            let p = c + n * (radius - 0.5);
            v(p, color(p));
            v(p + n, Color32::TRANSPARENT);
        }
    }
    let total = 4 * (N + 1);
    for i in 0..total {
        let (a, b) = (1 + 2 * i, 1 + 2 * ((i + 1) % total));
        m.add_triangle(0, a, b);
        m.add_triangle(a, a + 1, b + 1);
        m.add_triangle(a, b + 1, b);
    }
    m
}

/// BuckMe card: violet → magenta gradient with the giant "b" cut off on one side.
pub fn hero_card(ui: &Ui, rect: Rect, b_on_the_left: bool) {
    let mix = |p: Pos2| {
        let t = 0.3 * (p.x - rect.left()) / rect.width() + 0.7 * (p.y - rect.top()) / rect.height();
        CARD_FROM.lerp_to_gamma(CARD_TO, t.clamp(0.0, 1.0))
    };
    ui.painter().add(mesh_of(rect, 16.0, egui::TextureId::default(), mix, |_| egui::epaint::WHITE_UV));
    let side = if b_on_the_left { rect.height() * 1.16 } else { (rect.height() * 1.16).min(rect.width() * 0.62) };
    let corner = if b_on_the_left {
        pos2(rect.left() - side * 0.16, rect.top() + rect.height() * 0.13)
    } else {
        pos2(rect.right() - side * 0.74, rect.bottom() - side * 0.86)
    };
    let b = Rect::from_min_size(corner, Vec2::splat(side));
    if let Ok(egui::load::TexturePoll::Ready { texture }) = egui::Image::new(Icon::LogoB.source()).load_for_size(ui.ctx(), b.size()) {
        let color = CARD_B.gamma_multiply(if b_on_the_left { 0.6 } else { 0.38 });
        ui.painter().add(mesh_of(rect, 16.0, texture.id, |_| color, |p| pos2((p.x - b.left()) / side, (p.y - b.top()) / side)));
    }
}

/// Round icon of the game: dark disc with a ring that shows the filled part (0 to 1).
pub fn ring(ui: &Ui, middle: Pos2, radius: f32, icon: Icon, color: Color32, part: f32) {
    let pt = ui.painter();
    let thick = radius * 0.17;
    pt.circle_filled(middle, radius, DISC_EDGE);
    pt.circle_filled(middle, radius - 1.0, TRACK);
    pt.circle_filled(middle, radius - 1.0 - thick * 1.35, DISC);
    let part = part.clamp(0.0, 1.0);
    if part > 0.004 {
        let r = radius - 1.0 - thick * 0.68;
        let slack = 0.05;
        let (from, until_date) = (slack, (part * std::f32::consts::TAU - slack).max(slack + 0.06));
        let n = 2 + (part * 60.0) as usize;
        let pts = (0..=n)
            .map(|i| middle + Vec2::angled(from + (until_date - from) * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2) * r)
            .collect();
        pt.add(egui::Shape::line(pts, Stroke::new(thick, color)));
    }
    paint_icon(ui, icon, Rect::from_center_size(middle, Vec2::splat(radius * 1.02)), color);
}

/// Outlined pill, like "Checking Account" in the game. Returns the used area.
pub fn pill(ui: &Ui, pos: Pos2, anchor: Align2, icon: Option<Icon>, text: &str, color: Color32) -> Rect {
    let g = galley(ui, text, 12.5, 560.0, color);
    let ic = if icon.is_some() { 20.0 } else { 0.0 };
    let r = anchor.anchor_size(pos, vec2(g.size().x + ic + 22.0, 26.0));
    ui.painter().rect_stroke(r, CornerRadius::same(13), Stroke::new(1.3, color), StrokeKind::Inside);
    if let Some(i) = icon {
        paint_icon(ui, i, Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), Vec2::splat(15.0)), color);
    }
    ui.painter().galley(pos2(r.left() + 11.0 + ic, r.center().y - g.size().y / 2.0), g, color);
    r
}

pub fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.5, color);
}

pub fn hline(ui: &Ui, y: f32, x0: f32, x1: f32) {
    ui.painter().hline(x0..=x1, y, Stroke::new(1.0, pal(ui).line));
}

// ---------------------------------------------------------------------- buttons

#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Default,
    Primary,
    Danger,
    White,
    Glass,
    Inc,
    Out,
    Transfer,
    Link,
}

pub struct ActionButton<'a> {
    style: Btn,
    icon: Option<Icon>,
    text: &'a str,
    h: f32,
    w: Option<f32>,
    font: f32,
    pad: f32,
    show_icon: bool,
    enabled: bool,
}

impl<'a> ActionButton<'a> {
    pub fn new(style: Btn, text: &'a str) -> Self {
        let link = style == Btn::Link;
        ActionButton {
            style,
            icon: None,
            text,
            h: if link { 26.0 } else { 36.0 },
            w: None,
            font: if link { 12.0 } else { 13.0 },
            pad: if link { 5.0 } else { 12.0 },
            show_icon: true,
            enabled: true,
        }
    }
    pub fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn h(mut self, h: f32) -> Self {
        self.h = h;
        self
    }
    pub fn w(mut self, w: f32) -> Self {
        self.w = Some(w);
        self
    }
    pub fn font(mut self, f: f32) -> Self {
        self.font = f;
        self
    }
    pub fn pad(mut self, p: f32) -> Self {
        self.pad = p;
        self
    }
    /// Hides the icon (narrow screens).
    pub fn show_icon(mut self, s: bool) -> Self {
        self.show_icon = s;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let p = pal(ui);
        let weight = if self.style == Btn::Link { 550.0 } else { 560.0 };
        let galley = galley(ui, self.text, self.font, weight, Color32::WHITE);
        let icon_sz = if self.style == Btn::Link { 14.0 } else { 16.0 };
        let gap = 6.0;
        let icon = self.icon.filter(|_| self.show_icon);
        let link_trailing = self.style == Btn::Link && icon == Some(Icon::ChevronRight);
        let content_w = galley.size().x + icon.map_or(0.0, |_| icon_sz + gap);
        let width = self.w.unwrap_or(content_w + self.pad * 2.0);
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(vec2(width, self.h), sense);
        let (enabled, label) = (self.enabled, self.text.to_string());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label.clone()));
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let hov = self.enabled && resp.hovered();
        let down = self.enabled && resp.is_pointer_button_down_on();
        let (mut bg, mut border, mut fg) = match self.style {
            Btn::Default => (if hov { p.tint } else { p.card }, Some(p.brand), p.brand),
            Btn::Primary => (if hov { p.accent_hover } else { p.accent }, None, p.on_accent),
            Btn::Danger => (if hov { DANGER_HOVER } else { DANGER }, None, Color32::WHITE),
            Btn::White => (if hov { WHITE_BUTTON_HOVER } else { Color32::WHITE }, None, CARD_FROM),
            Btn::Glass => (
                Color32::from_white_alpha(if hov { 50 } else { 18 }),
                Some(Color32::from_white_alpha(96)),
                Color32::WHITE,
            ),
            Btn::Inc => (p.positive, hov.then_some(p.good), p.good),
            Btn::Out => (p.negative, hov.then_some(p.bad), p.bad),
            Btn::Transfer => (p.tint, hov.then_some(p.brand), p.brand),
            Btn::Link => (if hov { p.soft } else { Color32::TRANSPARENT }, None, p.brand),
        };
        if !self.enabled {
            bg = bg.gamma_multiply(0.5);
            fg = fg.gamma_multiply(0.45);
            border = border.map(|b| b.gamma_multiply(0.5));
        }
        let r = if down { rect.shrink(0.6) } else { rect };
        ui.painter().rect(
            r,
            CornerRadius::same(8),
            bg,
            border.map_or(Stroke::NONE, |c| Stroke::new(1.2, c)),
            StrokeKind::Inside,
        );
        let mut x = if self.w.is_some() { rect.center().x - content_w / 2.0 } else { rect.left() + self.pad };
        let cy = rect.center().y;
        if let (Some(i), false) = (icon, link_trailing) {
            paint_icon(ui, i, Rect::from_center_size(pos2(x + icon_sz / 2.0, cy), Vec2::splat(icon_sz)), fg);
            x += icon_sz + gap;
        }
        ui.painter().galley_with_override_text_color(pos2(x, cy - galley.size().y / 2.0), galley.clone(), fg);
        if let (Some(i), true) = (icon, link_trailing) {
            let ix = x + galley.size().x + gap + icon_sz / 2.0;
            paint_icon(ui, i, Rect::from_center_size(pos2(ix, cy), Vec2::splat(icon_sz)), fg);
        }
        if self.enabled {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

/// Icon-only button (32 × 32). `danger` makes the hover red (trash can).
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, danger: bool) -> Response {
    icon_button_sized(ui, icon, tip, danger, true, 32.0, 17.0)
}

pub fn icon_button_sized(ui: &mut Ui, icon: Icon, tip: &str, danger: bool, enabled: bool, box_sz: f32, icon_sz: f32) -> Response {
    let p = pal(ui);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(box_sz), sense);
    let hov = enabled && resp.hovered();
    let (bg, fg) = match (hov, danger) {
        (true, true) => (p.negative, p.bad),
        (true, false) => (p.soft, p.ink),
        _ => (Color32::TRANSPARENT, if enabled { p.sub } else { p.sub.gamma_multiply(0.42) }),
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    paint_icon(ui, icon, Rect::from_center_size(rect.center(), Vec2::splat(icon_sz)), fg);
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
    if tip.is_empty() {
        resp
    } else if enabled {
        resp.on_hover_text(tip)
    } else {
        resp.on_hover_text(tip)
    }
}

#[derive(Clone, Copy)]
pub enum TileKind {
    Brand,
    Good,
    Bad,
    Hero,
}

pub fn tile(ui: &mut Ui, icon: Icon, kind: TileKind, size: f32) {
    let p = pal(ui);
    let (bg, fg) = match kind {
        TileKind::Brand => (p.tint, p.brand),
        TileKind::Good => (p.positive, p.good),
        TileKind::Bad => (p.negative, p.bad),
        TileKind::Hero => (Color32::from_white_alpha(32), Color32::WHITE),
    };
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(10), bg);
    let isz = (size * 0.56).round();
    paint_icon(ui, icon, Rect::from_center_size(r.center(), Vec2::splat(isz)), fg);
}

// ---------------------------------------------------------------------- tabs, search

#[derive(Clone, Copy, PartialEq)]
pub enum SegStyle {
    /// The selected one is white with purple text.
    Brand,
    /// Income/expense: the selected one is green or red.
    Kind,
}

/// Segmented control. Returns the clicked index.
pub fn segment(ui: &mut Ui, items: &[&str], sel: usize, style: SegStyle, full_w: Option<f32>, small: bool) -> Option<usize> {
    let p = pal(ui);
    let font = if small { 12.0 } else { 13.0 };
    let pad = if small { 9.0 } else { 14.0 };
    let item_h = if style == SegStyle::Kind { 30.0 } else { 31.0 };
    let galleys: Vec<_> = items.iter().map(|t| galley(ui, *t, font, 560.0, Color32::WHITE)).collect();
    let natural: f32 = galleys.iter().map(|g| g.size().x + pad * 2.0).sum::<f32>() + 2.0 * (items.len() - 1) as f32 + 8.0;
    let width = full_w.unwrap_or(natural);
    let (rect, _) = ui.allocate_exact_size(vec2(width, item_h + 8.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), p.soft);
    let inner = rect.shrink(4.0);
    let each = if full_w.is_some() { Some((inner.width() - 2.0 * (items.len() - 1) as f32) / items.len() as f32) } else { None };
    let mut x = inner.left();
    // the marked part slides from one option to the other
    let widths: Vec<f32> = galleys.iter().map(|g| each.unwrap_or(g.size().x + pad * 2.0)).collect();
    if let Some(w) = widths.get(sel) {
        let a = widths[..sel].iter().map(|w| w + 2.0).sum::<f32>();
        let (a, b) = slide(ui.ctx(), ui.scope_id().with(("checked", items[0])), (a, a + w));
        let color = match (style, sel) {
            (SegStyle::Kind, 0) => p.positive,
            (SegStyle::Kind, _) => p.negative,
            _ => p.card,
        };
        ui.painter().rect_filled(Rect::from_min_max(pos2(x + a, inner.top()), pos2(x + b, inner.top() + item_h)), CornerRadius::same(8), color);
    }
    let mut clicked = None;
    for (i, g) in galleys.into_iter().enumerate() {
        let w = each.unwrap_or(g.size().x + pad * 2.0);
        let r = Rect::from_min_size(pos2(x, inner.top()), vec2(w, item_h));
        let resp = ui.interact(r, ui.scope_id().with(("segment", items[i], i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Tab, true, i == sel, items[i]));
        let on = i == sel;
        let (bg, fg) = if on {
            match (style, i) {
                (SegStyle::Kind, 0) => (Color32::TRANSPARENT, p.good),
                (SegStyle::Kind, _) => (Color32::TRANSPARENT, p.bad),
                _ => (Color32::TRANSPARENT, p.brand),
            }
        } else if resp.hovered() {
            (p.card, p.brand)
        } else {
            (Color32::TRANSPARENT, p.sub)
        };
        ui.painter().rect_filled(r, CornerRadius::same(8), bg);
        ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, fg);
        if resp.clicked() {
            clicked = Some(i);
        }
        x += w + 2.0;
    }
    clicked
}

/// Underlined Dashboard tabs.
pub fn underline_tabs(ui: &mut Ui, items: &[&str], sel: usize, h: f32, font: f32) -> Option<usize> {
    let p = pal(ui);
    let rect = take_row(ui, h);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
    let mut x = rect.left() + 2.0;
    let mut clicked = None;
    for (i, t) in items.iter().enumerate() {
        let g = galley(ui, *t, font, 560.0, Color32::WHITE);
        let r = Rect::from_min_size(pos2(x - 2.0, rect.top()), vec2(g.size().x + 4.0, h));
        let resp = ui.interact(r, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Tab, true, i == sel, items[i]));
        let on = i == sel || resp.hovered();
        let fg = if on { p.brand } else { p.sub };
        ui.painter().galley_with_override_text_color(pos2(x, r.center().y - g.size().y / 2.0), g.clone(), fg);
        if i == sel {
            // the line slides from one tab to the other
            let (a, b) = slide(ui.ctx(), ui.scope_id().with("underline"), (r.left() - rect.left(), r.right() - rect.left()));
            let stroke = Rect::from_min_max(pos2(rect.left() + a, r.bottom() - 3.0), pos2(rect.left() + b, r.bottom()));
            ui.painter().rect_filled(stroke, CornerRadius::same(2), p.brand);
        }
        if resp.clicked() {
            clicked = Some(i);
        }
        x += g.size().x + 30.0;
    }
    clicked
}

pub fn search_box(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let go_to = Rect::from_min_max(pos2(rect.left() + 36.0, rect.center().y - 10.0), pos2(rect.right() - 10.0, rect.center().y + 10.0));
    let resp = ui.put(
        go_to,
        TextEdit::singleline(text)
            .frame(Frame::NONE)
            .hint_text(rt(hint, 13.0, 400.0, p.sub))
            .font(egui::FontId::proportional(13.0))
            .text_color(p.ink)
            .margin(Margin::ZERO)
            .desired_width(go_to.width()),
    );
    let stroke = if resp.has_focus() { Stroke::new(1.5, p.brand) } else { Stroke::new(1.0, p.line) };
    ui.painter().rect(rect, CornerRadius::same(8), Color32::TRANSPARENT, stroke, StrokeKind::Inside);
    paint_icon(ui, Icon::Search, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(16.0)), p.sub);
    resp
}

// ---------------------------------------------------------------------- table

pub struct Col {
    pub title: &'static str,
    pub weight: f32,
    pub right: bool,
    /// The first click on the title puts the largest (or newest) on top.
    largest_first: bool,
}

/// Text column: the first click sorts from A to Z.
pub const fn col(title: &'static str, weight: f32) -> Col {
    Col { title, weight, right: false, largest_first: false }
}

/// Amount or date column.
pub const fn col_n(title: &'static str, weight: f32) -> Col {
    Col { title, weight, right: false, largest_first: true }
}

/// Button column, on the right. Not sortable.
pub const fn col_r(title: &'static str, weight: f32) -> Col {
    Col { title, weight, right: true, largest_first: false }
}

/// Which column (by title) sorts a list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sorting {
    pub column: &'static str,
    /// Z to A, largest to smallest, newest to oldest.
    pub goes_down: bool,
}

/// What a row is worth in a column, to compare with the others.
#[derive(PartialEq, Debug)]
pub enum SortKey {
    TextColumn(String),
    Number(i64),
    /// No value: always at the end.
    Nothing,
}

impl SortKey {
    /// Text regardless of accents or case. Empty counts as no value.
    pub fn text(s: &str) -> SortKey {
        match crate::model::without_accents(s.trim()) {
            s if s.is_empty() => SortKey::Nothing,
            s => SortKey::TextColumn(s),
        }
    }
}

impl Sorting {
    pub const fn new(column: &'static str, goes_down: bool) -> Self {
        Sorting { column, goes_down }
    }

    /// Sorts the rows; `sort_key` gets the place the row had, the row and the
    /// column title. Ties stay as they were.
    pub fn apply<T>(&self, lines: &mut Vec<T>, sort_key: impl Fn(usize, &T, &str) -> SortKey) {
        use std::cmp::Ordering;
        let mut v: Vec<(SortKey, T)> = lines.drain(..).enumerate().map(|(i, t)| (sort_key(i, &t, self.column), t)).collect();
        v.sort_by(|(a, _), (b, _)| {
            let o = match (a, b) {
                (SortKey::Nothing, SortKey::Nothing) => return Ordering::Equal,
                (SortKey::Nothing, _) => return Ordering::Greater,
                (_, SortKey::Nothing) => return Ordering::Less,
                (SortKey::TextColumn(a), SortKey::TextColumn(b)) => a.cmp(b),
                (SortKey::Number(a), SortKey::Number(b)) => a.cmp(b),
                (SortKey::Number(_), SortKey::TextColumn(_)) => Ordering::Less,
                (SortKey::TextColumn(_), SortKey::Number(_)) => Ordering::Greater,
            };
            if self.goes_down { o.reverse() } else { o }
        });
        lines.extend(v.into_iter().map(|(_, t)| t));
    }
}

pub struct Table<'a> {
    cols: &'a [Col],
    xs: Vec<(f32, f32)>,
    pub row_h: f32,
    pad: f32,
    font: f32,
}

impl<'a> Table<'a> {
    pub fn new(ui: &Ui, cols: &'a [Col], row_h: f32, compact: bool) -> Self {
        let rect = ui.available_rect_before_wrap();
        let total: f32 = cols.iter().map(|c| c.weight).sum();
        let mut x = rect.left();
        let xs = cols
            .iter()
            .map(|c| {
                let w = rect.width() * c.weight / total;
                let r = (x, w);
                x += w;
                r
            })
            .collect();
        Table { cols, xs, row_h, pad: if compact { 6.0 } else { 10.0 }, font: if compact { 12.0 } else { 13.0 } }
    }

    pub fn font(&self) -> f32 {
        self.font
    }

    /// The column titles. Clicking one sorts by it, and clicking again reverses.
    /// Returns true when the order changed.
    pub fn header(&self, ui: &mut Ui, h: f32, sort: &mut Sorting) -> bool {
        let before = *sort;
        let p = pal(ui);
        let rect = take_row(ui, h);
        ui.painter().rect_filled(rect, CornerRadius::ZERO, p.soft);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        for (c, (x, w)) in self.cols.iter().zip(&self.xs) {
            if c.right {
                text_at(ui, pos2(x + w - self.pad, rect.center().y), Align2::RIGHT_CENTER, tr(c.title), 12.0, 550.0, p.sub);
                continue;
            }
            let area = Rect::from_min_size(pos2(*x, rect.top()), vec2(*w, h));
            let resp = ui.interact(area, ui.scope_id().with(("sort", c.title)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Sort by {column}", column = tr(c.title))));
            let active = sort.column == c.title;
            let goes_down = if active { sort.goes_down } else { c.largest_first };
            let color = if active { p.brand } else if resp.hovered() { p.ink } else { p.sub };
            let t = text_at(ui, pos2(x + self.pad, rect.center().y), Align2::LEFT_CENTER, tr(c.title), 12.0, if active { 650.0 } else { 550.0 }, color);
            // little arrow: up grows, down shrinks
            if active || resp.hovered() {
                let m = pos2(t.right() + 9.0, rect.center().y);
                let s = if goes_down { 1.0 } else { -1.0 };
                let mut pts = vec![m + vec2(-3.8, -2.2 * s), m + vec2(3.8, -2.2 * s), m + vec2(0.0, 2.6 * s)];
                if !goes_down {
                    pts.reverse();
                }
                let color = if active { color } else { color.gamma_multiply(0.45) };
                ui.painter().add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            }
            if resp.clicked() {
                *sort = Sorting { column: c.title, goes_down: if active { !sort.goes_down } else { c.largest_first } };
            }
        }
        *sort != before
    }

    /// A row. `cell(i, ui)` draws each column.
    pub fn row(&self, ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, highlight: bool, cell: impl FnMut(usize, &mut Ui)) {
        let rect = take_row(ui, self.row_h);
        self.draw(ui, rect, id, highlight, cell);
    }

    /// A row that opens something when clicked. The buttons inside it still work.
    pub fn clickable_row(&self, ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, highlight: bool, name: &str, cell: impl FnMut(usize, &mut Ui)) -> bool {
        let rect = take_row(ui, self.row_h);
        let resp = row_as_button(ui, rect, &id, name);
        self.draw(ui, rect, id, highlight || resp.has_focus(), cell);
        resp.clicked()
    }

    fn draw(&self, ui: &mut Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, highlight: bool, mut cell: impl FnMut(usize, &mut Ui)) {
        let p = pal(ui);
        let hovered = ui.rect_contains_pointer(rect) && !ui.ctx().is_being_dragged(Id::NULL);
        if highlight {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, p.tint);
        } else if hovered {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, p.soft);
        }
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        let row_id = Id::new(("row", id));
        for (i, (c, (x, w))) in self.cols.iter().zip(&self.xs).enumerate() {
            let r = Rect::from_min_size(pos2(x + self.pad, rect.top()), vec2((w - self.pad * 2.0).max(4.0), rect.height()));
            let layout = if c.right { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
            let mut cu = ui.new_child(UiBuilder::new().max_rect(r).layout(layout).id_salt((row_id, i)));
            cu.set_clip_rect(r.expand2(vec2(self.pad, 0.0)).intersect(ui.clip_rect()));
            cu.spacing_mut().item_spacing.x = 6.0;
            cell(i, &mut cu);
        }
    }
}

/// Makes a button out of a whole row. Call it before drawing what goes inside.
pub fn row_as_button(ui: &Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, name: &str) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(("open", id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp
}

/// Cell text that is cut with "…" when it does not fit.
pub fn cell_text(ui: &mut Ui, text: impl Into<String>, size: f32, weight: f32, color: Color32) -> Response {
    ui.add(Label::new(rt(text, size, weight, color)).truncate().selectable(false))
}

/// Table footer: text on the left and "‹ 1 de 3 ›" on the right.
pub fn pager(ui: &mut Ui, page: &mut usize, pages: usize, left: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    let rect = take_row(ui, 32.0);
    let mut l = child(ui, rect, Layout::left_to_right(Align::Center));
    left(&mut l);
    let mut r = child(ui, rect, Layout::right_to_left(Align::Center));
    r.spacing_mut().item_spacing.x = 4.0;
    let pages = pages.max(1);
    if *page + 1 < pages {
        if icon_button_sized(&mut r, Icon::ChevronRight, t!("Next page"), false, true, 32.0, 16.0).clicked() {
            *page += 1;
        }
    } else {
        r.add_space(32.0);
    }
    r.label(rt(t!("{value} of {total}", value = *page + 1, total = pages), 12.0, 450.0, p.sub));
    if *page > 0 {
        if icon_button_sized(&mut r, Icon::ChevronLeft, t!("Previous page"), false, true, 32.0, 16.0).clicked() {
            *page -= 1;
        }
    } else {
        r.add_space(32.0);
    }
}

// ---------------------------------------------------------------------- dialogs and forms

/// Dialog with title and X. Returns true when asked to close (X or Esc).
pub fn modal<R>(ctx: &egui::Context, id: &str, title: &str, width: f32, tight: bool, add: impl FnOnce(&mut Ui) -> R) -> (bool, Option<R>) {
    let p = pal_of(ctx.global_style().visuals.dark_mode);
    let margin = if tight { 18 } else { 26 };
    let frame = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(margin))
        .shadow(ctx.global_style().visuals.window_shadow);
    let mut close = false;
    // Esc first closes the open list or calendar.
    let busy = egui::Popup::is_any_open(ctx);
    let out = egui::Modal::new(Id::new(id))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(150))
        .show(ctx, |ui| {
            let w = (width - 2.0 * margin as f32).min(ctx.content_rect().width() - 80.0);
            ui.set_width(w);
            if !title.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(rt(title, 17.0, 630.0, p.ink).extra_letter_spacing(-0.38));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, Icon::X, t!("Close"), false).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(if tight { 10.0 } else { 16.0 });
            }
            add(ui)
        });
    open_modal(ctx, out.response.layer_id, out.response.rect);
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !busy {
        close = true;
    }
    (close, Some(out.inner))
}

/// Separator and Cancel / main action buttons. Returns (cancel, confirm).
pub fn modal_footer(ui: &mut Ui, label: &str, style: Btn, tight: bool) -> (bool, bool) {
    modal_footer_with_delete(ui, label, style, tight, None)
}

/// The same footer, with the trash can on the left when there is something to delete.
pub fn modal_footer_with_delete(ui: &mut Ui, label: &str, style: Btn, tight: bool, delete: Option<&mut bool>) -> (bool, bool) {
    ui.add_space(if tight { 10.0 } else { 20.0 });
    let r = ui.available_rect_before_wrap();
    hline(ui, r.top(), r.left(), r.right());
    ui.add_space(if tight { 10.0 } else { 14.0 });
    let mut cancel = false;
    let mut ok = false;
    // Fixed height: without it the footer would take the space of when the window was larger.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::right_to_left(Align::Center), |ui| {
        if ActionButton::new(style, label).show(ui).clicked() {
            ok = true;
        }
        if ActionButton::new(Btn::Default, t!("Cancel")).show(ui).clicked() {
            cancel = true;
        }
        if let Some(delete) = delete {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                *delete = ActionButton::new(Btn::Default, t!("Delete")).icon(Icon::Trash2).show(ui).clicked();
            });
        }
    });
    (cancel, ok)
}

pub fn field_label(ui: &mut Ui, label: &str) {
    let p = pal(ui);
    ui.label(rt(label, 12.0, 500.0, p.sub));
    ui.add_space(-2.0);
}

pub fn text_input(ui: &mut Ui, value: &mut String, hint: &str, h: f32) -> Response {
    let p = pal(ui);
    let margin_y = ((h - 16.0) / 2.0).max(4.0) as i8;
    ui.add(
        TextEdit::singleline(value)
            .hint_text(rt(hint, 13.0, 400.0, p.sub))
            .font(egui::FontId::proportional(13.0))
            .text_color(p.ink)
            .margin(Margin::symmetric(12, margin_y))
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, h)),
    )
}

/// Field with a label above.
pub fn labeled<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        field_label(ui, label);
        add(ui)
    })
    .inner
}

/// Drop-down list the size of the fields.
pub fn combo(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, selected: &str, h: f32, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    let w = ui.available_width();
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = h;
        ui.spacing_mut().button_padding = vec2(12.0, 6.0);
        egui::ComboBox::from_id_salt(id)
            .width(w)
            .selected_text(rt(selected, 13.0, 400.0, p.ink))
            .show_ui(ui, |ui| {
                ui.spacing_mut().button_padding = vec2(10.0, 7.0);
                add(ui);
            });
    });
}

/// Error message near the fields.
pub fn error_line(ui: &mut Ui, err: &Option<String>) {
    if let Some(e) = err {
        let p = pal(ui);
        ui.add_space(4.0);
        ui.add(Label::new(rt(e.as_str(), 12.5, 500.0, p.bad)).wrap());
    }
}

/// Two columns side by side (form fields).
pub fn two<R>(ui: &mut Ui, gap: f32, a: impl FnOnce(&mut Ui) -> R, b: impl FnOnce(&mut Ui) -> R) -> (R, R) {
    let w = (ui.available_width() - gap) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let ra = ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            a(ui)
        });
        let rb = ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            b(ui)
        });
        (ra.inner, rb.inner)
    })
    .inner
}

pub fn text_at(ui: &Ui, pos: egui::Pos2, anchor: Align2, text: impl Into<String>, size: f32, weight: f32, color: Color32) -> Rect {
    let g = galley(ui, text, size, weight, color);
    let r = anchor.anchor_size(pos, g.size());
    ui.painter().galley(r.min, g, color);
    r
}
