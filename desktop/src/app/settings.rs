//! Settings, General tab: looks, how the app opens and currencies. The Mascot tab is
//! in `goals.rs` and the Data tab in `storage.rs`.

use super::*;
use crate::update::{full_version, Status};
use crate::exchange::{currency, main_currency, INTERVALS, CURRENCIES};

const LINE: f32 = 64.0;

/// Height of a card with `n` rows.
pub(super) fn height(n: usize) -> f32 {
    62.0 + LINE * n as f32
}

/// One option: name and explanation on the left, the control (`w` wide) on the right.
pub(super) fn row(ui: &mut Ui, name: &str, banknote: &str, w: f32, slider: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    let r = take_row(ui, LINE);
    hline(ui, r.top(), r.left(), r.right());
    let text = |t: &str, size: f32, weight: f32, color: Color32| {
        let mut j = egui::text::LayoutJob::default();
        j.append(t, 0.0, text_format(size, weight, color, 0.0));
        j.wrap.max_width = r.width() - w - 14.0;
        ui.painter().layout_job(j)
    };
    let (a, b) = (text(name, 14.0, 600.0, p.ink), text(banknote, 12.0, 440.0, p.sub));
    let y = r.center().y - (a.size().y + 2.0 + b.size().y) / 2.0;
    let y2 = y + a.size().y + 2.0;
    ui.painter().galley(pos2(r.left(), y), a, p.ink);
    ui.painter().galley(pos2(r.left(), y2), b, p.sub);
    let mut c = child(ui, Rect::from_min_max(pos2(r.right() - w, r.top()), r.max), Layout::right_to_left(Align::Center));
    slider(&mut c);
}

/// On/off switch. Returns true when clicked.
fn toggle(ui: &mut Ui, name: &str, turned_on: bool) -> bool {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, turned_on, name));
    let k = ui.ctx().animate_bool_with_time(resp.id.with("toggle"), turned_on, 0.12);
    let edge = if resp.hovered() || resp.has_focus() { p.brand } else { p.line };
    ui.painter().rect(r, egui::CornerRadius::same(13), p.soft.lerp_to_gamma(p.accent, k), egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    let ball = pos2(egui::lerp(r.left() + 13.0..=r.right() - 13.0, k), r.center().y);
    ui.painter().circle_filled(ball, 8.5, p.sub.lerp_to_gamma(p.on_accent, k));
    resp.clicked()
}

pub(super) fn titled_card(ui: &mut Ui, x: egui::Rangef, y: &mut f32, title: &str, h: f32, add: impl FnOnce(&mut Ui)) {
    let r = Rect::from_x_y_ranges(x, *y..=*y + h);
    card(ui, r);
    let mut c = top_down(ui, r.shrink2(vec2(22.0, 10.0)));
    c.spacing_mut().item_spacing.y = 0.0;
    let head = take_row(&mut c, 42.0);
    text_at(&c, pos2(head.left(), head.center().y - 1.0), egui::Align2::LEFT_CENTER, title, 17.0, 650.0, pal(&c).ink);
    add(&mut c);
    *y = r.bottom();
}

impl FinApp {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        let g = self.lay.gap();
        let page = take_row(ui, (height(2) + height(2) + g).max(self.view_h));
        let cols = split_cols(page, &[1.0, 1.0], g);
        match self.config_tab {
            1 => return self.mascot_tab(ui, &cols),
            2 => return self.storage_tab(ui, &cols, g),
            _ => {}
        }
        let before = self.preferences.clone();

        let (x, mut y) = (cols[0].x_range(), page.top());
        titled_card(ui, x, &mut y, "Aparência", height(2), |ui| {
            row(ui, "Tema", "Automático segue o Windows.", 212.0, |ui| self.choose_theme(ui));
            row(ui, "Animações", "Desligue para um app mais direto e leve.", 50.0, |ui| {
                self.preferences.animations ^= toggle(ui, "Animações", self.preferences.animations);
            });
        });
        y += g;
        titled_card(ui, x, &mut y, "Quando o app abre", height(2), |ui| {
            row(ui, "Primeira página", "A que aparece ao abrir.", 170.0, |ui| {
                let current = &mut self.preferences.start_page;
                combo(ui, "start_page", current.short_name(), 38.0, |ui| {
                    for t in Tab::ALL {
                        ui.selectable_value(current, t, t.short_name());
                    }
                });
            });
            row(ui, "Menu com os nomes", "Já começa aberto. Clicar no logo continua abrindo e fechando.", 50.0, |ui| {
                self.preferences.menu_open ^= toggle(ui, "Menu com os nomes", self.preferences.menu_open);
            });
        });

        let (x, mut y) = (cols[1].x_range(), page.top());
        titled_card(ui, x, &mut y, "Moedas", height(3), |ui| {
            row(ui, "Moeda principal", &format!("{} ({}), em todos os aparelhos.", main_currency().name, main_currency().symbol), 90.0, |ui| {
                if ActionButton::new(Btn::Default, "Trocar").show(ui).clicked() {
                    self.open(Dialog::Currency(main_currency().code));
                }
            });
            row(ui, "Converter para", "A primeira que o Câmbio mostra.", 190.0, |ui| {
                let current = &mut self.preferences.convert_to;
                let name = currency(current).map_or("", |m| m.name);
                combo(ui, "convert_to", name, 38.0, |ui| {
                    for m in CURRENCIES.iter().filter(|m| m.code != main_currency().code) {
                        ui.selectable_value(current, m.code.to_string(), m.name);
                    }
                });
            });
            row(ui, "Atualizar cotações", "Ao abrir o app e depois nesse intervalo.", 212.0, |ui| {
                let current = INTERVALS.iter().position(|m| *m == self.preferences.quote_minutes).unwrap_or(1);
                if let Some(n) = segment(ui, &["5 min", "10 min", "30 min"], current, SegStyle::Brand, None, true) {
                    self.preferences.quote_minutes = INTERVALS[n];
                    self.exchange.minutes = INTERVALS[n];
                }
            });
        });
        let news = match self.updates.status() {
            Status::Unknown => String::new(),
            Status::UpToDate => " · é a mais nova".into(),
            Status::New(v) => format!(" · saiu a {v}"),
        };
        let version = format!("BuckMe, versão {}{news}", full_version());
        if y + 30.0 < page.bottom() {
            text_at(ui, page.right_bottom(), egui::Align2::RIGHT_BOTTOM, &version, 12.0, 460.0, pal(ui).sub);
        }

        if self.preferences != before {
            if self.preferences.convert_to != before.convert_to {
                self.choices.choose(&self.preferences.convert_to);
            }
            if let Err(e) = self.preferences.save(&self.local_copy_file) {
                self.set_status(format!("Não consegui guardar as configurações: {e}"), true);
            }
        }
    }

    fn choose_theme(&mut self, ui: &mut Ui) {
        let sel = match self.data.dark_mode {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        // During the animation the new theme is not saved yet.
        let sel = self.theme_swap.as_ref().map_or(sel, |t| 1 + t.dark as usize);
        let middle = ui.max_rect().center();
        let Some(n) = segment(ui, &["Automático", "Claro", "Escuro"], sel, SegStyle::Brand, None, true) else { return };
        let dark = n == 2;
        if n == 0 {
            self.data.dark_mode = None;
            self.dirty = true;
        } else if dark != self.dark {
            let ctx = ui.ctx().clone();
            self.switch_theme(&ctx, middle);
        } else {
            self.data.dark_mode = Some(dark);
            self.dirty = true;
        }
    }

    pub(super) fn open_folder(&mut self) {
        let Some(folder) = self.local_copy_file.parent() else { return };
        if let Err(e) = std::process::Command::new("explorer").arg(folder).spawn() {
            self.set_status(format!("Não consegui abrir a pasta: {e}"), true);
        }
    }
}
