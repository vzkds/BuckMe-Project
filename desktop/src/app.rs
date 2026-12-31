//! App interface: window structure (sidebar, header, footer),
//! navigation, CSV and the rules for saving the forms.

mod calendar;
mod categories;
mod settings;
mod accounts;
mod storage;
mod dialogs;
mod bills;
mod home;
mod transactions;
mod mascot;
mod menu;
mod goals;
mod currencies;
mod cloud;
mod dashboard;
mod summary;
pub mod theme;
mod transition;
mod widgets;

use crate::preferences::Preferences;
use crate::update::{UpdateChecker, Status, PAGE_URL};
use crate::exchange::{set_main_currency, main_currency, Exchange};
use crate::vault::local_copy_file;
use crate::model::{payment_code, payment_name, without_accents, AccountKind, Data, Kind, Transaction, Transfer, PALETTE};
use crate::sync::LocalCopy;
use crate::{i18n, key, t, tn};
use crate::util::*;
use calendar::{date_field, choose_month};
use chrono::{Datelike, Local, NaiveDate};
use storage::ImportedFile;
use dialogs::*;
use eframe::egui::{self, pos2, vec2, Align, Color32, CursorIcon, Frame, Layout, Margin, Rect, Sense, Ui, Vec2};
use mascot::{mascot, Mood};
use menu::Menu;
use currencies::{Choices, Source};
use cloud::Cloud;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::*;
use transition::{animate, slide, enable_animations, Phase, Leaving, Transition};
use widgets::*;

#[derive(PartialEq, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum Tab {
    // Same order as `ALL`: the menu highlight and the side of the animation depend on it.
    Home,
    Dashboard,
    Bills,
    Accounts,
    Transactions,
    Categories,
    Exchange,
    Config,
}

impl Tab {
    /// Pages at the top of the menu; Settings sits at the bottom.
    const ALL: [Tab; 7] = [Tab::Home, Tab::Dashboard, Tab::Bills, Tab::Accounts, Tab::Transactions, Tab::Categories, Tab::Exchange];
    fn title(self) -> &'static str {
        match self {
            Tab::Home => t!("Home"),
            Tab::Bills => t!("Bills"),
            Tab::Dashboard => t!("Dashboard"),
            Tab::Accounts => t!("Accounts"),
            Tab::Transactions => t!("Transactions"),
            Tab::Categories => t!("Categories and limits"),
            Tab::Exchange => t!("Exchange"),
            Tab::Config => t!("Settings"),
        }
    }
    fn short_name(self) -> &'static str {
        if self == Tab::Categories {
            t!("Categories")
        } else {
            self.title()
        }
    }
    fn icon(self) -> Icon {
        match self {
            Tab::Home => Icon::House,
            Tab::Bills => Icon::Receipt,
            Tab::Dashboard => Icon::LayoutDashboard,
            Tab::Accounts => Icon::CreditCard,
            Tab::Transactions => Icon::ArrowLeftRight,
            Tab::Categories => Icon::ChartPie,
            Tab::Exchange => Icon::Coins,
            Tab::Config => Icon::Settings,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Confirm {
    DeleteTx(u64),
    DeleteCat(u64),
    DeleteTransfer(u64),
    DeleteAccount(u64),
}

/// Theme change in progress.
struct ThemeSwap {
    middle: egui::Pos2,
    dark: bool,
    start: f64,
    /// Picture of the screen in the old theme, delivered by egui after drawing.
    arrived: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    shot: Option<egui::TextureHandle>,
}

/// Seconds the circle takes to cover the screen.
const THEME_DURATION: f64 = 0.45;

impl ThemeSwap {
    fn ask_for(ctx: &egui::Context, middle: egui::Pos2, dark: bool) -> Self {
        let arrived = Arc::new(Mutex::new(None));
        let (c, local_copy) = (ctx.clone(), arrived.clone());
        ctx.request_screenshot(move |img| {
            *local_copy.lock().unwrap() = Some(img);
            c.request_repaint();
        });
        ThemeSwap { middle, dark, start: ctx.input(|i| i.time), arrived, shot: None }
    }
}

pub struct FinApp {
    data: Data,
    /// Copy of the data on this PC (the database is the main source when connected).
    local_copy_file: PathBuf,
    cloud: Cloud,
    exchange: Exchange,
    updates: UpdateChecker,
    choices: Choices,
    preferences: Preferences,
    tab: Tab,
    month: YearMonth,
    lay: Lay,
    /// Visible height of the central area (to fit without scrolling and to paginate tables).
    view_h: f32,
    dark: bool,
    theme_swap: Option<ThemeSwap>,
    /// When the theme button accepts clicks again.
    theme_free_at: f64,
    transition: Transition,
    leaving: Leaving,
    /// Does the open menu fit beside the page?
    menu_fits: bool,
    /// Starts collapsed unless Settings say otherwise; the BuckMe logo opens and closes it.
    menu: Menu,
    // Dashboard
    dashboard_tab: usize,
    /// 0 = General, 1 = Mascot, 2 = Data.
    config_tab: usize,
    // Transactions
    search: String,
    filter_kind: Option<Kind>,
    /// None = all; Some(None) = no category; Some(Some(id)) = one category.
    filter_cat: Option<Option<u64>>,
    filter_account: Option<u64>,
    all_months: bool,
    tx_page: usize,
    // Accounts
    sel_account: Option<u64>,
    ledger_page: usize,
    /// Statement of all accounts together instead of the selected one.
    all_accounts: bool,
    // Order of each list, chosen in the column titles
    statement_sorting: Sorting,
    tx_sorting: Sorting,
    cat_sorting: Sorting,
    // Categories
    cat_tab: usize,
    cat_search: String,
    cat_page: usize,
    /// Scrolls the Bills list to the selected month.
    focus_month: bool,
    // Dialogs
    dialog: Option<Dialog>,
    focus_first: bool,
    status: Option<(String, bool, Instant)>,
    dirty: bool,
}

pub fn color32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Reads the local copy, or the backup of it when it cannot be read.
fn load(file: &Path) -> (LocalCopy, Option<String>) {
    let backup = file.with_extension("backup.json");
    let mut notice = None;
    if file.exists() {
        match LocalCopy::read(file) {
            Ok(c) => {
                let _ = std::fs::copy(file, &backup);
                return (c, None);
            }
            Err(e) => {
                let broken = file.with_extension(format!("corrupted-{}.json", Local::now().format("%Y%m%d-%H%M%S")));
                let _ = std::fs::rename(file, &broken);
                notice = Some(t!("Could not read the data of this PC ({error}). The file was kept in {path}", error = e, path = broken.display()));
                if let Ok(c) = LocalCopy::read(&backup) {
                    return (c, notice);
                }
            }
        }
    }
    let mut data = Data::with_defaults();
    data.currency = i18n::currency_of(&system_language()).into();
    (LocalCopy::new(data), notice)
}

/// The language of Windows, such as "pt-BR". BUCKME_LANGUAGE tries another one.
pub(super) fn system_language() -> String {
    let default = || if cfg!(test) { None } else { sys_locale::get_locale() };
    std::env::var("BUCKME_LANGUAGE").ok().or_else(default).unwrap_or_else(|| "en-US".into())
}

/// Column names of our own file. In an imported one they may be in any language.
const CSV_COLUMNS: [&str; 8] = [key!("Date"), key!("Description"), key!("Type"), key!("Category"), key!("Account"), key!("Payment"), key!("Amount"), key!("Notes")];

/// Pieces of the column names banks use, by the name of our column.
#[rustfmt::skip]
const BANK_COLUMNS: [(&str, &[&str]); 8] = [
    ("Date", &["date", "data", "fecha", "datum", "tarih", "дата"]),
    ("Amount", &["amount", "value", "valor", "importe", "monto", "montant", "betrag", "importo", "tutar", "сумма", "сума", "金額", "金额", "quantia"]),
    ("Description", &["descri", "title", "hist", "merchant", "payee", "concepto", "libelle", "verwendungszweck", "aciklama", "описание", "опис", "摘要", "内容", "lancamento", "estabelecimento", "detalhe"]),
    ("Type", &["type", "tipo", "typ", "tur", "тип", "種類", "类型"]),
    ("Category", &["categor", "kategori", "категор", "カテゴリ", "类别"]),
    ("Payment", &["payment", "pagamento", "pago", "paiement", "zahlung", "odeme", "оплат"]),
    ("Account", &["account", "conta", "cuenta", "compte", "konto", "conto", "hesap", "счет", "рахунок", "口座", "账户"]),
    ("Notes", &["note", "observ", "nota", "notiz", "замет", "примеч", "メモ", "备注"]),
];

/// Where a column is: first the exact name, in any language, then what banks call it.
fn csv_column(header: &[String], name: &str) -> Option<usize> {
    let pieces = BANK_COLUMNS.iter().find(|c| c.0 == name).map_or(&[][..], |c| c.1);
    let known = |h: &String| CSV_COLUMNS.iter().any(|c| i18n::is_translation(h, c));
    (header.iter().position(|h| i18n::is_translation(h, name)))
        .or_else(|| header.iter().position(|h| !known(h) && pieces.iter().any(|p| h.contains(p))))
}

impl FinApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let dark_theme = cc.egui_ctx.system_theme() == Some(egui::Theme::Dark);
        let (local_copy_file, adopted) = local_copy_file();
        i18n::set_language(&Preferences::read(&local_copy_file).language, &system_language());
        // after the language, which chooses the fonts
        theme::install(&cc.egui_ctx);
        let (local_copy, mut notice) = load(&local_copy_file);
        if let Err(e) = adopted {
            notice = Some(t!("Could not bring the data of the previous version: {error}", error = e));
        }
        let status = notice.map(|a| (a, true, Instant::now()));
        let cloud = Cloud::new(&local_copy, cc.egui_ctx.clone());
        let mut app = Self::build(&cc.egui_ctx, local_copy, local_copy_file, cloud, dark_theme);
        app.status = status;
        if theme::has_east_asian_text(&app.data) {
            theme::east_asian_fonts(&cc.egui_ctx);
        }
        // First run: asks right away where to keep the data.
        if app.cloud.needs_setup() {
            app.open(Dialog::Mode);
        }
        app
    }

    fn build(ctx: &egui::Context, mut local_copy: LocalCopy, local_copy_file: PathBuf, cloud: Cloud, dark_theme: bool) -> Self {
        let dark = local_copy.data.dark_mode.unwrap_or(dark_theme);
        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        let today = Local::now().date_naive();
        let sel_account = local_copy.data.default_account();
        set_main_currency(&local_copy.data.currency);
        local_copy.data.start_limits(Self::current_month());
        let preferences = Preferences::read(&local_copy_file);
        let mut choices = Choices::default();
        choices.choose(&preferences.convert_to);
        FinApp {
            data: local_copy.data.clone(),
            exchange: Exchange::new(&local_copy_file, preferences.quote_minutes),
            updates: UpdateChecker::default(),
            choices,
            local_copy_file,
            cloud,
            tab: preferences.start_page,
            month: (today.year(), today.month()),
            lay: Lay::default(),
            view_h: 600.0,
            dark,
            theme_swap: None,
            theme_free_at: 0.0,
            transition: Transition::default(),
            leaving: Leaving::default(),
            menu_fits: true,
            menu: Menu::new(preferences.menu_open),
            preferences,
            dashboard_tab: 0,
            config_tab: 0,
            search: String::new(),
            filter_kind: None,
            filter_cat: None,
            filter_account: None,
            all_months: false,
            tx_page: 0,
            sel_account,
            ledger_page: 0,
            all_accounts: false,
            statement_sorting: Sorting::new("Date", true),
            tx_sorting: Sorting::new("Date", true),
            cat_sorting: Sorting::new("", false),
            cat_tab: 0,
            cat_search: String::new(),
            cat_page: 0,
            focus_month: true,
            dialog: None,
            focus_first: false,
            status: None,
            dirty: true,
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, error: bool) {
        self.status = Some((msg.into(), error, Instant::now()));
    }

    fn save(&mut self) {
        if let Err(e) = self.cloud.local_copy(&self.data).save(&self.local_copy_file) {
            self.set_status(t!("Could not save on this PC: {error}", error = e), true);
        }
        self.dirty = false;
        self.cloud.changed(&self.data);
    }

    fn open(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.focus_first = true;
    }

    fn current_month() -> YearMonth {
        let t = Local::now().date_naive();
        (t.year(), t.month())
    }

    fn clear_filters(&mut self) {
        self.search.clear();
        self.filter_kind = None;
        self.filter_cat = None;
        self.filter_account = None;
        self.all_months = false;
        self.tx_page = 0;
    }

    fn go(&mut self, tab: Tab) {
        if tab != self.tab {
            // Going down the menu, the new page comes from below; going up, from above.
            let dir = if tab as u8 > self.tab as u8 { 1.0 } else { -1.0 };
            self.transition.start(vec2(0.0, dir), Rect::EVERYTHING);
        }
        self.tab = tab;
        self.focus_month = true;
        self.dashboard_tab = 0;
        self.config_tab = 0;
        self.ledger_page = 0;
        self.cat_page = 0;
        self.cat_tab = 0;
        self.cat_search.clear();
        self.clear_filters();
    }

    /// Opens Transactions already filtered (kind and/or category).
    /// Picks the statement of the Accounts page: one account or, with None, all of them.
    fn open_statement(&mut self, account: Option<u64>) {
        self.all_accounts = account.is_none();
        if account.is_some() {
            self.sel_account = account;
        }
        self.ledger_page = 0;
    }

    /// Changes the month of the page, which slides sideways.
    fn go_to_month(&mut self, month: YearMonth) {
        if month == self.month {
            return;
        }
        let dir = if month > self.month { 1.0 } else { -1.0 };
        self.transition.start(vec2(dir, 0.0), Rect::EVERYTHING);
        self.month = month;
        self.ledger_page = 0;
        self.tx_page = 0;
        self.cat_page = 0;
    }

    fn go_to_transactions(&mut self, kind: Option<Kind>, cat: Option<Option<u64>>) {
        self.go(Tab::Transactions);
        self.filter_kind = kind;
        self.filter_cat = cat;
    }

    fn set_dark(&mut self, ctx: &egui::Context, dark: bool) {
        self.dark = dark;
        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        self.data.dark_mode = Some(dark);
        self.dirty = true;
    }

    /// In automatic theme, follows Windows.
    fn follow_windows(&mut self, ctx: &egui::Context) {
        let Some(theme) = ctx.system_theme() else { return };
        if self.data.dark_mode.is_none() && self.theme_swap.is_none() && self.dark != (theme == egui::Theme::Dark) {
            self.dark = !self.dark;
            ctx.set_theme(theme);
        }
    }

    // ------------------------------------------------------------------ sidebar

    /// Only icons, or icons with names, depending on how far the `menu` animation is.
    fn rail(&mut self, ui: &mut Ui, menu: Menu) {
        let p = pal(ui);
        let r = ui.max_rect();
        ui.set_clip_rect(ui.clip_rect().intersect(r));
        const SIDE: f32 = 40.0;
        const X: f32 = 13.0;
        let y0 = r.top() + self.lay.header_h() / 2.0;
        let logo = Rect::from_center_size(pos2(r.left() + RAIL / 2.0, y0), Vec2::splat(30.0));
        // The BuckMe logo opens and closes the menu.
        let area = Rect::from_min_max(pos2(r.left() + X - 3.0, y0 - 23.0), pos2(r.right() - X + 3.0, y0 + 23.0));
        let resp = ui.interact(area, ui.scope_id().with("logo"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let name = if self.menu.open { t!("Close menu") } else { t!("Open menu") };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if resp.hovered() {
            ui.painter().rect_filled(area, egui::CornerRadius::same(12), p.tint);
        }
        if resp.clicked() {
            self.menu.open = !self.menu.open;
        }
        let press = ui.ctx().animate_bool_with_time(resp.id.with("press"), resp.is_pointer_button_down_on(), 0.08);
        let text = Rect::from_min_size(pos2(logo.right() + 9.0, y0 - 8.0), vec2(18.0 * menu::TEXT_RATIO, 18.0));
        menu.text(ui, text, p.brand);
        menu.symbol(ui, logo.shrink(2.5 * press), p.brand);

        // The highlight slides from one item to the other.
        let y_items = r.top() + self.lay.header_h() + 14.0;
        let y_theme = r.bottom() - X - SIDE;
        let y_settings = y_theme - SIDE - 6.0;
        let y_selected = if self.tab == Tab::Config { y_settings - y_items } else { (SIDE + 6.0) * self.tab as u8 as f32 };
        let (a, b) = slide(ui.ctx(), ui.scope_id().with("highlight"), (y_selected, y_selected + SIDE));
        let highlight_rect = Rect::from_min_max(pos2(r.left() + X, y_items + a), pos2(r.right() - X, y_items + b));
        // Painted once, under the icons, so it also shows between two items.
        ui.painter().rect_filled(highlight_rect, egui::CornerRadius::same(10), p.accent);

        let item = |ui: &mut Ui, i: usize, y: f32, icon: Icon, active: bool, name: &str| -> bool {
            let rect = Rect::from_min_max(pos2(r.left() + X, y), pos2(r.right() - X, y + SIDE));
            let resp = ui.interact(rect, ui.scope_id().with(name), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, name));
            let mouse = ui.ctx().animate_bool_with_time(resp.id.with("mouse"), resp.hovered() && !active, 0.1);
            let covered = (rect.intersect(highlight_rect).height() / SIDE).clamp(0.0, 1.0);
            let fg = p.text.lerp_to_gamma(p.brand, mouse).lerp_to_gamma(p.on_accent, covered);
            ui.painter().rect_filled(rect, egui::CornerRadius::same(10), p.tint.gamma_multiply(mouse * (1.0 - covered)));
            paint_icon(ui, icon, Rect::from_center_size(pos2(rect.left() + SIDE / 2.0, rect.center().y), Vec2::splat(18.0)), fg);
            let (alpha, missing) = menu.name(i);
            if alpha > 0.0 {
                let g = galley(ui, name, 14.0, 580.0, Color32::PLACEHOLDER);
                let pos = pos2(rect.left() + SIDE + 2.0 - 14.0 * missing, rect.center().y - g.size().y / 2.0);
                ui.painter().galley(pos, g, fg.gamma_multiply(alpha));
            }
            let clicked = resp.clicked();
            if !menu.open {
                resp.on_hover_text(name);
            }
            clicked
        };

        for (i, t) in Tab::ALL.into_iter().chain([Tab::Config]).enumerate() {
            let y = if t == Tab::Config { y_settings } else { y_items + (SIDE + 6.0) * i as f32 };
            if item(ui, i, y, t.icon(), self.tab == t, t.short_name()) && self.tab != t {
                self.go(t);
                // Over the page, the menu gets out of the way after a choice.
                self.menu.open &= self.menu_fits;
            }
        }
        if let Status::New(version) = self.updates.status() {
            self.update_button(ui, menu, pos2(r.left() + X, y_settings - SIDE - 6.0), r.width() - 2.0 * X, &version);
        }
        let (icon, name) = if self.dark { (Icon::Sun, t!("Light theme")) } else { (Icon::Moon, t!("Dark theme")) };
        if item(ui, Tab::ALL.len() + 1, y_theme, icon, false, name) {
            let ctx = ui.ctx().clone();
            let middle = pos2(r.left() + X + SIDE / 2.0, y_theme + SIDE / 2.0);
            self.switch_theme(&ctx, middle);
        }
    }

    /// Only shows when there is a new version, and only opens the project page:
    /// downloading is up to the user.
    fn update_button(&self, ui: &mut Ui, menu: Menu, corner: egui::Pos2, width: f32, version: &str) {
        let rect = Rect::from_min_size(corner, vec2(width, 40.0));
        let resp = ui.interact(rect, ui.scope_id().with("update"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Update available")));
        let mouse = ui.ctx().animate_bool_with_time(resp.id.with("mouse"), resp.hovered(), 0.1);
        let (a, b) = (Color32::from_rgb(0x5b, 0x2b, 0xc4), Color32::from_rgb(0xb0, 0x2f, 0xd0));
        ui.painter().rect_filled(rect, egui::CornerRadius::same(10), a.lerp_to_gamma(b, 0.45 + 0.55 * mouse));
        paint_icon(ui, Icon::Download, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(18.0)), Color32::WHITE);
        let (alpha, missing) = menu.name(Tab::ALL.len());
        if alpha > 0.0 {
            let g = galley(ui, t!("Update"), 14.0, 650.0, Color32::PLACEHOLDER);
            let pos = pos2(rect.left() + 42.0 - 14.0 * missing, rect.center().y - g.size().y / 2.0);
            ui.painter().galley(pos, g, Color32::WHITE.gamma_multiply(alpha));
        }
        if resp.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(PAGE_URL));
        }
        // beside the button, so it does not cover Settings
        let mut tip = egui::Tooltip::for_enabled(&resp);
        tip.popup = tip.popup.align(egui::RectAlign::RIGHT);
        tip.show(|ui| ui.label(t!("Version {version} is available. Click to see it on GitHub.", version = version)));
    }

    /// Starts the theme change. Repeated clicks are ignored: the screen would be captured
    /// in the middle of the previous animation, with both themes mixed.
    fn switch_theme(&mut self, ctx: &egui::Context, middle: egui::Pos2) {
        if !animate(ctx) {
            self.set_dark(ctx, !self.dark);
        } else if self.theme_swap.is_none() && ctx.input(|i| i.time) >= self.theme_free_at {
            self.theme_swap = Some(ThemeSwap::ask_for(ctx, middle, !self.dark));
        }
    }

    /// Changes the theme with a circle that grows from the button: the picture of the old
    /// screen stays over the new one, with an ever larger hole.
    fn animate_theme(&mut self, ctx: &egui::Context) {
        let Some(mut t) = self.theme_swap.take() else { return };
        let now = ctx.input(|i| i.time);
        if t.shot.is_none() {
            let ready = t.arrived.lock().unwrap().take();
            if let Some(img) = ready {
                t.shot = Some(ctx.load_texture("old-theme", img, egui::TextureOptions::LINEAR));
            } else if now - t.start < 0.4 {
                ctx.request_repaint();
                self.theme_swap = Some(t);
                return;
            }
            // If the picture never comes, changes at once, without animation.
            t.start = now;
            self.theme_free_at = now + THEME_DURATION + 0.25;
            self.set_dark(ctx, t.dark);
        }
        let Some(shot) = &t.shot else { return };
        let k = ((now - t.start) / THEME_DURATION) as f32;
        if k >= 1.0 {
            return;
        }
        let k = if k < 0.5 { 4.0 * k * k * k } else { 1.0 - (2.0 - 2.0 * k).powi(3) / 2.0 };
        let screen = ctx.content_rect();
        let far = [screen.left_top(), screen.right_top(), screen.left_bottom(), screen.right_bottom()]
            .into_iter()
            .map(|c| c.distance(t.middle))
            .fold(0.0, f32::max);
        let radius = far * k;
        let mut m = egui::Mesh::with_texture(shot.id());
        const N: u32 = 96;
        for i in 0..=N {
            let dir = Vec2::angled(i as f32 / N as f32 * std::f32::consts::TAU);
            // soft 1.5 point edge, so the circle does not look jagged
            for (d, color) in [(radius, Color32::TRANSPARENT), (radius + 1.5, Color32::WHITE), (far * 1.2 + 4.0, Color32::WHITE)] {
                let pos = t.middle + dir * d;
                let uv = ((pos - screen.min) / screen.size()).to_pos2();
                m.vertices.push(egui::epaint::Vertex { pos, uv, color: color });
            }
            if i < N {
                let a = i * 3;
                for (x, y) in [(a, a + 1), (a + 1, a + 2)] {
                    m.indices.extend([x, y, x + 3, y, y + 3, x + 3]);
                }
            }
        }
        ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::NULL.with("theme_switch"))).add(m);
        ctx.request_repaint();
        self.theme_swap = Some(t);
    }

    // ------------------------------------------------------------------ header

    fn header(&mut self, ui: &mut Ui) {
        let l = self.lay;
        let rect = ui.max_rect();
        // The header is the title bar: drags the window and maximizes on double click.
        let ctx = ui.ctx().clone();
        let drag = ui.interact(rect.expand2(vec2(l.pad(), 0.0)), ui.scope_id().with("title_bar"), Sense::click_and_drag());
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        // window buttons, against the right corner
        let ww = 3.0 * WIN_BTN + 2.0 * 4.0;
        let wr = Rect::from_min_max(pos2(rect.right() - ww + 6.0, rect.top()), pos2(rect.right() + 6.0, rect.bottom()));
        window_controls(ui, wr);
        // thin divider between the header content and the window buttons
        let dx = wr.left() - 14.0;
        ui.painter().line_segment([pos2(dx, rect.center().y - 12.0), pos2(dx, rect.center().y + 12.0)], egui::Stroke::new(1.0, pal(ui).line));
        let since = ctx.graphics_mut(|g| g.entry(ui.layer_id()).next_idx());
        self.page_header(ui, Rect::from_min_max(rect.min, pos2(dx - 14.0, rect.bottom())));
        let window = Rect::from_min_max(pos2(rect.left() - l.pad(), rect.top()), pos2(dx - 1.0, rect.bottom()));
        self.transition.apply(&ctx, ui.layer_id(), since, window, Phase::TopBar);
    }

    /// The part of the header that changes from page to page.
    fn page_header(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui);
        let mut left = child(ui, rect, Layout::left_to_right(Align::Center));
        let title = if self.lay.compact() { 18.0 } else { 21.0 };
        left.label(rt(self.tab.title(), title, 630.0, p.ink).extra_letter_spacing(-0.65));
        let mut right = child(ui, rect, Layout::right_to_left(Align::Center));
        right.spacing_mut().item_spacing.x = 16.0;
        if self.tab == Tab::Categories
            && ActionButton::new(Btn::Primary, t!("New category")).icon(Icon::Plus).show(&mut right).clicked()
        {
            let kind = if self.cat_tab == 2 { Kind::Income } else { Kind::Expense };
            let f = CatForm::new(&self.data, None, kind);
            self.open(Dialog::Category(f));
        }
        // The home page is always about today: it shows the balances instead of the month.
        if self.tab == Tab::Home {
            self.header_balances(&mut right);
            return;
        }
        if self.tab == Tab::Config {
            if let Some(tab) = segment(&mut right, &[t!("General"), t!("Mascot"), t!("Data")], self.config_tab, SegStyle::Brand, None, false) {
                self.switch_settings_tab(tab);
            }
            return;
        }
        // Exchange is about today too: this is where the app currency is chosen.
        if self.tab == Tab::Exchange {
            let text = t!("Main currency: {currency}", currency = main_currency().name());
            if ActionButton::new(Btn::Default, &text).icon(Icon::SlidersHorizontal).show(&mut right).clicked() {
                self.open(Dialog::Currency(main_currency().code));
            }
            return;
        }
        // month picker
        let (mr, _) = right.allocate_exact_size(vec2(242.0, 36.0), Sense::hover());
        right.painter().rect(mr, egui::CornerRadius::same(8), p.card, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
        let mut m = child(&mut right, mr.shrink2(vec2(3.0, 0.0)), Layout::left_to_right(Align::Center));
        m.spacing_mut().item_spacing.x = 8.0;
        if icon_button(&mut m, Icon::ChevronLeft, t!("Previous month"), false).clicked() {
            self.go_to_month(add_months(self.month, -1));
        }
        let (tr, month) = m.allocate_exact_size(vec2(156.0, 30.0), Sense::click());
        month.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("Pick the month")));
        if month.hovered() {
            m.painter().rect_filled(tr, egui::CornerRadius::same(7), p.soft);
        }
        paint_icon(&m, Icon::CalendarDays, Rect::from_center_size(pos2(tr.left() + 14.0, tr.center().y), Vec2::splat(16.0)), p.text);
        text_at(&m, tr.center() + vec2(10.0, 0.0), egui::Align2::CENTER_CENTER, month_label(self.month), 13.0, 630.0, p.ink);
        let month = month.on_hover_cursor(CursorIcon::PointingHand);
        let chosen = choose_month(&m, &month, self.month, |ym| {
            let f = self.data.bills_in(ym);
            match (f.installments, f.open_count) {
                (0, _) => None,
                (_, 0) => Some((p.good, t!("Bills paid").to_string())),
                _ => Some((p.brand, t!("{amount} to pay", amount = money_text(f.missing())))),
            }
        });
        if let Some(ym) = chosen {
            self.go_to_month(ym);
            self.focus_month = true;
        }
        if icon_button(&mut m, Icon::ChevronRight, t!("Next month"), false).clicked() {
            self.go_to_month(add_months(self.month, 1));
        }
        if self.month != Self::current_month() && ActionButton::new(Btn::Default, t!("Current month")).show(&mut right).clicked() {
            self.go_to_month(Self::current_month());
        }
    }

    // ------------------------------------------------------------------ footer

    fn footer(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let rect = ui.max_rect();
        let mut left = child(ui, rect, Layout::left_to_right(Align::Center));
        if let Some((msg, err, t)) = &self.status {
            let ttl = if *err { 15.0 } else { 4.5 };
            if t.elapsed().as_secs_f32() < ttl {
                left.add(egui::Label::new(rt(msg.as_str(), 12.0, 500.0, if *err { p.bad } else { p.good })).truncate());
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
        let mut right = child(ui, rect, Layout::right_to_left(Align::Center));
        right.spacing_mut().item_spacing.x = 8.0;
        let (text, color, tip) = self.cloud.status(p, self.dark);
        if ActionButton::new(Btn::Link, text).icon(Icon::Database).font(12.5).show(&mut right).on_hover_text(tip).clicked() {
            if self.resume_relink() {
                // the dialog opens as soon as the database answers
            } else if self.cloud.online() {
                self.open(Dialog::Bank(DatabaseForm::default()));
            } else {
                self.open_storage();
            }
        }
        dot(&mut right, color);
    }

    // ------------------------------------------------------------------ saving the forms

    /// Saves the transaction form. Returns true when it worked.
    /// The expense and income form, the same on every page.
    fn new_entry(&mut self, kind: Kind, account: Option<u64>) {
        // Home has no month to pick: it is always the current one.
        let month = if self.tab == Tab::Home { Self::current_month() } else { self.month };
        self.open(Dialog::Tx(TxForm::new(&self.data, kind, month, account)));
    }

    fn new_bill(&mut self) {
        self.new_entry(Kind::Expense, None);
        if let Some(Dialog::Tx(f)) = &mut self.dialog {
            f.to_pay = true;
        }
    }

    fn submit_tx(&mut self, f: &mut TxForm) -> bool {
        let amount = match parse_money(&f.amount) {
            Some(v) if v != 0 => v.abs(),
            _ => {
                f.error = Some(t!("Type an amount above zero, such as {amount}.", amount = format_plain(120_50)));
                return false;
            }
        };
        let Some(date) = parse_date(&f.date) else {
            f.error = Some(t!("Use a valid date, such as {date}.", date = calendar::date_example()));
            return false;
        };
        let description = if f.description.trim().is_empty() {
            self.data.category_name(f.category)
        } else {
            f.description.trim().to_string()
        };
        let notes = f.notes.trim().to_string();
        let today = Local::now().date_naive();

        if let Some(id) = f.editing {
            if let Some(t) = self.data.transactions.iter_mut().find(|t| t.id == id) {
                t.date = date;
                t.description = description;
                t.amount_cents = amount;
                t.kind = f.kind;
                t.category_id = f.category;
                t.payment = f.payment.clone();
                t.notes = notes;
                t.account_id = f.account;
                t.fix_bill(today);
                self.set_status(t!("Transaction updated."), false);
            } else {
                self.set_status(t!("This transaction was deleted on another device."), true);
            }
        } else {
            let n = f.times.clamp(1, 120);
            let expense = f.kind == Kind::Expense;
            let to_pay = f.to_pay && expense;
            let cash = self.data.account(f.account).map(|a| a.kind) == Some(AccountKind::Cash);
            let payment = if f.payment.is_empty() && cash && !to_pay { "cash".into() } else { f.payment.clone() };
            for i in 0..n {
                let id = self.data.new_id();
                let mut t = Transaction {
                    id,
                    date: add_months_date(date, i as i32),
                    description: if n > 1 && f.number_them { format!("{description} ({}/{n})", i + 1) } else { description.clone() },
                    amount_cents: amount,
                    kind: f.kind,
                    category_id: f.category,
                    payment: payment.clone(),
                    notes: notes.clone(),
                    account_id: f.account,
                    is_bill: expense && (to_pay || n > 1),
                    paid_on: None,
                };
                t.fix_bill(today);
                // paid installment: only the ones due until today
                if t.is_bill && !to_pay && t.date <= today {
                    t.paid_on = Some(t.date);
                }
                self.data.transactions.push(t);
            }
            let ym = (date.year(), date.month());
            let mut msg = match (n, expense) {
                (1, _) if to_pay => t!("Bill of {amount} added", amount = format_money(amount)),
                (1, true) => t!("Expense of {amount} added", amount = format_money(amount)),
                (1, false) => t!("Income of {amount} added", amount = format_money(amount)),
                (_, true) => t!("{name}: {n} installments of {amount} added", name = description, n = n, amount = format_money(amount)),
                (_, false) => t!("Income of {amount} added to {n} months", amount = format_money(amount), n = n),
            };
            if n == 1 && ym != self.month {
                msg.push_str(&format!(" · {}", month_label(ym)));
            }
            self.set_status(msg, false);
        }
        self.dirty = true;
        true
    }

    fn submit_payment(&mut self, f: &mut PayForm) -> bool {
        let Some(data) = parse_date(&f.date) else {
            f.error = Some(t!("Use a valid date, such as {date}.", date = calendar::date_example()));
            return false;
        };
        if data > Local::now().date_naive() {
            f.error = Some(t!("The payment cannot be on a future day.").into());
            return false;
        }
        let mut total = 0;
        for t in self.data.transactions.iter_mut().filter(|t| t.to_pay() && f.ids.contains(&t.id)) {
            t.paid_on = Some(data);
            t.account_id = f.account;
            total += t.amount_cents;
        }
        let account = self.data.account_name(f.account);
        self.set_status(t!("{amount} paid from {account}.", amount = format_money(total), account = account), false);
        self.dirty = true;
        true
    }

    fn create_account(&mut self, f: &mut AcctForm) -> bool {
        let name = f.name.trim().to_string();
        if name.is_empty() || self.data.find_account(&name).is_some() {
            f.error = Some(t!("Choose a new name for the account.").into());
            return false;
        }
        let initial = if f.initial.trim().is_empty() { Some(0) } else { parse_money(&f.initial) };
        let Some(initial) = initial else {
            f.error = Some(t!("Check the amount. A valid example: {amount}", amount = format_plain(1234_56)));
            return false;
        };
        let color = PALETTE[(self.data.accounts.len() * 5 + 5) % PALETTE.len()];
        let id = self.data.add_account(&name, f.kind, color);
        if initial != 0 {
            let tid = self.data.new_id();
            self.data.transfers.push(Transfer {
                id: tid,
                date: Local::now().date_naive(),
                from: if initial < 0 { Some(id) } else { None },
                to: if initial > 0 { Some(id) } else { None },
                amount_cents: initial.abs(),
                description: t!("Opening balance").into(),
            });
        }
        self.open_statement(Some(id));
        self.set_status(t!("Account “{name}” created.", name = name), false);
        self.dirty = true;
        true
    }

    fn submit_mov(&mut self, f: &mut MovForm) -> bool {
        let Some(date) = parse_date(&f.date) else {
            f.error = Some(t!("Use a valid date, such as {date}.", date = calendar::date_example()));
            return false;
        };
        let Some(acc) = f.account.filter(|id| self.data.account(Some(*id)).is_some()) else {
            f.error = Some(t!("Choose an account.").into());
            return false;
        };
        let value = parse_money(&f.amount);
        let positive = value.filter(|v| *v != 0).map(|v| v.abs());
        let desc = f.description.trim().to_string();
        let acc_name = self.data.account_name(Some(acc));
        let bad_value = t!("Check the amount. A valid example: {amount}", amount = format_plain(1234_56));

        match f.mode {
            MovMode::Transfer => {
                let Some(to) = f.to_account.filter(|id| self.data.account(Some(*id)).is_some()) else {
                    f.error = Some(t!("Choose the account it goes to.").into());
                    return false;
                };
                if to == acc {
                    f.error = Some(t!("Choose two different accounts.").into());
                    return false;
                }
                let Some(amount) = positive else {
                    f.error = Some(bad_value);
                    return false;
                };
                let id = self.data.new_id();
                self.data.transfers.push(Transfer {
                    id,
                    date,
                    from: Some(acc),
                    to: Some(to),
                    amount_cents: amount,
                    description: desc,
                });
                let to_name = self.data.account_name(Some(to));
                self.set_status(t!("{amount} moved from {from} to {to}.", amount = format_money(amount), from = acc_name, to = to_name), false);
            }
            MovMode::Adjust => {
                let Some(target) = value else {
                    f.error = Some(bad_value);
                    return false;
                };
                let diff = target - self.data.account_balance(acc, date);
                if diff == 0 {
                    self.set_status(t!("The balance of {account} is already right.", account = acc_name), false);
                    return true;
                }
                let id = self.data.new_id();
                self.data.transfers.push(Transfer {
                    id,
                    date,
                    from: if diff < 0 { Some(acc) } else { None },
                    to: if diff > 0 { Some(acc) } else { None },
                    amount_cents: diff.abs(),
                    description: String::new(),
                });
                self.set_status(
                    t!("Balance of {account} fixed to {amount} (adjusted by {change}).", account = acc_name, amount = format_money(target), change = money_text(diff)),
                    false,
                );
            }
        }
        self.open_statement(Some(acc));
        self.dirty = true;
        true
    }

    // ------------------------------------------------------------------ CSV

    fn export_csv(&mut self) {
        let name = format!("transactions-{}.csv", Local::now().format("%Y-%m-%d"));
        let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name(&name).save_file() else {
            return;
        };
        // Excel opens it directly: the BOM keeps the accents, and where the comma is the
        // decimal mark it separates the columns with semicolons
        let sep = if i18n::formats().decimal == ',' { ";" } else { "," };
        let mut out = format!("\u{feff}{}\r\n", CSV_COLUMNS.map(|c| csv_field(i18n::tr(c))).join(sep));
        let mut txs: Vec<&Transaction> = self.data.transactions.iter().collect();
        txs.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
        for t in &txs {
            let cols = [
                format_date(t.date),
                csv_field(&t.description),
                t.kind.label().to_string(),
                csv_field(&self.data.category_name(t.category_id)),
                csv_field(&self.data.account_name(t.account_id)),
                csv_field(payment_name(&t.payment)),
                format_plain(t.signed()),
                csv_field(&t.notes),
            ];
            out.push_str(&cols.join(sep));
            out.push_str("\r\n");
        }
        match std::fs::write(&path, out) {
            Ok(()) => self.set_status(tn!(txs.len(), "{n} transaction exported to {path}", "{n} transactions exported to {path}", path = path.display()), false),
            Err(e) => self.set_status(t!("Could not export: {error}", error = e), true),
        }
    }

    fn import_csv(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file() else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => return self.set_status(t!("Could not open the file: {error}", error = e), true),
        };
        // Many banks export Latin-1 instead of UTF-8
        let text = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
        };
        let text = text.trim_start_matches('\u{feff}');
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(first) = lines.first() else {
            return self.set_status(t!("The file is empty."), true);
        };
        let sep = if first.contains(';') {
            ';'
        } else if first.contains('\t') {
            '\t'
        } else {
            ','
        };
        let header: Vec<String> = parse_csv_line(first, sep).iter().map(|h| without_accents(h.trim())).collect();
        let (date_col, amount_col) = (csv_column(&header, "Date"), csv_column(&header, "Amount"));
        let has_header = date_col.is_some() && amount_col.is_some();
        let (date_col, amount_col) = if has_header { (date_col, amount_col) } else { (Some(0), Some(2)) };
        let description_col = if has_header { csv_column(&header, "Description") } else { Some(1) };
        let [kind_col, category_col, payment_col, account_col, notes_col] =
            ["Type", "Category", "Payment", "Account", "Notes"].map(|c| if has_header { csv_column(&header, c) } else { None });
        let rows: Vec<Vec<String>> = lines.iter().skip(has_header as usize).map(|l| parse_csv_line(l, sep)).collect();
        let order = DateOrder::of(rows.iter().filter_map(|r| r.get(date_col?)).map(|s| s.trim()));

        let (mut added, mut dup, mut bad) = (0, 0, 0);
        for cols in rows {
            let get = |i: Option<usize>| i.and_then(|i| cols.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
            let (Some(date), Some(value)) = (parse_date_in(&get(date_col), order), parse_money(&get(amount_col))) else {
                bad += 1;
                continue;
            };
            if value == 0 {
                bad += 1;
                continue;
            }
            let kind_text = without_accents(&get(kind_col));
            let kind = if !kind_text.is_empty() {
                if i18n::is_translation(&kind_text, "Income") || ["cred", "income", "entrada", "receita", "deposit"].iter().any(|w| kind_text.contains(w)) {
                    Kind::Income
                } else {
                    Kind::Expense
                }
            } else if value < 0 {
                Kind::Expense
            } else {
                Kind::Income
            };
            let amount = value.abs();
            let mut description = get(description_col);
            if description.is_empty() {
                description = t!("(no description)").into();
            }
            let duplicate = self.data.transactions.iter().any(|t| {
                t.date == date && t.amount_cents == amount && t.kind == kind && t.description.eq_ignore_ascii_case(&description)
            });
            if duplicate {
                dup += 1;
                continue;
            }
            let cat_name = get(category_col);
            let category = if cat_name.is_empty() || i18n::is_translation(&cat_name, "No category") {
                self.data.guess_category(&description, kind)
            } else {
                match self.data.find_category(&cat_name, kind) {
                    Some(id) => Some(id),
                    None => {
                        let color = self.data.next_color();
                        Some(self.data.add_category(&cat_name, kind, color, 0))
                    }
                }
            };
            let payment = payment_code(&get(payment_col));
            let account_text = get(account_col);
            let account = if !account_text.is_empty() && !i18n::is_translation(&account_text, "No account") {
                match self.data.find_account(&account_text) {
                    Some(id) => Some(id),
                    None => {
                        let k = if i18n::is_translation(&account_text, "Cash") { AccountKind::Cash } else { AccountKind::Bank };
                        let color = self.data.next_color();
                        Some(self.data.add_account(&account_text, k, color))
                    }
                }
            } else if payment == "cash" {
                self.data.cash_account()
            } else {
                // imported statement without an account column: goes to the filtered account, or the bank one
                self.filter_account.or(self.data.default_account())
            };
            let id = self.data.new_id();
            self.data.transactions.push(Transaction {
                id,
                date,
                description,
                amount_cents: amount,
                kind,
                category_id: category,
                payment,
                notes: get(notes_col),
                account_id: account,
                is_bill: false,
                paid_on: None,
            });
            self.data.transactions.last_mut().unwrap().fix_bill(Local::now().date_naive());
            added += 1;
        }
        self.dirty = true;
        let mut msg = tn!(added, "{n} transaction imported", "{n} transactions imported");
        if dup > 0 {
            msg.push_str(&format!(", {}", tn!(dup, "{n} repeated one skipped", "{n} repeated ones skipped")));
        }
        if bad > 0 {
            msg.push_str(&format!(", {}", tn!(bad, "{n} line not understood", "{n} lines not understood")));
        }
        self.set_status(msg, added == 0);
    }
}

impl eframe::App for FinApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        enable_animations(&ctx, self.preferences.animations);
        self.follow_windows(&ctx);
        self.transition.frame(&ctx);
        // With the sidebar open, the screens adapt to the remaining width.
        // In a narrow window, the menu opens over them.
        let used_to_fit = std::mem::replace(&mut self.menu_fits, screen.width() >= 1100.0);
        self.menu.open &= self.menu_fits || !used_to_fit;
        self.menu.frame(&ctx);
        let (menu, fits) = (self.menu, self.menu_fits);
        let extra = ((RAIL_OPEN - RAIL) * menu.width()).round();
        // Fonts and spacing start as they will end, so nothing jumps during the animation.
        let end = if fits && menu.open { RAIL_OPEN - RAIL } else { 0.0 };
        self.lay = Lay { w: screen.width() - end, h: screen.height() };
        let l = self.lay;
        let p = pal_of(self.dark);
        self.sync_now(&ctx);
        let wake = ctx.clone();
        self.exchange.frame(move |d| wake.request_repaint_after(d));
        let wake = ctx.clone();
        self.updates.check(move || wake.request_repaint());
        set_main_currency(&self.data.currency);

        egui::Panel::left("rail")
            .resizable(false)
            .exact_size(if fits { RAIL + extra } else { RAIL })
            .frame(Frame::new().fill(p.rail))
            .show(ui, |ui| self.rail(ui, if fits { menu } else { Menu::CLOSED }));
        if !fits && menu.width() > 0.0 {
            let r = Rect::from_min_size(screen.min, vec2(RAIL + extra, screen.height()));
            egui::Area::new(egui::Id::NULL.with("menu_overlay")).order(egui::Order::Middle).fixed_pos(r.min).show(&ctx, |ui| {
                // Clicking outside closes the menu.
                let outside = ui.interact(screen, ui.scope_id().with("outside"), Sense::click());
                ui.painter().rect_filled(screen, 0, Color32::from_black_alpha((70.0 * menu.width().clamp(0.0, 1.0)) as u8));
                self.menu.open &= !outside.clicked();
                ui.painter().rect_filled(r, 0, p.rail);
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| self.rail(ui, menu));
            });
        }
        egui::Panel::top("header")
            .resizable(false)
            .exact_size(l.header_h())
            .frame(Frame::new().fill(p.bg).inner_margin(Margin::symmetric(l.pad() as i8, 0)))
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("footer")
            .resizable(false)
            .exact_size(36.0)
            .frame(Frame::new().fill(p.bg).inner_margin(Margin::symmetric(l.pad() as i8, 0)))
            .show(ui, |ui| self.footer(ui));

        let (top, bottom) = if self.tab == Tab::Dashboard {
            let g = if l.short() { 10.0 } else { l.vh(1.75).clamp(10.0, 18.0) };
            (g, g)
        } else if l.tiny() {
            (12.0, 8.0)
        } else {
            (22.0, 20.0)
        };
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(p.bg).inner_margin(Margin {
                left: l.pad() as i8,
                right: l.pad() as i8,
                top: top as i8,
                bottom: bottom as i8,
            }))
            .show(ui, |ui| {
                self.view_h = ui.available_height();
                let since = ctx.graphics_mut(|g| g.entry(ui.layer_id()).next_idx());
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    match self.tab {
                        Tab::Home => self.home(ui),
                        Tab::Bills => self.bills(ui),
                        Tab::Dashboard => self.dashboard(ui),
                        Tab::Accounts => self.accounts(ui),
                        Tab::Transactions => self.transactions_page(ui),
                        Tab::Categories => self.categories_page(ui),
                        Tab::Exchange => self.exchange_page(ui),
                        Tab::Config => self.settings_page(ui),
                    }
                });
                let window = ui.max_rect().expand2(vec2(l.pad(), 0.0)).with_min_y(ui.max_rect().top() - top).with_max_y(ui.max_rect().bottom() + bottom);
                self.transition.apply(&ctx, ui.layer_id(), since, window, Phase::Page);
            });

        let mut leaving = std::mem::take(&mut self.leaving);
        leaving.track(&ctx, || self.dialogs(&ctx));
        self.leaving = leaving;
        window_frame(&ctx, &p);
        self.animate_theme(&ctx);
        // The state changes mid-frame (e.g. active button already drawn): draw once more.
        if ctx.input(|i| i.pointer.any_released() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))) {
            ctx.request_repaint();
        }
        if self.dirty {
            self.save();
        }
    }

    fn on_exit(&mut self) {
        self.last_sync();
    }
}

// ---------------------------------------------------------------------- window without the Windows frame

const WIN_BTN: f32 = 36.0;

/// Width of the sidebar with icons only and with names.
const RAIL: f32 = 66.0;
const RAIL_OPEN: f32 = 196.0;

/// Minimize, maximize/restore and close, centered in the header.
/// The icons are vector drawings (thin lines, as in Windows 11).
fn window_controls(ui: &mut Ui, rect: Rect) {
    let p = pal(ui);
    let ctx = ui.ctx().clone();
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let tips = [t!("Minimize"), if max { t!("Restore") } else { t!("Maximize") }, t!("Close")];
    for (i, tip) in tips.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + (WIN_BTN + 4.0) * i as f32, rect.center().y - WIN_BTN / 2.0), Vec2::splat(WIN_BTN));
        let resp = ui
            .interact(r, ui.scope_id().with(("window", i)), Sense::click())
            .on_hover_text(tip)
            .on_hover_cursor(CursorIcon::PointingHand);
        let close = i == 2;
        let down = resp.is_pointer_button_down_on();
        let (bg, fg) = match (close, resp.hovered()) {
            (true, true) => (Some(if down { Color32::from_rgb(0xa9, 0x24, 0x18) } else { Color32::from_rgb(0xd9, 0x3a, 0x2b) }), Color32::WHITE),
            (false, true) => (Some(if down { p.line } else { p.soft }), p.ink),
            _ => (None, p.text),
        };
        let painter = ui.painter();
        if let Some(bg) = bg {
            painter.rect_filled(r, egui::CornerRadius::same(9), bg);
        }
        let c = r.center();
        let st = egui::Stroke::new(1.4, fg);
        match i {
            0 => {
                painter.line_segment([pos2(c.x - 5.5, c.y), pos2(c.x + 5.5, c.y)], st);
            }
            1 if max => {
                // restore: two overlapping windows
                let front = Rect::from_center_size(pos2(c.x - 1.2, c.y + 1.2), Vec2::splat(8.5));
                painter.rect_stroke(front, egui::CornerRadius::same(2), st, egui::StrokeKind::Middle);
                let (x0, y0, x1, y1) = (front.left() + 2.6, front.top() - 2.6, front.right() + 2.6, front.bottom() - 2.6);
                painter.add(egui::Shape::line(
                    vec![pos2(x0, front.top()), pos2(x0, y0 + 1.0), pos2(x0 + 1.0, y0), pos2(x1 - 2.0, y0), pos2(x1, y0 + 2.0), pos2(x1, y1), pos2(front.right(), y1)],
                    st,
                ));
            }
            1 => {
                painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), egui::CornerRadius::same(2), st, egui::StrokeKind::Middle);
            }
            _ => {
                let d = 5.0;
                painter.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], st);
                painter.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], st);
            }
        }
        if resp.clicked() {
            let cmd = match i {
                0 => egui::ViewportCommand::Minimized(true),
                1 => egui::ViewportCommand::Maximized(!max),
                _ => egui::ViewportCommand::Close,
            };
            ctx.send_viewport_cmd(cmd);
        }
    }
}

/// Thin window outline and resize borders (the window has no Windows frame).
fn window_frame(ctx: &egui::Context, p: &Pal) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (max, full) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
    if max || full {
        return;
    }
    let r = ctx.content_rect();
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("outline")))
        .rect_stroke(r, egui::CornerRadius::ZERO, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    const B: f32 = 5.0;
    const CORNER: f32 = 12.0;
    let (l, rt, t, b) = (pos.x - r.left() < B, r.right() - pos.x < B, pos.y - r.top() < B, r.bottom() - pos.y < B);
    let (lc, rc, tc, bc) = (pos.x - r.left() < CORNER, r.right() - pos.x < CORNER, pos.y - r.top() < CORNER, r.bottom() - pos.y < CORNER);
    let dir = if (t && lc) || (l && tc) {
        Some((D::NorthWest, C::ResizeNorthWest))
    } else if (t && rc) || (rt && tc) {
        Some((D::NorthEast, C::ResizeNorthEast))
    } else if (b && lc) || (l && bc) {
        Some((D::SouthWest, C::ResizeSouthWest))
    } else if (b && rc) || (rt && bc) {
        Some((D::SouthEast, C::ResizeSouthEast))
    } else if t {
        Some((D::North, C::ResizeNorth))
    } else if b {
        Some((D::South, C::ResizeSouth))
    } else if l {
        Some((D::West, C::ResizeWest))
    } else if rt {
        Some((D::East, C::ResizeEast))
    } else {
        None
    };
    if let Some((d, c)) = dir {
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
        }
    }
}

#[cfg(test)]
mod shots {
    use egui_kittest::kittest::Queryable;
    use super::*;

    /// Takes pictures of the screens without opening a window, with data that is not the user's:
    /// `BUCKME_SCREENSHOTS=<folder> BUCKME_DATA=<sample> cargo test shoot_`.
    #[test]
    fn shoot_screens() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        assert!(std::env::var_os("BUCKME_DATA").is_some(), "point BUCKME_DATA to sample data");
        for (size, w, h) in [("big", 1280.0, 840.0), ("small", 960.0, 640.0)] {
            let mut j = egui_kittest::Harness::builder()
                .with_size(vec2(w, h))
                .with_step_dt(0.05)
                .wgpu()
                .build_eframe(|cc| FinApp::new(cc));
            for (dark, theme) in [(false, "light"), (true, "dark")] {
                let ctx = j.ctx.clone();
                j.state_mut().set_dark(&ctx, dark);
                j.state_mut().dirty = false;
                for (i, t) in Tab::ALL.into_iter().enumerate() {
                    if dark && !matches!(t, Tab::Home | Tab::Dashboard) {
                        continue;
                    }
                    j.state_mut().go(t);
                    j.run_steps(30);
                    j.render().unwrap().save(folder.join(format!("{size}-{theme}-{i}.png"))).unwrap();
                }
            }
        }
    }

    /// Closed menu, menu over the page and the middle of a theme change.
    #[test]
    fn shoot_motion() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h) in [("wide", 1280.0, 840.0), ("narrow", 960.0, 640.0)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.03).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            j.state_mut().set_dark(&ctx, false);
            j.run_steps(30);
            let shot = |j: &mut egui_kittest::Harness<FinApp>, name: &str| {
                j.render().unwrap().save(folder.join(format!("mov-{size}-{name}.png"))).unwrap();
            };
            assert!(!j.state().menu.open, "the menu starts closed");
            shot(&mut j, "home");
            j.state_mut().menu.open = true;
            j.run_steps(25);
            shot(&mut j, "menu");
            j.state_mut().menu.open = false;
            j.run_steps(25);
            let mut seen_ids = 0;
            for i in 0..60 {
                // Several clicks in a row count as one.
                if i < 15 {
                    j.state_mut().switch_theme(&ctx, pos2(33.0, h - 33.0));
                }
                j.step();
                if j.state().theme_swap.as_ref().is_some_and(|t| t.shot.is_some()) {
                    seen_ids += 1;
                    if seen_ids == 7 {
                        shot(&mut j, "theme");
                    }
                }
            }
            assert!(seen_ids > 7, "the theme change did not animate: {seen_ids}");
            assert!(j.state().dark && j.state().theme_swap.is_none());
        }
    }

    /// Page change, dashboard tabs, month and a dialog, frame by frame.
    #[test]
    fn shoot_transitions() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        let mut j = egui_kittest::Harness::builder().with_size(vec2(1280.0, 840.0)).with_step_dt(0.04).wgpu().build_eframe(|cc| FinApp::new(cc));
        let ctx = j.ctx.clone();
        j.state_mut().set_dark(&ctx, true);
        type Action = fn(&mut FinApp);
        let actions: [(&str, Action); 9] = [
            ("menu", |a| a.menu.open = true),
            ("shrink", |a| a.menu.open = false),
            ("page", |a| a.go(Tab::Bills)),
            ("back", |a| a.go(Tab::Home)),
            ("dashboard", |a| a.go(Tab::Dashboard)),
            ("month", |a| a.go_to_month(add_months(a.month, -1))),
            ("categories", |a| a.go(Tab::Categories)),
            ("open", |a| a.new_entry(Kind::Expense, None)),
            ("close", |a| a.dialog = None),
        ];
        std::thread::scope(|save| {
            for (name, action) in actions {
                j.run_steps(15);
                action(j.state_mut());
                for i in 0..16 {
                    j.step();
                    if i < 7 || i == 8 || i == 11 {
                        let (img, path) = (j.render().unwrap(), folder.join(format!("tr-{name}-{i:02}.png")));
                        save.spawn(move || img.save(path).unwrap());
                    }
                }
                assert!(!j.state().transition.moving(), "the transition did not end: {name}");
            }
        });
    }

    /// The calendar of the due date field and the month picker of the header.
    #[test]
    fn shoot_calendar() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h) in [("big", 1280.0, 840.0), ("small", 960.0, 640.0)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            for (dark, theme) in [(false, "light"), (true, "dark")] {
                j.state_mut().set_dark(&ctx, dark);
                j.state_mut().go(Tab::Bills);
                j.run_steps(20);
                j.get_by_label("Pick the month").click();
                j.run_steps(12);
                j.render().unwrap().save(folder.join(format!("cal-{size}-{theme}-month.png"))).unwrap();
                j.get_by_label("Pick the month").click();
                j.run_steps(12);
                j.state_mut().new_bill();
                j.run_steps(12);
                j.get_by_label("Open the calendar").click();
                j.run_steps(12);
                j.render().unwrap().save(folder.join(format!("cal-{size}-{theme}-day.png"))).unwrap();
                j.state_mut().dialog = None;
                j.run_steps(12);
            }
        }
    }

    /// The dashboard in every tab, in other months and without limits, and the limit dialogs.
    #[test]
    fn shoot_dashboard() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h) in [("big", 1280.0, 840.0), ("small", 960.0, 640.0)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            j.state_mut().set_dark(&ctx, size == "big");
            let month = FinApp::current_month();
            j.state_mut().go(Tab::Dashboard);
            let groceries = j.state().data.find_category("Groceries", Kind::Expense);
            type Action = Box<dyn Fn(&mut FinApp)>;
            let scenes: [(&str, Action); 9] = [
                ("charts", Box::new(|a| a.dashboard_tab = 1)),
                ("biggest", Box::new(|a| a.dashboard_tab = 2)),
                ("before", Box::new(move |a| (a.dashboard_tab, a.month) = (0, add_months(month, -1)))),
                ("after", Box::new(move |a| a.month = add_months(month, 1))),
                ("limits", Box::new(move |a| {
                    a.month = month;
                    a.open_limits();
                })),
                ("category", Box::new(move |a| a.dialog = Some(Dialog::Category(CatForm::new(&a.data, groceries, Kind::Expense))))),
                ("many", Box::new(move |a| {
                    a.dialog = None;
                    a.data.categories.iter_mut().filter(|c| c.budget_cents == 0).for_each(|c| c.budget_cents = 123456_00);
                })),
                ("one", Box::new(move |a| a.data.categories.iter_mut().filter(|c| Some(c.id) != groceries).for_each(|c| c.budget_cents = 0))),
                ("empty", Box::new(|a| {
                    a.data.categories.iter_mut().for_each(|c| c.budget_cents = 0);
                })),
            ];
            for (name, action) in scenes {
                action(j.state_mut());
                j.run_steps(25);
                j.render().unwrap().save(folder.join(format!("dashboard-{size}-{name}.png"))).unwrap();
            }
        }
    }

    /// The single form, as each button opens it, and with everything filled in.
    #[test]
    fn shoot_form() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h) in [("big", 1280.0, 840.0), ("small", 960.0, 640.0)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            for (dark, theme) in [(false, "light"), (true, "dark")] {
                j.state_mut().set_dark(&ctx, dark);
                j.state_mut().go(Tab::Home);
                j.run_steps(20);
                for (i, button) in ["Expense", "Income", ""].into_iter().enumerate() {
                    if i == 2 {
                        j.state_mut().new_bill();
                    } else {
                        j.get_by_label(button).click();
                    }
                    j.run_steps(12);
                    assert!(matches!(&j.state().dialog, Some(Dialog::Tx(f)) if f.to_pay == (i == 2) && (f.kind == Kind::Income) == (i == 1)));
                    if i != 0 {
                        if let Some(Dialog::Tx(f)) = &mut j.state_mut().dialog {
                            (f.times, f.plus, f.amount) = (3, true, "250.00".into());
                        }
                        j.run_steps(6);
                    }
                    j.render().unwrap().save(folder.join(format!("form-{size}-{theme}-{i}.png"))).unwrap();
                    j.state_mut().dialog = None;
                    j.run_steps(12);
                }
            }
        }
    }

    #[test]
    fn menu_follows_the_page_order() {
        for (i, t) in Tab::ALL.into_iter().enumerate() {
            assert_eq!(t as usize, i, "{t:?}");
        }
    }

    #[test]
    fn list_order() {
        let k = |v: &&str, _: &str| if v.is_empty() { SortKey::Nothing } else { SortKey::text(v) };
        let mut v = vec!["Leisure", "", "éclair", "Market", "Egg"];
        Sorting::new("x", false).apply(&mut v, |_, v, c| k(v, c));
        assert_eq!(v, ["éclair", "Egg", "Leisure", "Market", ""], "accents and case do not matter");
        Sorting::new("x", true).apply(&mut v, |_, v, c| k(v, c));
        assert_eq!(v, ["Market", "Leisure", "Egg", "éclair", ""], "no value goes last both ways");
    }

    /// Clicks the title of every column of every list, and the total money card.
    #[test]
    fn lists_sort_by_title_and_all_accounts_statement() {
        let mut data = Data::with_defaults();
        let today = Local::now().date_naive();
        let month = FinApp::current_month();
        let (bank, cash_id) = (data.accounts[0].id, data.accounts[1].id);
        for (i, (name, cat, amount, account)) in
            [("Fair", "Groceries", 900_00, bank), ("Cinema", "Leisure", 250_00, cash_id), ("über", "Transport", 100_00, bank)].into_iter().enumerate()
        {
            let id = data.new_id();
            let category_id = data.find_category(cat, Kind::Expense);
            data.set_limit(category_id.unwrap(), [1000_00, 200_00, 500_00][i], month);
            let t = Transaction {
                id,
                date: today,
                description: name.into(),
                amount_cents: amount,
                kind: Kind::Expense,
                category_id,
                payment: String::new(),
                notes: String::new(),
                account_id: Some(account),
                is_bill: false,
                paid_on: None,
            };
            data.transactions.push(t);
        }
        let id = data.new_id();
        data.transfers.push(Transfer { id, date: today, from: Some(bank), to: Some(cash_id), amount_cents: 300_00, description: "Withdrawal".into() });
        let folder = std::env::temp_dir().join(format!("buckme-lists-{}", std::process::id()));
        let mut j = egui_kittest::Harness::builder().with_size(vec2(1280.0, 840.0)).with_step_dt(0.05).build_eframe(|cc| {
            theme::install(&cc.egui_ctx);
            let local_copy = LocalCopy::new(data.clone());
            let cloud = Cloud::new(&local_copy, cc.egui_ctx.clone());
            FinApp::build(&cc.egui_ctx, local_copy, folder.join("copy.json"), cloud, true)
        });
        // order of the names on screen, from top to bottom
        fn view(j: &egui_kittest::Harness<FinApp>, names: &[&'static str]) -> Vec<&'static str> {
            let mut v: Vec<_> = names.iter().map(|n| (j.get_by_label(n).rect().top(), *n)).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            v.into_iter().map(|x| x.1).collect()
        }
        let click_on = |j: &mut egui_kittest::Harness<FinApp>, title: &str| {
            j.get_by_label(title).click();
            j.run_steps(12);
        };

        j.state_mut().go(Tab::Categories);
        j.run_steps(20);
        let (m, l, t) = ("Groceries", "Leisure", "Transport");
        for (column, first) in [
            ("Category", [m, l, t]),
            ("Spent in the month", [m, l, t]),
            ("Monthly limit", [m, t, l]),
            ("Limit used", [l, m, t]),
            ("Status", [l, m, t]),
        ] {
            click_on(&mut j, &format!("Sort by {column}"));
            assert_eq!(view(&j, &[m, l, t]), first, "{column}");
            click_on(&mut j, &format!("Sort by {column}"));
            let mut reversed = first;
            reversed.reverse();
            assert_eq!(view(&j, &[m, l, t]), reversed, "{column} reversed");
        }

        j.state_mut().go(Tab::Transactions);
        j.run_steps(20);
        let (f, c, o) = ("Fair", "Cinema", "über");
        for (column, first) in [("Description", [c, f, o]), ("Category", [f, c, o]), ("Amount", [o, c, f]), ("Date", [o, c, f])] {
            click_on(&mut j, &format!("Sort by {column}"));
            assert_eq!(view(&j, &[f, c, o]), first, "{column}");
        }
        click_on(&mut j, "Sort by Date");
        assert_eq!(view(&j, &[f, c, o]), [f, c, o], "from oldest to newest");

        j.state_mut().go(Tab::Accounts);
        j.run_steps(20);
        assert!(j.query_by_label(c).is_none(), "the bank statement does not have what was paid in cash");
        click_on(&mut j, "See the full statement");
        assert_eq!(view(&j, &[f, c, o, "Withdrawal"]), ["Withdrawal", o, c, f]);
        let lines = j.state().statement(None);
        assert_eq!(lines.len(), 4);
        assert_eq!((lines[0].balance, lines[1].balance), (-1250_00, -1250_00), "a transfer does not change the total");
        assert_eq!(lines[0].balance, j.state().data.balance_until(today));
        click_on(&mut j, "Sort by Account");
        assert_eq!(view(&j, &[f, c, o, "Withdrawal"]), [o, f, "Withdrawal", c]);
        click_on(&mut j, "See the statement of Cash");
        assert!(j.query_by_label(f).is_none() && !j.state().all_accounts);
    }

    /// The statement of all accounts and the lists sorted by a column.
    #[test]
    fn shoot_lists() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h) in [("big", 1280.0, 840.0), ("small", 960.0, 640.0)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            j.state_mut().set_dark(&ctx, size == "big");
            for (name, tab, column, pass) in [
                ("all", Tab::Accounts, "Account", "Sort by Amount"),
                ("entries", Tab::Transactions, "Amount", "Sort by Category"),
                ("categories", Tab::Categories, "Status", "Sort by Monthly limit"),
            ] {
                j.state_mut().go(tab);
                j.state_mut().open_statement(None);
                j.run_steps(25);
                j.get_by_label(&format!("Sort by {column}")).click();
                j.run_steps(3);
                j.get_by_label(pass).hover();
                j.run_steps(12);
                j.render().unwrap().save(folder.join(format!("list-{size}-{name}.png"))).unwrap();
            }
        }
    }

    /// Wanders through the whole app with the mouse, changing pages mid-animation.
    #[test]
    fn tour_without_crashing() {
        let mut data = Data::with_defaults();
        let today = Local::now().date_naive();
        let account = data.default_account();
        for i in 0..160u32 {
            let id = data.new_id();
            let kind = if i % 7 == 0 { Kind::Income } else { Kind::Expense };
            let cats: Vec<u64> = data.categories.iter().filter(|c| c.kind == kind).map(|c| c.id).collect();
            data.transactions.push(Transaction {
                id,
                date: add_months_date(today, (i % 8) as i32 - 5),
                description: format!("Purchase {i}"),
                amount_cents: 100 + (i as i64 * 7919) % 90_000,
                kind,
                category_id: cats.get(i as usize % (cats.len() + 1)).copied(),
                payment: String::new(),
                notes: String::new(),
                account_id: account,
                is_bill: i % 5 == 0 && kind == Kind::Expense,
                paid_on: None,
            });
        }
        for (w, h) in [(1280.0, 840.0), (960.0, 640.0)] {
            let folder = std::env::temp_dir().join(format!("buckme-tour-{}-{w}", std::process::id()));
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.03).build_eframe(|cc| {
                theme::install(&cc.egui_ctx);
                let local_copy = LocalCopy::new(data.clone());
                let cloud = Cloud::new(&local_copy, cc.egui_ctx.clone());
                FinApp::build(&cc.egui_ctx, local_copy, folder.join("copy.json"), cloud, true)
            });
            let mut n = 0u32;
            for back_again in 0..3 {
                for t in Tab::ALL.into_iter().chain([Tab::Config, Tab::Dashboard]) {
                    j.state_mut().go(t);
                    for step in 0..14u32 {
                        n += 1;
                        let (x, y) = ((n * 97 % 100) as f32 / 100.0, (n * 61 % 100) as f32 / 100.0);
                        j.hover_at(pos2(70.0 + x * (w - 70.0), 60.0 + y * (h - 100.0)));
                        if step == 9 && t == Tab::Dashboard {
                            j.state_mut().dashboard_tab = (back_again + 1) % 3;
                        }
                        match (step, back_again) {
                            (3, 0) => j.state_mut().new_entry(Kind::Expense, None),
                            (3, 1) => j.state_mut().new_bill(),
                            (7, _) => j.state_mut().dialog = None,
                            _ => {}
                        }
                        if step == 11 {
                            let m = j.state().month;
                            j.state_mut().go_to_month(add_months(m, if back_again == 1 { 9 } else { -2 }));
                        }
                        j.step();
                    }
                }
                let current = FinApp::current_month();
                j.state_mut().go_to_month(current);
            }
        }
    }

    /// The update button only exists when there is a newer version, and fits the smallest window.
    #[test]
    fn announces_the_new_version() {
        let shots = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from);
        let folder = std::env::temp_dir().join(format!("buckme-version-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (w, h) in [(960.0, 640.0), (1280.0, 840.0)] {
            let local_copy = LocalCopy { local_only: true, ..LocalCopy::new(Data::with_defaults()) };
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).build_eframe(|cc| {
                theme::install(&cc.egui_ctx);
                let cloud = Cloud::new(&local_copy, cc.egui_ctx.clone());
                FinApp::build(&cc.egui_ctx, local_copy, folder.join("copy.json"), cloud, true)
            });
            for s in [Status::Unknown, Status::UpToDate] {
                j.state_mut().updates = UpdateChecker::with_status(s);
                j.run_steps(3);
                assert!(j.query_by_label("Update available").is_none());
            }
            j.state_mut().updates = UpdateChecker::with_status(Status::New("9.9.9".into()));
            j.run_steps(3);
            let button = j.get_by_label("Update available").rect();
            assert!(button.top() >= j.get_by_label("Exchange").rect().bottom(), "over Exchange at {w}x{h}");
            assert!(button.bottom() <= j.get_by_label("Settings").rect().top());
            j.get_by_label("Update available").hover();
            j.run_steps(20);
            if let Some(f) = &shots {
                j.render().unwrap().save(f.join(format!("version-{w}.png"))).unwrap();
                j.state_mut().go(Tab::Config);
                j.state_mut().menu.open = true;
                j.run_steps(25);
                j.render().unwrap().save(f.join(format!("version-{w}-menu.png"))).unwrap();
                j.state_mut().menu.open = false;
                j.run_steps(25);
            }
            j.get_by_role_and_label(egui::accesskit::Role::Button, "Update available").click();
            j.step();
            let opened = j.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(u) if u.url == PAGE_URL));
            assert!(opened, "clicking opens the project page");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Clicking a transaction opens it for editing, with the trash can, in every list; deleting
    /// brings the previous balance back.
    #[test]
    fn clicking_an_entry_opens_and_deletes_it() {
        let shots = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from);
        let folder = std::env::temp_dir().join(format!("buckme-click-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut data = Data::with_defaults();
        let today = Local::now().date_naive();
        let (bank, cash_id) = (data.default_account(), data.cash_account());
        let mut new = |name: &str, amount: i64, is_bill: bool| {
            let id = data.new_id();
            data.transactions.push(Transaction {
                id,
                date: today,
                description: name.into(),
                amount_cents: amount,
                kind: Kind::Expense,
                category_id: None,
                payment: String::new(),
                notes: String::new(),
                account_id: bank,
                is_bill,
                paid_on: None,
            });
            id
        };
        let (spent, account) = (new("Pastry", 50_00, false), new("Power", 90_00, true));
        let mov = data.new_id();
        data.transfers.push(Transfer { id: mov, date: today, from: bank, to: cash_id, amount_cents: 20_00, description: "Withdrawal".into() });
        let local_copy = LocalCopy { local_only: true, ..LocalCopy::new(data) };
        let mut j = egui_kittest::Harness::builder().with_size(vec2(1280.0, 840.0)).with_step_dt(0.05).build_eframe(|cc| {
            theme::install(&cc.egui_ctx);
            let cloud = Cloud::new(&local_copy, cc.egui_ctx.clone());
            FinApp::build(&cc.egui_ctx, local_copy, folder.join("copy.json"), cloud, true)
        });
        let is_editing = |j: &egui_kittest::Harness<FinApp>| match &j.state().dialog {
            Some(Dialog::Tx(f)) => f.editing,
            _ => None,
        };
        for (tab, name, id) in [(Tab::Transactions, "Pastry", spent), (Tab::Accounts, "Pastry", spent), (Tab::Dashboard, "Pastry", spent), (Tab::Bills, "Power", account)] {
            j.state_mut().go(tab);
            j.state_mut().open_statement(None);
            j.state_mut().tab = tab;
            j.state_mut().dashboard_tab = 2;
            j.run_steps(25);
            // in the middle of the row, on top of the text
            let r = j.get_by_label(&format!("Open {name}")).rect();
            for x in [r.left() + 40.0, r.center().x] {
                j.drag_at(pos2(x, r.center().y));
                j.run_steps(1);
                j.drop_at(pos2(x, r.center().y));
                j.run_steps(6);
                assert_eq!(is_editing(&j), Some(id), "{tab:?} at {x}");
                j.key_press(egui::Key::Escape);
                j.run_steps(6);
                assert!(j.state().dialog.is_none());
            }
        }

        // an expense entered by mistake becomes income
        let balance = |j: &egui_kittest::Harness<FinApp>| j.state().data.balance_until(today);
        assert_eq!(balance(&j), -50_00);
        j.state_mut().go(Tab::Accounts);
        j.run_steps(25);
        j.get_by_label("Open Pastry").click();
        j.run_steps(8);
        if let Some(Dialog::Tx(f)) = &mut j.state_mut().dialog {
            f.kind = Kind::Income;
        }
        j.run_steps(2);
        j.get_by_label("Save").click();
        j.run_steps(8);
        assert_eq!(balance(&j), 50_00);

        // and the trash can cancels it all
        j.get_by_label("Open Pastry").click();
        j.run_steps(8);
        j.get_by_label("Delete").click();
        j.run_steps(8);
        assert!(matches!(j.state().dialog, Some(Dialog::Confirm(Confirm::DeleteTx(id))) if id == spent));
        j.get_by_label("Delete").click();
        j.run_steps(8);
        assert_eq!((balance(&j), j.state().data.transactions.len()), (0, 1));

        // transfer: shows what it was, and deleting gives the money back to the accounts
        j.get_by_label("Open Withdrawal").click();
        j.run_steps(8);
        assert!(matches!(j.state().dialog, Some(Dialog::ViewMov(id)) if id == mov));
        j.get_by_label("Delete").click();
        j.run_steps(8);
        j.get_by_label("Delete").click();
        j.run_steps(8);
        assert!(j.state().data.transfers.is_empty() && j.state().data.account_balance(cash_id.unwrap(), today) == 0);
        drop(j);
        std::fs::remove_dir_all(&folder).unwrap();

        let Some(shots) = shots else { return };
        for (size, w, h, dark) in [("big", 1280.0, 840.0, false), ("small", 960.0, 640.0, true)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            j.state_mut().set_dark(&ctx, dark);
            j.state_mut().go(Tab::Accounts);
            j.state_mut().open_statement(None);
            j.run_steps(25);
            let (tx, mov) = (j.state().data.transactions[0].id, j.state().data.transfers.first().map(|t| t.id));
            j.render().unwrap().save(shots.join(format!("open-{size}-list.png"))).unwrap();
            j.state_mut().open_entry(tx);
            j.run_steps(12);
            j.render().unwrap().save(shots.join(format!("open-{size}-edit.png"))).unwrap();
            if let Some(id) = mov {
                j.state_mut().dialog = Some(Dialog::ViewMov(id));
                j.run_steps(12);
                j.render().unwrap().save(shots.join(format!("open-{size}-mov.png"))).unwrap();
            }
        }
    }

    /// Settings: each option applies at once and still applies after reopening.
    #[test]
    fn shoot_settings() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h, dark) in [("big", 1280.0, 840.0, true), ("small", 960.0, 640.0, false)] {
            let open = || egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let mut j = open();
            let ctx = j.ctx.clone();
            j.state_mut().preferences = Preferences::default();
            j.state_mut().set_dark(&ctx, dark);
            j.run_steps(5);
            j.get_by_label("Settings").click();
            j.run_steps(25);
            assert!(j.state().tab == Tab::Config);
            j.render().unwrap().save(folder.join(format!("settings-{size}.png"))).unwrap();

            j.get_by_label("Automatic").click();
            j.run_steps(3);
            assert_eq!(j.state().data.dark_mode, None);
            j.get_by_label(if dark { "Light" } else { "Dark" }).click();
            j.run_steps(30);
            assert_eq!((j.state().data.dark_mode, j.state().dark), (Some(!dark), !dark));
            j.get_by_label("Animations").click();
            j.get_by_label("Menu with names").click();
            j.run_steps(3);
            assert!(!j.state().preferences.animations && j.state().preferences.menu_open);
            // without animations, the page changes and the menu opens at once
            j.state_mut().menu.open = w > 1100.0;
            j.state_mut().go(Tab::Home);
            j.run_steps(2);
            assert!(!j.state().transition.moving());
            assert_eq!(j.state().menu.width(), (w > 1100.0) as u8 as f32);
            j.state_mut().go(Tab::Config);
            j.run_steps(3);
            j.render().unwrap().save(folder.join(format!("settings-{size}-changed.png"))).unwrap();
            j.get_by_label("Mascot").click();
            j.run_steps(6);
            let shot = |j: &mut egui_kittest::Harness<FinApp>, name: &str| j.render().unwrap().save(folder.join(format!("settings-{size}-{name}.png"))).unwrap();
            shot(&mut j, "mascot");
            // drags the richest goal to the end and releases: only then it saves
            let r = j.get_by_role_and_label(egui::accesskit::Role::Slider, "Loaded").rect();
            let before = j.state().data.goals;
            j.drag_at(pos2(r.left() + 24.0 + (r.width() - 48.0) * buckme_core::mood::place(before[2]), r.center().y));
            j.run_steps(2);
            j.hover_at(r.right_center());
            j.run_steps(6);
            assert_eq!(j.state().data.goals, before);
            shot(&mut j, "mascot-dragging");
            j.drop_at(r.right_center());
            j.run_steps(6);
            assert_eq!(j.state().data.goals, [before[0], before[1], 100_000_000]);
            // typing a high value in the lowest goal pushes the ones above
            let field = j.get_by_role_and_label(egui::accesskit::Role::TextInput, "Amount for Tight");
            field.focus();
            j.run_steps(2);
            j.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            j.get_by_role_and_label(egui::accesskit::Role::TextInput, "Amount for Tight").type_text("2,500");
            j.run_steps(2);
            j.key_press(egui::Key::Enter);
            j.run_steps(6);
            assert_eq!(j.state().data.goals, [250_000, 300_000, 100_000_000]);
            shot(&mut j, "mascot-typed");
            j.get_by_label("Back to the original ones").click();
            j.run_steps(4);
            assert_eq!(j.state().data.goals, buckme_core::mood::DEFAULT_GOALS);
            drop(j);

            let mut j = open();
            j.run_steps(2);
            assert!(!j.state().preferences.animations && j.state().menu.open == (w > 1100.0));
            Preferences::default().save(&j.state().local_copy_file).unwrap();
        }
    }

    /// The Exchange page, the right-click menu and the app in another main currency.
    #[test]
    fn shoot_exchange() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        for (size, w, h, dark) in [("big", 1280.0, 840.0, true), ("small", 960.0, 640.0, false)] {
            let mut j = egui_kittest::Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(|cc| FinApp::new(cc));
            let ctx = j.ctx.clone();
            let shot = |j: &mut egui_kittest::Harness<FinApp>, name: &str| {
                j.run_steps(20);
                j.render().unwrap().save(folder.join(format!("fx-{size}-{name}.png"))).unwrap();
            };
            j.state_mut().set_dark(&ctx, dark);
            j.state_mut().exchange.quotes = Default::default();
            j.state_mut().go(Tab::Exchange);
            shot(&mut j, "empty");
            j.state_mut().exchange.quotes = crate::exchange::samples::sample();
            shot(&mut j, "dollar");
            j.get_by_label("Bitcoin").click();
            j.run_steps(3);
            assert_eq!(j.state().choices.currency, "BTC");
            shot(&mut j, "bitcoin");

            j.state_mut().go(Tab::Home);
            j.run_steps(20);
            j.get_by_label_contains("In the bank:").click_secondary();
            shot(&mut j, "menu");
            j.get_by_label("Convert to euro").click();
            j.run_steps(20);
            let e = &j.state().choices;
            assert!(j.state().tab == Tab::Exchange && e.currency == "EUR" && e.source == Source::Bank);

            j.state_mut().dialog = Some(Dialog::Currency("USD"));
            shot(&mut j, "main");
            j.state_mut().dialog = None;
            j.state_mut().switch_main_currency("USD");
            j.state_mut().dirty = false;
            shot(&mut j, "in-dollars");
            j.state_mut().go(Tab::Home);
            shot(&mut j, "home-in-dollars");
            j.state_mut().data.currency = "BRL".into();
        }
    }

    /// The scene of the README animation: one frame every 80 ms.
    #[test]
    fn shoot_tour() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        assert!(std::env::var_os("BUCKME_DATA").is_some(), "point BUCKME_DATA to sample data");
        type Screen = egui_kittest::Harness<'static, FinApp>;
        let mut j: Screen = egui_kittest::Harness::builder().with_size(vec2(1280.0, 840.0)).with_step_dt(0.04).wgpu().build_eframe(|cc| FinApp::new(cc));
        let ctx = j.ctx.clone();
        j.state_mut().set_dark(&ctx, false);
        j.run_steps(30);
        std::thread::scope(|save| {
            let (mut mouse, mut frame) = (pos2(760.0, 560.0), 0);
            let mut film = |j: &mut Screen, to: egui::Pos2, frames: usize| {
                let from = mouse;
                for i in 1..=frames {
                    let k = i as f32 / frames as f32;
                    mouse = from + (to - from) * (k * k * (3.0 - 2.0 * k));
                    j.hover_at(mouse);
                    j.run_steps(2);
                    let (img, path) = (j.render().unwrap(), folder.join(format!("tour-{frame:03}.png")));
                    save.spawn(move || img.save(path).unwrap());
                    frame += 1;
                }
            };
            let place = |j: &Screen, name: &str| j.get_all_by_label(name).next().unwrap_or_else(|| panic!("{name}")).rect();
            let click = |j: &mut Screen, at: egui::Pos2| {
                j.drag_at(at);
                j.step();
                j.drop_at(at);
            };
            film(&mut j, pos2(760.0, 560.0), 12);
            let at = place(&j, "Expense").center();
            film(&mut j, at, 9);
            click(&mut j, at);
            film(&mut j, at, 7);
            for (field, text) in [("Amount ($)", "18.50"), ("What was it?", "Taco Truck")] {
                let at = place(&j, field).left_bottom() + vec2(60.0, 24.0);
                film(&mut j, at, 6);
                click(&mut j, at);
                for c in text.chars() {
                    j.event(egui::Event::Text(c.into()));
                    film(&mut j, at, 1);
                }
                film(&mut j, at, 4);
            }
            for (name, stay) in [("Save", 14), ("Dashboard", 20), ("Charts", 20), ("Bills", 18), ("Categories", 16)] {
                let at = place(&j, name).center();
                film(&mut j, at, 8);
                click(&mut j, at);
                film(&mut j, at, stay);
            }
            let at = pos2(33.0, 840.0 - 33.0);
            film(&mut j, at, 8);
            click(&mut j, at);
            film(&mut j, at, 16);
            let at = place(&j, "Home").center();
            film(&mut j, at, 8);
            click(&mut j, at);
            film(&mut j, pos2(760.0, 560.0), 26);
        });
        assert!(j.state().data.transactions.iter().any(|t| t.description == "Taco Truck" && t.amount_cents == 18_50));
    }

    /// The four moods side by side, frame by frame.
    #[test]
    fn shoot_mascots() {
        let Some(folder) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        let mut j = egui_kittest::Harness::builder().with_size(vec2(1200.0, 200.0)).with_step_dt(0.05).wgpu().build_ui(|ui| {
            egui_extras::install_image_loaders(ui.ctx());
            for (i, h) in [Mood::Sad, Mood::Grumpy, Mood::Happy, Mood::Rich].into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(i as f32 * 300.0, 0.0), vec2(300.0, 200.0));
                ui.painter().rect_filled(r, 0, if h == Mood::Rich { Color32::from_rgb(0xff, 0xef, 0xb8) } else { LIGHT.soft });
                ui.push_id(i, |ui| mascot(ui, r.shrink2(vec2(18.0, 13.0)), h));
            }
        });
        for i in 0..200 {
            j.step();
            j.render().unwrap().save(folder.join(format!("mascots-{i:03}.png"))).unwrap();
        }
    }
}
