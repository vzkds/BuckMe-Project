//! Visual theme: token colors (light and dark), Inter font and Lucide icons.

use eframe::egui::{
    self, epaint::Shadow, text::LayoutJob, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Galley, Image, ImageSource, Rect, RichText, Stroke, TextFormat, Theme, Ui,
};
use buckme_core::i18n::language;
use std::sync::Arc;

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Colors from the design tokens.
pub struct Pal {
    pub bg: Color32,
    pub card: Color32,
    pub ink: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub line: Color32,
    pub soft: Color32,
    pub brand: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub tint: Color32,
    pub good: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub green: Color32,
    pub red: Color32,
    pub yellow: Color32,
    pub positive: Color32,
    pub negative: Color32,
    pub rail: Color32,
}

/// White and lilac, like the BuckMe app.
pub const LIGHT: Pal = Pal {
    bg: hex(0xebe5f5),
    card: hex(0xffffff),
    ink: hex(0x1e1530),
    text: hex(0x43385a),
    sub: hex(0x6f6585),
    line: hex(0xdcd3ea),
    soft: hex(0xf2eef9),
    brand: hex(0x4b1fa8),
    accent: hex(0x4b1fa8),
    accent_hover: hex(0x5e2cc4),
    on_accent: hex(0xffffff),
    tint: hex(0xe8dffa),
    good: hex(0x1d7a3c),
    bad: hex(0xbf354a),
    warn: hex(0x955700),
    green: hex(0x3fae5c),
    red: hex(0xfa7481),
    yellow: hex(0xefa82d),
    positive: hex(0xe2f6e4),
    negative: hex(0xffeaed),
    rail: hex(0xffffff),
};

/// Black and graphite with the lilac of the game icons.
pub const DARK: Pal = Pal {
    bg: hex(0x100d17),
    card: hex(0x1c1826),
    ink: hex(0xfaf8ff),
    text: hex(0xd6d0e2),
    sub: hex(0xa097b3),
    line: hex(0x332c42),
    soft: hex(0x292337),
    brand: hex(0xc99aff),
    accent: hex(0x7436d0),
    accent_hover: hex(0x8649e2),
    on_accent: hex(0xffffff),
    tint: hex(0x35274f),
    good: hex(0x90df85),
    bad: hex(0xff8b99),
    warn: hex(0xffd07b),
    green: hex(0x6fce72),
    red: hex(0xff808d),
    yellow: hex(0xefa82d),
    positive: hex(0x1c3524),
    negative: hex(0x3d2027),
    rail: hex(0x16121f),
};

/// Fixed colors (the same in both themes).
/// Card gradient: violet at the top, magenta at the bottom, and the giant "b".
pub const CARD_FROM: Color32 = hex(0x4b1fa8);
pub const CARD_TO: Color32 = hex(0xb02fd0);
pub const CARD_B: Color32 = hex(0xd650ea);
/// Round icons of the game: disc, ring track, border, "b" and wallet.
pub const DISC: Color32 = hex(0x2f2f2f);
pub const TRACK: Color32 = hex(0x161a24);
pub const DISC_EDGE: Color32 = hex(0x55555c);
pub const PURPLE_B: Color32 = hex(0xc77dff);
pub const WALLET_GREEN: Color32 = hex(0x90df85);
pub const PURE_WHITE: Color32 = Color32::WHITE;
pub const HERO_TEXT: Color32 = hex(0xefefff);
pub const HERO_SUB: Color32 = hex(0xdcdafe);
pub const HERO_HINT: Color32 = hex(0xe4e2ff);
pub const WHITE_BUTTON_HOVER: Color32 = hex(0xe9e7ff);
pub const DANGER: Color32 = hex(0xc53048);
pub const DANGER_HOVER: Color32 = hex(0xab243e);

pub fn pal(ui: &Ui) -> &'static Pal {
    pal_of(ui.visuals().dark_mode)
}

pub fn pal_of(dark: bool) -> &'static Pal {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

// ---------------------------------------------------------------------- text

/// Text in Inter with weight (wght) and optical size (opsz), as in a browser.
pub fn rt(text: impl Into<String>, size: f32, weight: f32, color: Color32) -> RichText {
    RichText::new(text)
        .size(size)
        .color(color)
        .variation("wght", weight)
        .variation("opsz", 14.0)
}

/// Big numbers: heavy weight and tighter letters.
pub fn big(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    rt(text, size, 660.0, color).extra_letter_spacing(-size * 0.035)
}

/// Galley ready for the painter (text drawn directly).
pub fn galley(ui: &Ui, text: impl Into<String>, size: f32, weight: f32, color: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(&text.into(), 0.0, text_format(size, weight, color, 0.0));
    ui.fonts_mut(|f| f.layout_job(job))
}

/// One line that ends in "…" when it does not fit.
pub fn galley_within(ui: &Ui, text: &str, size: f32, weight: f32, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, text_format(size, weight, color, 0.0));
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.fonts_mut(|f| f.layout_job(job))
}

pub fn text_format(size: f32, weight: f32, color: Color32, spacing: f32) -> TextFormat {
    TextFormat {
        font_id: FontId::proportional(size),
        color,
        extra_letter_spacing: spacing,
        coords: egui::epaint::text::VariationCoords::new([(*b"wght", weight), (*b"opsz", 14.0)]),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------- icons

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    ArrowDownLeft,
    ArrowLeftRight,
    ArrowUpRight,
    Banknote,
    CalendarDays,
    WalletMark,
    Check,
    Coins,
    Settings,
    ChartPie,
    ChevronLeft,
    ChevronRight,
    CreditCard,
    Database,
    Download,
    FolderOpen,
    House,
    Landmark,
    LayoutDashboard,
    LogoB,
    LogoText,
    Moon,
    Pencil,
    PiggyBank,
    Plus,
    Receipt,
    RefreshCw,
    Scale,
    Search,
    SlidersHorizontal,
    Sun,
    Trash2,
    Upload,
    Wallet,
    X,
}

impl Icon {
    pub fn source(self) -> ImageSource<'static> {
        match self {
            Icon::ArrowDownLeft => egui::include_image!("../../assets/icons/ArrowDownLeft.svg"),
            Icon::ArrowLeftRight => egui::include_image!("../../assets/icons/ArrowLeftRight.svg"),
            Icon::ArrowUpRight => egui::include_image!("../../assets/icons/ArrowUpRight.svg"),
            Icon::Banknote => egui::include_image!("../../assets/icons/Banknote.svg"),
            Icon::CalendarDays => egui::include_image!("../../assets/icons/CalendarDays.svg"),
            Icon::WalletMark => egui::include_image!("../../assets/icons/WalletMark.svg"),
            Icon::CreditCard => egui::include_image!("../../assets/icons/CreditCard.svg"),
            Icon::LogoB => egui::include_image!("../../assets/icons/LogoB.svg"),
            Icon::LogoText => egui::include_image!("../../assets/icons/LogoText.svg"),
            Icon::PiggyBank => egui::include_image!("../../assets/icons/PiggyBank.svg"),
            Icon::Receipt => egui::include_image!("../../assets/icons/Receipt.svg"),
            Icon::Settings => egui::include_image!("../../assets/icons/Settings.svg"),
            Icon::Coins => egui::include_image!("../../assets/icons/Coins.svg"),
            Icon::RefreshCw => egui::include_image!("../../assets/icons/RefreshCw.svg"),
            Icon::Check => egui::include_image!("../../assets/icons/Check.svg"),
            Icon::ChartPie => egui::include_image!("../../assets/icons/ChartPie.svg"),
            Icon::ChevronLeft => egui::include_image!("../../assets/icons/ChevronLeft.svg"),
            Icon::ChevronRight => egui::include_image!("../../assets/icons/ChevronRight.svg"),
            Icon::Database => egui::include_image!("../../assets/icons/Database.svg"),
            Icon::Download => egui::include_image!("../../assets/icons/Download.svg"),
            Icon::FolderOpen => egui::include_image!("../../assets/icons/FolderOpen.svg"),
            Icon::House => egui::include_image!("../../assets/icons/House.svg"),
            Icon::Landmark => egui::include_image!("../../assets/icons/Landmark.svg"),
            Icon::LayoutDashboard => egui::include_image!("../../assets/icons/LayoutDashboard.svg"),
            Icon::Moon => egui::include_image!("../../assets/icons/Moon.svg"),
            Icon::Pencil => egui::include_image!("../../assets/icons/Pencil.svg"),
            Icon::Plus => egui::include_image!("../../assets/icons/Plus.svg"),
            Icon::Scale => egui::include_image!("../../assets/icons/Scale.svg"),
            Icon::Search => egui::include_image!("../../assets/icons/Search.svg"),
            Icon::SlidersHorizontal => egui::include_image!("../../assets/icons/SlidersHorizontal.svg"),
            Icon::Sun => egui::include_image!("../../assets/icons/Sun.svg"),
            Icon::Trash2 => egui::include_image!("../../assets/icons/Trash2.svg"),
            Icon::Upload => egui::include_image!("../../assets/icons/Upload.svg"),
            Icon::Wallet => egui::include_image!("../../assets/icons/Wallet.svg"),
            Icon::X => egui::include_image!("../../assets/icons/X.svg"),
        }
    }
}

/// Draws an icon (white stroke in the SVG, tinted with the requested color).
pub fn paint_icon(ui: &Ui, icon: Icon, rect: Rect, color: Color32) {
    Image::new(icon.source()).tint(color).paint_at(ui, rect);
}

pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_icon(ui, icon, r, color);
    resp
}

// ---------------------------------------------------------------------- style

/// Inter, with other fonts of Windows after it for the letters it does not have.
fn fonts(more: &[&[&str]]) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".to_owned(),
        Arc::new(FontData::from_static(include_bytes!("../../assets/Inter.ttf"))),
    );
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().insert(0, "Inter".to_owned());
    }
    let folder = std::env::var_os("WINDIR").map_or_else(|| "C:/Windows".into(), std::path::PathBuf::from).join("Fonts");
    for options in more {
        // each Windows comes with some of them
        let Some((name, data)) = options.iter().find_map(|n| Some((n.to_string(), std::fs::read(folder.join(n)).ok()?))) else { continue };
        fonts.font_data.insert(name.clone(), Arc::new(FontData::from_owned(data)));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().insert(1, name.clone());
        }
    }
    fonts
}

const JAPANESE: &[&str] = &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "YuGothR.ttc"];
const CHINESE: &[&str] = &["msyh.ttc", "msyh.ttf", "simsun.ttc", "simhei.ttf"];

/// Japanese and Chinese come from Windows, and only when they are needed: they are big.
pub fn fonts_of_the_language(ctx: &egui::Context) {
    // the last one goes first: each language writes some characters its own way
    match language().code() {
        "ja" => ctx.set_fonts(fonts(&[CHINESE, JAPANESE])),
        "zh" => ctx.set_fonts(fonts(&[JAPANESE, CHINESE])),
        _ => {}
    }
}

/// So that any language can be read in the list of languages.
pub fn east_asian_fonts(ctx: &egui::Context) {
    let id = egui::Id::unique("east_asian_fonts");
    if !language().needs_east_asian_font() && !ctx.data(|d| d.get_temp(id).unwrap_or(false)) {
        ctx.data_mut(|d| d.insert_temp(id, true));
        ctx.set_fonts(fonts(&[CHINESE, JAPANESE]));
    }
}

/// Someone may write in Japanese and use the app in another language.
pub fn has_east_asian_text(data: &crate::model::Data) -> bool {
    let names = data.categories.iter().map(|c| &c.name).chain(data.accounts.iter().map(|a| &a.name));
    names.chain(data.transactions.iter().map(|t| &t.description)).any(|s| s.chars().any(|c| ('\u{2e80}'..='\u{9fff}').contains(&c)))
}

pub fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);

    ctx.set_fonts(fonts(&[]));
    fonts_of_the_language(ctx);

    for (theme, p) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |s| {
            s.visuals = visuals(theme == Theme::Dark, p);
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(12.0, 6.0);
            s.spacing.interact_size = egui::vec2(40.0, 36.0);
            s.spacing.combo_height = 320.0;
            s.spacing.menu_margin = egui::Margin::same(6);
            s.interaction.tooltip_delay = 0.25;
            // a click on the text of a card has to open the card
            s.interaction.selectable_labels = false;
            use egui::TextStyle::*;
            s.text_styles.insert(Body, FontId::proportional(13.0));
            s.text_styles.insert(Button, FontId::proportional(13.0));
            s.text_styles.insert(Small, FontId::proportional(12.0));
            s.text_styles.insert(Heading, FontId::proportional(17.0));
            s.text_styles.insert(Monospace, FontId::monospace(13.0));
        });
    }
}

fn visuals(dark: bool, p: &Pal) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let r8 = CornerRadius::same(8);
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = r8;
    v.window_shadow = Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 40 }) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 30 }) };
    v.extreme_bg_color = p.card;
    v.text_edit_bg_color = Some(p.card);
    v.faint_bg_color = p.soft;
    v.hyperlink_color = p.brand;
    v.weak_text_color = Some(p.sub);
    v.override_text_color = None;
    v.error_fg_color = p.bad;
    v.warn_fg_color = p.warn;
    v.selection.bg_fill = if dark { Color32::from_rgb(0x56, 0x3a, 0x86) } else { Color32::from_rgb(0xd9, 0xc8, 0xfb) };
    v.selection.stroke = Stroke::new(1.5, p.brand);
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r8;
    w.inactive.bg_fill = p.card;
    w.inactive.weak_bg_fill = p.card;
    w.inactive.bg_stroke = Stroke::new(1.0, p.line);
    w.inactive.fg_stroke = Stroke::new(1.0, p.ink);
    w.inactive.corner_radius = r8;
    w.hovered.bg_fill = p.soft;
    w.hovered.weak_bg_fill = p.soft;
    w.hovered.bg_stroke = Stroke::new(1.0, p.line);
    w.hovered.fg_stroke = Stroke::new(1.0, p.ink);
    w.hovered.corner_radius = r8;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = p.soft;
    w.active.weak_bg_fill = p.soft;
    w.active.bg_stroke = Stroke::new(1.0, p.brand);
    w.active.fg_stroke = Stroke::new(1.0, p.ink);
    w.active.corner_radius = r8;
    w.active.expansion = 0.0;
    w.open.bg_fill = p.card;
    w.open.weak_bg_fill = p.card;
    w.open.bg_stroke = Stroke::new(1.0, p.brand);
    w.open.fg_stroke = Stroke::new(1.0, p.ink);
    w.open.corner_radius = r8;
    v
}
