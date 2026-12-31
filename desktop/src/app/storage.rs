//! The Data tab of Settings: where to save (only on this PC or online) and the file that
//! takes everything from one device to another.

use super::settings::{height, titled_card, row};
use super::cloud::{summary, has_records};
use super::*;
use buckme_core::i18n::tr;
use crate::data_file;

/// Height of each "where to save" option.
const OPTION_HEIGHT: f32 = 84.0;

/// An opened file, waiting for the user to say what to do with it.
pub struct ImportedFile {
    name: String,
    data_file: Box<Data>,
}

/// A big choice, with icon and explanation. Returns true when clicked.
fn option(ui: &mut Ui, r: Rect, icon: Icon, title: &str, banknote: &str, marked: bool) -> bool {
    let p = pal(ui);
    let resp = ui.interact(r, ui.scope_id().with(title), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, marked, title));
    let k = ui.ctx().animate_bool_with_time(resp.id.with("checked"), marked, 0.15);
    let mouse = resp.hovered() || resp.has_focus();
    let edge = if mouse { p.brand } else { p.line.lerp_to_gamma(p.brand, k) };
    ui.painter().rect(r, egui::CornerRadius::same(12), p.card.lerp_to_gamma(p.tint, k), egui::Stroke::new(1.0 + 0.5 * k, edge), egui::StrokeKind::Inside);
    let ball = pos2(r.left() + 34.0, r.center().y);
    ui.painter().circle_filled(ball, 18.0, p.soft.lerp_to_gamma(p.accent, k));
    paint_icon(ui, icon, Rect::from_center_size(ball, Vec2::splat(18.0)), p.text.lerp_to_gamma(p.on_accent, k));

    let x = r.left() + 66.0;
    let width = r.right() - 44.0 - x;
    let text = |t: &str, size: f32, weight: f32, color: Color32| {
        let mut j = egui::text::LayoutJob::default();
        j.append(t, 0.0, text_format(size, weight, color, 0.0));
        j.wrap.max_width = width;
        ui.painter().layout_job(j)
    };
    let (a, b) = (text(title, 14.5, 630.0, p.ink), text(banknote, 12.5, 440.0, p.sub));
    let y = r.center().y - (a.size().y + 3.0 + b.size().y) / 2.0;
    let y2 = y + a.size().y + 3.0;
    ui.painter().galley(pos2(x, y), a, p.ink);
    ui.painter().galley(pos2(x, y2), b, p.sub);
    if k > 0.0 {
        paint_icon(ui, Icon::Check, Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), Vec2::splat(18.0 * k)), p.brand);
    }
    resp.clicked()
}

const LOCAL: (&str, &str) = (key!("Only on this PC"), key!("Works without internet or a server. To take it to the phone, export a file."));
const ONLINE: (&str, &str) = ("Online", key!("PC and phone always the same, by themselves. Needs a PostgreSQL database that you host."));

impl FinApp {
    /// Opens Settings on the Data tab.
    pub(super) fn open_storage(&mut self) {
        if self.tab != Tab::Config {
            self.go(Tab::Config);
            self.config_tab = 2;
        } else {
            self.switch_settings_tab(2);
        }
    }

    pub(super) fn switch_settings_tab(&mut self, tab: usize) {
        if tab != self.config_tab {
            let dir = if tab > self.config_tab { 1.0 } else { -1.0 };
            self.transition.start(vec2(dir, 0.0), Rect::EVERYTHING);
            self.config_tab = tab;
        }
    }

    pub(super) fn storage_tab(&mut self, ui: &mut Ui, cols: &[Rect], g: f32) {
        let (x, mut y) = (cols[0].x_range(), cols[0].top());
        let connection = self.cloud.summary();
        let lines = 1 + connection.is_some() as usize;
        titled_card(ui, x, &mut y, t!("Where to save"), height(lines) + 2.0 * OPTION_HEIGHT + 24.0, |ui| {
            let (online, connecting) = (self.cloud.online(), self.cloud.connecting());
            let r = take_row(ui, OPTION_HEIGHT);
            if option(ui, r, Icon::House, tr(LOCAL.0), tr(LOCAL.1), !online && !connecting) && online && !connecting {
                self.go_local();
            }
            ui.add_space(10.0);
            let r = take_row(ui, OPTION_HEIGHT);
            let banknote = if connecting { t!("Connecting to your database…") } else { tr(ONLINE.1) };
            if option(ui, r, Icon::Database, tr(ONLINE.0), banknote, online || connecting) && !online && !connecting {
                self.go_online();
            }
            ui.add_space(14.0);
            if let Some(c) = connection {
                let (name, button) = if online { (self.cloud.status(&pal(ui), self.dark).0, t!("View")) } else { (t!("Saved connection"), t!("Change")) };
                row(ui, name, &c, 100.0, |ui| {
                    if ActionButton::new(Btn::Default, button).show(ui).clicked() {
                        self.open(Dialog::Bank(DatabaseForm::default()));
                    }
                });
            }
            row(ui, t!("Data folder"), t!("This PC always keeps a copy, in both modes."), 120.0, |ui| {
                if ActionButton::new(Btn::Default, t!("Open")).icon(Icon::FolderOpen).show(ui).clicked() {
                    self.open_folder();
                }
            });
        });

        let (x, mut y) = (cols[1].x_range(), cols[1].top());
        titled_card(ui, x, &mut y, t!("Take to another device"), height(2), |ui| {
            row(ui, t!("Export everything"), t!("A file with transactions, accounts, categories and limits."), 120.0, |ui| {
                if ActionButton::new(Btn::Primary, t!("Export")).icon(Icon::Download).show(ui).clicked() {
                    self.export_all();
                }
            });
            row(ui, t!("Import file"), t!("From the phone, another PC or an old copy."), 120.0, |ui| {
                if ActionButton::new(Btn::Default, t!("Import")).icon(Icon::Upload).show(ui).clicked() {
                    self.import_file();
                }
            });
        });
        y += g;
        titled_card(ui, x, &mut y, t!("Spreadsheet"), height(2), |ui| {
            row(ui, t!("Export transactions"), t!("A CSV, which opens in Excel."), 120.0, |ui| {
                if ActionButton::new(Btn::Default, t!("Export")).icon(Icon::Download).show(ui).clicked() {
                    self.export_csv();
                }
            });
            row(ui, t!("Import transactions"), t!("From a CSV of this app or of your bank."), 120.0, |ui| {
                if ActionButton::new(Btn::Default, t!("Import")).icon(Icon::Upload).show(ui).clicked() {
                    self.import_csv();
                }
            });
        });
    }

    /// The first question of the app: where to keep the data.
    pub(super) fn mode_dialog(&mut self, ctx: &egui::Context) -> Out {
        let (mut local, mut online, mut file) = (false, false, false);
        let (close, _) = modal(ctx, "dlg_mode", t!("Where do you want to save?"), 540.0, false, |ui| {
            let p = pal(ui);
            ui.add(egui::Label::new(rt(t!("You can change it later, in Settings, without losing anything."), 13.0, 420.0, p.text)).wrap());
            ui.add_space(14.0);
            let r = take_row(ui, OPTION_HEIGHT);
            local = option(ui, r, Icon::House, tr(LOCAL.0), tr(LOCAL.1), false);
            ui.add_space(10.0);
            let r = take_row(ui, OPTION_HEIGHT);
            online = option(ui, r, Icon::Database, tr(ONLINE.0), tr(ONLINE.1), false);
            ui.add_space(14.0);
            file = ActionButton::new(Btn::Link, t!("I already have an exported file")).icon(Icon::Upload).show(ui).clicked();
        });
        if online {
            return Out::Next(Dialog::Bank(DatabaseForm::default()));
        }
        if local || file {
            self.go_local();
        }
        if file {
            self.import_file();
        }
        // the file may have opened the next dialog
        match self.dialog.take() {
            Some(d) => Out::Next(d),
            None if close || local || file => Out::Close,
            None => Out::Stay,
        }
    }

    // ------------------------------------------------------------------ file

    fn export_all(&mut self) {
        let now = Local::now().naive_local();
        let Some(path) = rfd::FileDialog::new().add_filter(t!("App data"), &["json"]).set_file_name(data_file::name(now)).save_file() else {
            return;
        };
        self.export_to(&path);
    }

    fn export_to(&mut self, path: &Path) {
        let text = data_file::write(&self.data, Local::now().naive_local()).map_err(std::io::Error::other);
        match text.and_then(|t| std::fs::write(path, t)) {
            Ok(()) => self.set_status(t!("Everything exported to {path}", path = path.display()), false),
            Err(e) => self.set_status(t!("Could not export: {error}", error = e), true),
        }
    }

    fn import_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter(t!("App data"), &["json"]).pick_file() {
            self.open_file(&path);
        }
    }

    fn open_file(&mut self, path: &Path) {
        let parsed = std::fs::read(path).map_err(|e| t!("Could not open the file: {error}", error = e));
        match parsed.and_then(|b| data_file::read(&String::from_utf8_lossy(&b))) {
            Ok(d) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.open(Dialog::Import(ImportedFile { name, data_file: Box::new(d) }));
            }
            Err(e) => self.set_status(e, true),
        }
    }

    pub(super) fn import_dialog(&mut self, ctx: &egui::Context, i: &ImportedFile) -> Out {
        let sides = [(t!("In the file"), summary(&i.data_file)), (t!("Here in the app"), summary(&self.data))];
        let empty = !has_records(&self.data);
        let (mut merge, mut swap) = (false, false);
        let (close, _) = modal(ctx, "dlg_import", t!("Import file"), 540.0, false, |ui| {
            let p = pal(ui);
            ui.add(egui::Label::new(rt(i.name.as_str(), 13.0, 500.0, p.sub)).truncate());
            ui.add_space(12.0);
            let cols = split_cols(take_row(ui, 92.0), &[1.0, 1.0], 12.0);
            for (r, (title, (total, count, last))) in cols.iter().zip(&sides) {
                card(ui, *r);
                let mut c = top_down(ui, r.shrink2(vec2(16.0, 13.0)));
                c.spacing_mut().item_spacing.y = 3.0;
                c.label(rt(*title, 14.0, 630.0, p.ink));
                c.add(egui::Label::new(rt(format!("{total} · {count}"), 13.0, 500.0, p.text)).truncate());
                c.add(egui::Label::new(rt(last.as_str(), 12.0, 430.0, p.sub)).truncate());
            }
            ui.add_space(14.0);
            if empty {
                let r = take_row(ui, OPTION_HEIGHT);
                swap = option(ui, r, Icon::Upload, t!("Use this file"), t!("There are no transactions here yet, so nothing is lost."), false);
            } else {
                let r = take_row(ui, OPTION_HEIGHT);
                merge = option(ui, r, Icon::Plus, t!("Merge with what is here"), t!("Nothing disappears and nothing repeats. If a transaction changed in both, the file wins."), false);
                ui.add_space(10.0);
                let r = take_row(ui, OPTION_HEIGHT);
                swap = option(ui, r, Icon::RefreshCw, t!("Replace everything with the file"), t!("What only exists here leaves the app. A copy is kept in the data folder."), false);
            }
            if self.cloud.online() {
                ui.add_space(12.0);
                ui.add(egui::Label::new(rt(t!("You are in Online mode: the change applies to all your devices."), 12.5, 500.0, p.sub)).wrap());
            }
        });
        if merge || swap {
            self.import(&i.data_file, swap);
        }
        if close || merge || swap {
            Out::Close
        } else {
            Out::Stay
        }
    }

    fn import(&mut self, incoming: &Data, swap: bool) {
        // Without the safety copy, nothing changes.
        let name = format!("before-import-{}.json", Local::now().format("%Y%m%d-%H%M%S"));
        if let Err(e) = self.cloud.local_copy(&self.data).save(&self.local_copy_file.with_file_name(name)) {
            return self.set_status(t!("Nothing was imported: could not keep a copy of the current data ({error}).", error = e), true);
        }
        let before = self.data.transactions.len();
        if swap {
            let (theme, id) = (self.data.dark_mode, self.data.next_id);
            self.data = incoming.clone();
            self.data.dark_mode = theme;
            self.data.next_id = self.data.next_id.max(id);
            self.cloud.replaced_all();
        } else {
            data_file::merge(&mut self.data, incoming);
        }
        self.data.start_limits(Self::current_month());
        set_main_currency(&self.data.currency);
        self.check_choices();
        self.dirty = true;
        let n = self.data.transactions.len();
        let text = match (swap, n.saturating_sub(before)) {
            (true, _) => tn!(n, "Done: the app now uses the file, with {n} transaction.", "Done: the app now uses the file, with {n} transactions."),
            (_, 0) => t!("Done: no new transactions in the file.").into(),
            (_, k) => tn!(k, "Done: {n} new transaction.", "Done: {n} new transactions."),
        };
        self.set_status(text, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    fn spent(d: &mut Data, name: &str) {
        let id = d.new_id();
        d.transactions.push(Transaction {
            id,
            date: Local::now().date_naive(),
            description: name.into(),
            amount_cents: 10_00,
            kind: Kind::Expense,
            category_id: None,
            payment: String::new(),
            notes: String::new(),
            account_id: d.default_account(),
            is_bill: false,
            paid_on: None,
        });
    }

    fn open(folder: &Path, local_only: bool, data: Data, w: f32, h: f32) -> Harness<'static, FinApp> {
        let path = folder.join("local-copy.json");
        let local_copy = LocalCopy { local_only, ..LocalCopy::new(data) };
        Harness::builder().with_size(vec2(w, h)).with_step_dt(0.05).wgpu().build_eframe(move |cc| {
            theme::install(&cc.egui_ctx);
            let cloud = Cloud::new(&local_copy, cc.egui_ctx.clone());
            FinApp::build(&cc.egui_ctx, local_copy, path, cloud, true)
        })
    }

    fn names(a: &FinApp) -> Vec<&str> {
        let mut v: Vec<_> = a.data.transactions.iter().map(|t| t.description.as_str()).collect();
        v.sort();
        v
    }

    /// Exports on one device and imports on the other, clicking the real dialogs.
    #[test]
    fn carry_data_from_one_device_to_another() {
        let folder = std::env::temp_dir().join(format!("buckme-carry-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut phone = Data::with_defaults();
        spent(&mut phone, "from the phone");
        let file = folder.join("buckme.json");
        std::fs::write(&file, crate::data_file::write(&phone, Local::now().naive_local()).unwrap()).unwrap();

        let mut pc = Data::with_defaults();
        spent(&mut pc, "from the pc");
        let mut j = open(&folder, true, pc, 1280.0, 840.0);
        let backups = || std::fs::read_dir(&folder).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("before-import-")).count();

        // a random file only gives a warning
        let wrong = folder.join("wrong.json");
        std::fs::write(&wrong, "{}").unwrap();
        j.state_mut().open_file(&wrong);
        assert!(j.state().dialog.is_none() && j.state().status.as_ref().unwrap().1);

        // closing the dialog changes nothing
        j.state_mut().open_file(&file);
        j.run_steps(8);
        j.key_press(egui::Key::Escape);
        j.run_steps(8);
        assert!(j.state().dialog.is_none() && names(j.state()) == ["from the pc"] && backups() == 0);

        j.state_mut().open_file(&file);
        j.run_steps(8);
        j.get_by_label("Merge with what is here").click();
        j.run_steps(8);
        assert_eq!(names(j.state()), ["from the phone", "from the pc"]);
        assert_eq!(backups(), 1, "kept how it was before");

        // what left here is what comes in there
        let back_again = folder.join("back.json");
        j.state_mut().export_to(&back_again);
        assert_eq!(crate::data_file::read(&std::fs::read_to_string(&back_again).unwrap()).unwrap().transactions.len(), 2);

        j.state_mut().open_file(&file);
        j.run_steps(8);
        j.get_by_label("Replace everything with the file").click();
        j.run_steps(8);
        assert_eq!(names(j.state()), ["from the phone"]);
        let stored = LocalCopy::read(&folder.join("local-copy.json")).unwrap();
        assert_eq!(stored.data.transactions.len(), 1, "already written");
        drop(j);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// On the first run the app asks for the mode, and remembers the answer.
    #[test]
    fn first_run_chooses_where_to_save() {
        let folder = std::env::temp_dir().join(format!("buckme-mode-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut j = open(&folder, false, Data::with_defaults(), 960.0, 640.0);
        assert!(j.state().cloud.needs_setup());
        j.state_mut().open(Dialog::Mode);
        j.run_steps(8);
        j.get_by_label("Online").click();
        j.run_steps(8);
        assert!(matches!(j.state().dialog, Some(Dialog::Bank(_))));
        j.state_mut().open(Dialog::Mode);
        j.run_steps(8);
        j.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Only on this PC").click();
        j.run_steps(8);
        assert!(j.state().dialog.is_none() && !j.state().cloud.needs_setup());
        assert!(LocalCopy::read(&folder.join("local-copy.json")).unwrap().local_only);
        drop(j);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The Data tab in both modes, the dialogs and the menu highlight in a long jump.
    #[test]
    fn shoot_storage() {
        let Some(shots) = std::env::var_os("BUCKME_SCREENSHOTS").map(PathBuf::from) else { return };
        let folder = std::env::temp_dir().join(format!("buckme-data-shots-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (size, w, h, dark) in [("big", 1280.0, 840.0, true), ("small", 960.0, 640.0, false)] {
            let mut pc = Data::with_defaults();
            spent(&mut pc, "Corner store");
            let mut other = pc.clone();
            spent(&mut other, "Pharmacy");
            let mut j = open(&folder, true, pc, w, h);
            let ctx = j.ctx.clone();
            let shot = |j: &mut Harness<FinApp>, name: &str| j.render().unwrap().save(shots.join(format!("data-{size}-{name}.png"))).unwrap();
            j.state_mut().set_dark(&ctx, dark);
            j.state_mut().go(Tab::Exchange);
            j.run_steps(25);
            j.get_by_label("Settings").click();
            for i in 0..8 {
                j.run_steps(1);
                shot(&mut j, &format!("jump{i}"));
            }
            j.run_steps(20);
            j.get_by_label("Data").click();
            j.run_steps(25);
            assert_eq!(j.state().config_tab, 2);
            shot(&mut j, "local");
            j.state_mut().cloud.fake_online();
            j.run_steps(10);
            shot(&mut j, "online");
            let (base, here) = (other.clone(), {
                let mut d = other.clone();
                spent(&mut d, "Local bakery");
                spent(&mut d, "Uber home");
                d
            });
            j.state_mut().cloud.fake_reconnect(&base, &here, &other);
            j.run_steps(12);
            shot(&mut j, "relink");
            j.state_mut().cloud.fake_doubts();
            j.run_steps(6);
            shot(&mut j, "doubt");
            j.key_press(egui::Key::Escape);
            j.run_steps(6);
            assert!(j.state().dialog.is_none());
            for (name, empty) in [("import", false), ("import-empty", true)] {
                if empty {
                    j.state_mut().data.transactions.clear();
                }
                j.state_mut().open(Dialog::Import(ImportedFile { name: "buckme-2026-12-31-0905.json".into(), data_file: Box::new(other.clone()) }));
                j.run_steps(12);
                shot(&mut j, name);
            }
            j.state_mut().open(Dialog::Mode);
            j.run_steps(12);
            shot(&mut j, "mode");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
