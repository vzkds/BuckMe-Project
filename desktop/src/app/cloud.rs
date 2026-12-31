//! Links the screen to the database: when to sync, what to show and the connection dialog.

use super::*;
use crate::database::{Address, Failure, SyncResult, Worker};
use crate::vault;
use crate::sync::DataDiff;
use buckme_core::relink::Relink;

/// How often it looks for news from other devices.
const INTERVAL: Duration = Duration::from_secs(10);
const AFTER_FAILURE: Duration = Duration::from_secs(20);
const AFTER_ERROR: Duration = Duration::from_secs(60);

/// A request in progress.
struct Flight {
    sent: Data,
    /// Set when it is the test of a new connection.
    candidate: Option<Address>,
}

pub struct Cloud {
    job_data: Worker,
    /// The connection in use. None = this PC only.
    address: Option<Address>,
    /// The one in the Windows vault: it stays there in local mode, so it is easy to go back.
    saved: Option<Address>,
    base: Option<Data>,
    database_id: Option<String>,
    revision: i64,
    local_only: bool,
    flight: Option<Flight>,
    pending: bool,
    next_at: Instant,
    last_ok: Option<Instant>,
    failure: Option<Failure>,
    /// New connection on hold until the user says which data wins.
    choice: Option<(Address, SyncResult)>,
    /// There are changes made offline: they do not go to the database without asking.
    offline: bool,
    /// The question, when the connection comes back.
    relink: Option<Relink>,
    /// The user already chose to link: now come the doubts, one by one.
    relinking: bool,
    /// "Agora não": waits until the app opens again or the user clicks the footer.
    postponed: bool,
}

impl Cloud {
    pub fn new_version(c: &LocalCopy, ctx: egui::Context) -> Self {
        let saved = vault::saved_address();
        let address = saved.clone().filter(|_| !c.local_only);
        let job_data = Worker::new(move || ctx.request_repaint());
        job_data.address(address.clone());
        Cloud {
            job_data,
            address,
            saved,
            base: c.base.clone(),
            database_id: c.database_id.clone(),
            revision: c.revision,
            local_only: c.local_only,
            flight: None,
            pending: c.pending(),
            next_at: Instant::now(),
            last_ok: None,
            failure: None,
            choice: None,
            // something was left from last time: it could not be sent
            offline: !c.local_only && c.base.is_some() && c.pending(),
            relink: None,
            relinking: false,
            postponed: false,
        }
    }

    pub fn needs_setup(&self) -> bool {
        self.address.is_none() && !self.local_only
    }

    /// Looks connected, without talking to anyone.
    #[cfg(test)]
    pub fn fake_online(&mut self) {
        self.address = Address::read("postgresql://ana:x@db.example.com:5432/buckme").ok();
        self.local_only = false;
        self.pending = false;
        self.last_ok = Some(Instant::now());
        self.next_at = Instant::now() + Duration::from_secs(3600);
    }

    /// As if the internet had just come back.
    #[cfg(test)]
    pub fn fake_reconnect(&mut self, base: &Data, here: &Data, bank: &Data) {
        self.offline = true;
        self.relink = Relink::between(base, here, bank);
    }

    #[cfg(test)]
    pub fn fake_doubts(&mut self) {
        self.relinking = true;
    }

    pub fn online(&self) -> bool {
        self.address.is_some()
    }

    /// Testing a new connection.
    pub fn connecting(&self) -> bool {
        self.flight.as_ref().is_some_and(|v| v.candidate.is_some())
    }

    /// Database and server of the connection in use or saved.
    pub fn summary(&self) -> Option<String> {
        self.address.as_ref().or(self.saved.as_ref()).map(Address::summary)
    }

    /// The local data was replaced. In local mode, this forgets where it had
    /// come from: going back online, the app asks which data wins.
    pub fn replaced_all(&mut self) {
        if self.address.is_none() {
            (self.base, self.database_id, self.revision) = (None, None, 0);
        }
    }

    pub fn local_copy(&self, data: &Data) -> LocalCopy {
        LocalCopy {
            data: data.clone(),
            base: self.base.clone(),
            database_id: self.database_id.clone(),
            revision: self.revision,
            local_only: self.local_only,
            offline: self.offline,
        }
    }

    /// The data changed here: send it soon.
    pub fn changed(&mut self, data: &Data) {
        self.pending = self.local_copy(data).pending();
        self.offline &= self.pending;
        // After an error, waits for the time to try again.
        if self.pending && self.failure.is_none() {
            self.next_at = Instant::now();
        }
    }

    fn send_changes(&mut self, data: &Data, candidate: Option<Address>) {
        let mut c = self.local_copy(data);
        // a new connection has its own question
        c.offline &= candidate.is_none();
        self.job_data.sync_now(c);
        self.flight = Some(Flight { sent: data.clone(), candidate });
    }

    /// Text, color and explanation for the footer.
    pub fn status(&self, p: &Pal, dark: bool) -> (&'static str, Color32, String) {
        let wait = if self.pending { " O que você fez está guardado neste PC e será enviado sozinho." } else { "" };
        if self.address.is_none() {
            return ("Só neste PC", p.sub, "Clique para escolher onde salvar".into());
        }
        if self.postponed && self.offline {
            return ("Falta vincular", notice(dark), "Há mudanças feitas sem internet esperando. Clique para mandar ao banco.".into());
        }
        match &self.failure {
            Some(Failure::NoConnection) => ("Sem conexão com o banco", notice(dark), format!("Tentando de novo a cada {} segundos.{wait}", AFTER_FAILURE.as_secs())),
            Some(f) => ("Problema no banco", p.bad, format!("{}{wait}", f.text())),
            None if self.pending || self.last_ok.is_none() => ("Sincronizando…", notice(dark), "Conversando com o banco de dados".into()),
            None => ("Sincronizado", p.good, "Tudo salvo no banco de dados".into()),
        }
    }
}

/// Amber that reads well in both themes.
fn notice(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0xf0, 0xb4, 0x4c)
    } else {
        Color32::from_rgb(0x9a, 0x58, 0x06)
    }
}

impl FinApp {
    /// Called every frame: takes the answer that arrived and asks for the next one.
    pub(super) fn sync_now(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.cloud.job_data.response() {
            self.receive(r);
        }
        if self.cloud.relink.is_some() && self.dialog.is_none() {
            self.open(Dialog::Relink);
        }
        if self.cloud.address.is_none() || self.cloud.flight.is_some() || self.cloud.choice.is_some() || self.cloud.relink.is_some() || (self.cloud.postponed && self.cloud.offline) {
            return;
        }
        let now = Instant::now();
        if now >= self.cloud.next_at {
            let Self { cloud, data, .. } = self;
            cloud.send_changes(data, None);
        } else {
            ctx.request_repaint_after(self.cloud.next_at - now);
        }
    }

    fn receive(&mut self, r: Result<Option<SyncResult>, Failure>) {
        let Some(flight) = self.cloud.flight.take() else { return };
        match r {
            Ok(new) => {
                // New connection with data on both sides: never picks by itself.
                let new = match (new, flight.candidate.clone()) {
                    (Some(n), Some(e)) if n.replaced && has_records(&self.data) && !DataDiff::between(&n.remote, &self.data).empty() => {
                        self.cloud.choice = Some((e, n));
                        self.open(Dialog::Choice);
                        return;
                    }
                    (n, _) => n,
                };
                self.cloud.failure = None;
                self.cloud.last_ok = Some(Instant::now());
                self.cloud.next_at = Instant::now() + INTERVAL;
                if let Some(n) = new.as_ref().filter(|n| n.read_only_pass) {
                    self.cloud.relink = self.cloud.base.as_ref().and_then(|b| Relink::between(b, &self.data, &n.remote));
                    if self.cloud.relink.is_none() {
                        // everything was undone in the meantime: carry on as usual
                        self.cloud.offline = false;
                        self.cloud.next_at = Instant::now();
                    }
                    return;
                }
                let replaced = new.as_ref().is_some_and(|n| n.replaced);
                self.cloud.offline = false;
                if let Some(n) = new {
                    self.apply(n, &flight.sent);
                }
                if let Some(e) = flight.candidate {
                    self.connected(e, replaced);
                }
                // still pending if something changed during the upload
                self.cloud.changed(&self.data);
            }
            Err(f) => {
                if flight.candidate.is_some() {
                    // Goes back to the connection that already worked (if any).
                    self.cloud.job_data.address(self.cloud.address.clone());
                    self.cloud.next_at = Instant::now();
                    if let Some(Dialog::Bank(b)) = &mut self.dialog {
                        b.is_testing = false;
                        b.without_tls = f == Failure::NoTls;
                        b.error = if b.without_tls { None } else { Some(f.text()) };
                    } else if f == Failure::NoConnection {
                        self.set_status(format!("{} Continua salvando só neste PC.", f.text()), true);
                    } else {
                        // the saved connection no longer works
                        self.open(Dialog::Bank(DatabaseForm { error: Some(f.text()), ..Default::default() }));
                    }
                    return;
                }
                self.cloud.next_at = Instant::now() + if f == Failure::NoConnection { AFTER_FAILURE } else { AFTER_ERROR };
                if f == Failure::NoConnection && self.cloud.pending && self.cloud.base.is_some() && !self.cloud.offline {
                    self.cloud.offline = true;
                    self.dirty = true;
                }
                self.cloud.failure = Some(f);
            }
        }
    }

    fn apply(&mut self, n: SyncResult, sent: &Data) {
        if n.replaced {
            // Nothing is lost: what was here stays in a file next to the data.
            let name = format!("antes-do-banco-{}.json", Local::now().format("%Y%m%d-%H%M%S"));
            if let Err(e) = self.cloud.local_copy(&self.data).save(&self.local_copy_file.with_file_name(name)) {
                self.cloud.failure = Some(Failure::Other(format!("Não consegui guardar uma cópia dos dados antigos: {e}")));
                self.cloud.next_at = Instant::now() + AFTER_ERROR;
                return;
            }
        }
        let mut data = n.remote.clone();
        data.dark_mode = self.data.dark_mode;
        data.next_id = data.next_id.max(self.data.next_id);
        // What the user did while the request was traveling.
        DataDiff::between(sent, &self.data).apply(&mut data);
        self.data = data;
        self.cloud.base = Some(n.remote);
        self.cloud.database_id = Some(n.database_id);
        self.cloud.revision = n.revision;
        self.check_choices();
        self.dirty = true;
    }

    /// Accounts and categories may be gone on another device or in the imported file.
    pub(super) fn check_choices(&mut self) {
        if self.data.account(self.sel_account).is_none() {
            self.sel_account = self.data.default_account();
        }
        if self.filter_account.is_some() && self.data.account(self.filter_account).is_none() {
            self.filter_account = None;
        }
        if matches!(self.filter_cat, Some(Some(id)) if self.data.category(Some(id)).is_none()) {
            self.filter_cat = None;
        }
    }

    fn connected(&mut self, e: Address, replaced: bool) {
        self.cloud.local_only = false;
        self.dirty = true;
        match vault::save_address(&e) {
            Ok(()) if replaced => self.set_status("Conectado. Usando os dados que já estavam no banco.", false),
            Ok(()) => self.set_status("Conectado. Seus dados agora ficam no banco.", false),
            Err(m) => self.set_status(format!("Conectado, mas só até fechar o app. {m}"), true),
        }
        self.cloud.saved = Some(e.clone());
        self.cloud.address = Some(e);
        if matches!(self.dialog, Some(Dialog::Bank(_) | Dialog::Choice)) {
            self.dialog = None;
        }
    }

    /// Finishes the connection that was on hold. `None` = gave up.
    fn choose(&mut self, use_this_pc: Option<bool>) {
        let Some((e, n)) = self.cloud.choice.take() else { return };
        self.cloud.next_at = Instant::now();
        match use_this_pc {
            None => self.cloud.job_data.address(self.cloud.address.clone()),
            Some(false) => {
                let now = self.data.clone();
                self.apply(n, &now);
                self.connected(e, true);
            }
            Some(true) => {
                // Keeps what the database had before replacing it.
                let name = format!("do-banco-{}.json", Local::now().format("%Y%m%d-%H%M%S"));
                if let Err(m) = LocalCopy::new_version(n.remote.clone()).save(&self.local_copy_file.with_file_name(name)) {
                    self.cloud.job_data.address(self.cloud.address.clone());
                    self.set_status(format!("Nada foi trocado: não consegui guardar uma cópia do banco ({m})."), true);
                    return;
                }
                // With the database as the base, the difference to the local data is exactly
                // what the next upload writes, deletions included.
                self.cloud.base = Some(n.remote);
                self.cloud.database_id = Some(n.database_id);
                self.cloud.revision = n.revision;
                self.connected(e, false);
                self.cloud.failure = None;
                let Self { cloud, data, .. } = self;
                cloud.changed(data);
            }
        }
    }

    pub(super) fn choice_dialog(&mut self, ctx: &egui::Context) -> Out {
        let Some((_, n)) = &self.cloud.choice else { return Out::Close };
        let sides = [("Neste PC", summary(&self.data)), ("No banco", summary(&n.remote))];
        let mut choice = None;
        let (close, _) = modal(ctx, "dlg_choice", "Quais dados você quer usar?", 540.0, false, |ui| {
            let p = pal(ui);
            ui.add(egui::Label::new(rt(
                "O banco já tem dados, e eles são diferentes dos que estão neste PC. O lado que você não escolher fica guardado num arquivo na pasta do app.",
                13.0, 420.0, p.text,
            )).wrap());
            for (i, (title, (total, count, last))) in sides.iter().enumerate() {
                ui.add_space(14.0);
                let r = take_row(ui, 92.0);
                card(ui, r);
                let inner = r.shrink2(vec2(18.0, 14.0));
                let mut c = top_down(ui, inner);
                c.spacing_mut().item_spacing.y = 3.0;
                c.label(rt(*title, 14.0, 630.0, p.ink));
                c.label(rt(format!("{total} · {count}"), 13.0, 500.0, p.text));
                c.add(egui::Label::new(rt(last.as_str(), 12.5, 430.0, p.sub)).truncate());
                let mut b = child(ui, inner, Layout::right_to_left(Align::Center));
                let text = if i == 0 { "Usar os deste PC" } else { "Usar os do banco" };
                if ActionButton::new(Btn::Primary, text).show(&mut b).clicked() {
                    choice = Some(i == 0);
                }
            }
        });
        if choice.is_some() || close {
            self.choose(choice);
            return Out::Close;
        }
        Out::Stay
    }

    /// "You were offline": what is waiting, then each transaction that looks repeated.
    pub(super) fn relink_dialog(&mut self, ctx: &egui::Context) -> Out {
        let Some(v) = &self.cloud.relink else { return Out::Close };
        let (mut relink_now, mut after, mut carry) = (false, false, None);
        let n = v.items.len();
        let doubt = if self.cloud.relinking { v.doubt() } else { None };
        let title = if doubt.is_some() { "Tem certeza?" } else { "Você estava sem internet" };
        let (close, _) = modal(ctx, "dlg_relink", title, 520.0, false, |ui| {
            let p = pal(ui);
            let row = |ui: &mut Ui, name: &str, detail: &str| {
                let r = take_row(ui, 44.0);
                text_at(ui, pos2(r.left(), r.top() + 25.0), egui::Align2::LEFT_TOP, detail, 12.0, 460.0, p.sub);
                let mut c = child(ui, Rect::from_min_size(pos2(r.left(), r.top() + 5.0), vec2(r.width(), 20.0)), Layout::left_to_right(Align::Center));
                c.add(egui::Label::new(rt(name, 13.5, 580.0, p.ink)).truncate().selectable(false));
                hline(ui, r.bottom(), r.left(), r.right());
            };
            match doubt {
                Some(s) => {
                    let (index, total) = v.account();
                    let text = format!("Já existe no banco um lançamento de {} nas últimas 24 horas. Quer levar o seu também?", format_money(s.mine.amount_cents));
                    ui.add(egui::Label::new(rt(text, 13.5, 450.0, p.text)).wrap());
                    ui.add_space(10.0);
                    for (from, t) in [("Feito aqui sem internet", &s.mine), ("Já está no banco", &s.same)] {
                        row(ui, &t.description, &format!("{from} · {} em {}", signed_money_text(t.signed()), format_date(t.date)));
                    }
                    if total > 1 {
                        ui.add_space(10.0);
                        ui.label(rt(format!("{index} de {total}"), 12.0, 500.0, p.sub));
                    }
                    ui.add_space(18.0);
                    let r = take_row(ui, 42.0);
                    for (r, (yes, style_of, t)) in split_cols(r, &[1.0, 1.0], 10.0).into_iter().zip([(false, Btn::Default, "Não, é o mesmo"), (true, Btn::Primary, "Sim, levar")]) {
                        let mut c = child(ui, r, Layout::left_to_right(Align::Center));
                        if ActionButton::new(style_of, t).w(r.width()).h(42.0).show(&mut c).clicked() {
                            carry = Some(yes);
                        }
                    }
                }
                None => {
                    let text = if n == 1 { "Uma mudança feita neste PC ainda não foi para o banco. Quer vincular agora?".into() } else { format!("{n} mudanças feitas neste PC ainda não foram para o banco. Quer vincular agora?") };
                    ui.add(egui::Label::new(rt(text, 13.5, 450.0, p.text)).wrap());
                    ui.add_space(10.0);
                    for i in v.items.iter().take(5) {
                        row(ui, &i.name, &i.detail);
                    }
                    if n > 5 {
                        ui.add_space(10.0);
                        ui.label(rt(format!("e mais {}", n - 5), 12.5, 500.0, p.sub));
                    }
                    ui.add_space(18.0);
                    let r = take_row(ui, 42.0);
                    let cols = split_cols(r, &[1.0, 1.0], 10.0);
                    let mut c = child(ui, cols[0], Layout::left_to_right(Align::Center));
                    after = ActionButton::new(Btn::Default, "Agora não").w(cols[0].width()).h(42.0).show(&mut c).clicked();
                    let mut c = child(ui, cols[1], Layout::left_to_right(Align::Center));
                    relink_now = ActionButton::new(Btn::Primary, "Vincular").w(cols[1].width()).h(42.0).show(&mut c).clicked();
                }
            }
        });
        if close || after {
            self.postpone_relink();
            return Out::Close;
        }
        if relink_now || carry.is_some() {
            self.cloud.relinking = true;
            if let (Some(v), Some(yes)) = (&mut self.cloud.relink, carry) {
                v.answer(yes);
            }
            if self.cloud.relink.as_ref().is_some_and(|v| v.doubt().is_none()) {
                self.relink_now();
                return Out::Close;
            }
        }
        Out::Stay
    }

    fn postpone_relink(&mut self) {
        (self.cloud.relink, self.cloud.relinking, self.cloud.postponed) = (None, false, true);
    }

    /// Click on the footer notice: reads the database again and asks once more.
    pub(super) fn resume_relink(&mut self) -> bool {
        let missing = self.cloud.postponed && self.cloud.offline;
        if missing {
            self.cloud.postponed = false;
            self.cloud.next_at = Instant::now();
        }
        missing
    }

    fn relink_now(&mut self) {
        let Some(v) = self.cloud.relink.take() else { return };
        let n = v.items.len();
        let duplicates = v.finish_relink(&mut self.data);
        self.cloud.relinking = false;
        self.cloud.offline = false;
        self.cloud.failure = None;
        self.dirty = true;
        let Self { cloud, data, .. } = self;
        cloud.changed(data);
        let outside = match duplicates {
            0 => String::new(),
            1 => " Um lançamento já estava no banco e não foi repetido.".into(),
            k => format!(" {k} lançamentos já estavam no banco e não foram repetidos."),
        };
        self.set_status(format!("{}{outside}", match n - duplicates { 0 => "Nada novo para vincular.".into(), 1 => "1 mudança vinculada.".into(), k => format!("{k} mudanças vinculadas.") }), false);
    }

    /// On closing: tries to deliver what is missing, without holding the user. What is not
    /// sent is in the local copy and goes on the next start.
    pub(super) fn last_sync(&mut self) {
        let end = Instant::now() + Duration::from_secs(4);
        if self.dirty {
            self.save();
        }
        while self.cloud.address.is_some() && self.cloud.choice.is_none() && self.cloud.failure.is_none() && !self.cloud.offline && (self.cloud.pending || self.cloud.flight.is_some()) {
            if self.cloud.flight.is_none() {
                let Self { cloud, data, .. } = self;
                cloud.send_changes(data, None);
            }
            let Some(r) = self.cloud.job_data.wait_for(end.saturating_duration_since(Instant::now())) else { break };
            self.receive(r);
            if self.dirty {
                self.save();
            }
        }
    }

    // ------------------------------------------------------------------ connection dialog

    pub(super) fn connect_database(&mut self, f: &mut DatabaseForm) -> bool {
        if f.is_testing {
            return false;
        }
        let mut e = match Address::read(&f.text) {
            Ok(e) => e,
            Err(m) => {
                f.error = Some(m);
                return false;
            }
        };
        // A request of the old connection is still on its way: the answer comes in a moment.
        if self.cloud.flight.is_some() {
            f.error = Some("Terminando a sincronização anterior. Tente de novo em alguns segundos.".into());
            return false;
        }
        e.allow_without_tls = f.without_tls;
        f.error = None;
        f.is_testing = true;
        self.test(e);
        false
    }

    fn test(&mut self, e: Address) {
        self.cloud.job_data.address(Some(e.clone()));
        let Self { cloud, data, .. } = self;
        cloud.send_changes(data, Some(e));
    }

    /// Stops talking to the database. Local data stays here, remote data stays there, and the
    /// connection stays in the vault for when the user wants to go back.
    pub(super) fn go_local(&mut self) {
        let was = self.cloud.online();
        self.cloud.job_data.address(None);
        self.cloud.address = None;
        self.cloud.failure = None;
        self.cloud.local_only = true;
        (self.cloud.offline, self.cloud.relink, self.cloud.relinking, self.cloud.postponed) = (false, None, false, false);
        self.dirty = true;
        if was {
            self.set_status("Agora salvando só neste PC. O que estava no banco continua lá.", false);
        }
    }

    /// Goes back to the saved connection or, without one, asks for it.
    pub(super) fn go_online(&mut self) {
        match self.cloud.saved.clone() {
            None => self.open(Dialog::Bank(DatabaseForm::default())),
            Some(_) if self.cloud.flight.is_some() => self.set_status("Terminando a sincronização anterior. Tente de novo em alguns segundos.", true),
            Some(e) => self.test(e),
        }
    }

    pub(super) fn database_dialog(&mut self, ctx: &egui::Context, f: &mut DatabaseForm, focus: bool) -> Out {
        if let (Some(e), false) = (&self.cloud.address, f.swap) {
            let summary = e.summary();
            return self.connected_database(ctx, f, &summary, e.allow_without_tls);
        }
        let mut only_here = false;
        let before = f.text.clone();
        let (close, res) = modal(ctx, "dlg_database", "Conectar ao banco de dados", 540.0, false, |ui| {
            let p = pal(ui);
            ui.add(egui::Label::new(rt(
                "Cole a linha de conexão do PostgreSQL que aparece no painel da sua hospedagem. Ela fica guardada no cofre de senhas do Windows, só neste PC.",
                13.0, 420.0, p.text,
            )).wrap());
            ui.add_space(14.0);
            labeled(ui, "Linha de conexão", |ui| {
                let field = egui::TextEdit::singleline(&mut f.text)
                    .password(true)
                    .hint_text(rt("postgresql://usuario:senha@endereco:porta/banco", 13.0, 400.0, p.sub))
                    .font(egui::FontId::proportional(13.0))
                    .text_color(p.ink)
                    .margin(Margin::symmetric(12, 13))
                    .desired_width(f32::INFINITY)
                    .min_size(vec2(0.0, 42.0));
                focus_if(ui.add_enabled(!f.is_testing, field), focus);
            });
            if f.without_tls {
                ui.add_space(12.0);
                ui.add(egui::Label::new(rt(
                    "Este banco não aceita conexão criptografada. Dá para usar assim, mas em redes de outras pessoas, como Wi-Fi público, alguém poderia ver os seus lançamentos. Se a hospedagem tiver opção de SSL, prefira ligar.",
                    12.5, 500.0, notice(ui.visuals().dark_mode),
                )).wrap());
            }
            error_line(ui, &f.error);
            if !f.is_testing && !f.swap && self.cloud.needs_setup() {
                ui.add_space(10.0);
                only_here = ActionButton::new(Btn::Link, "Usar só neste PC por enquanto").show(ui).clicked();
            }
            let label = match (f.is_testing, f.without_tls) {
                (true, _) => "Conectando…",
                (_, true) => "Conectar mesmo assim",
                _ => "Conectar",
            };
            modal_footer(ui, label, Btn::Primary, false)
        });
        if f.text != before {
            // another address: the decision about encryption starts over
            f.without_tls = false;
            f.error = None;
        }
        if only_here {
            self.go_local();
            return Out::Close;
        }
        // Enter does not accept the open connection: only a click on the button does.
        if f.without_tls && !res.unwrap_or_default().1 && !close && !res.unwrap_or_default().0 {
            return Out::Stay;
        }
        finish(close, res, ctx)
    }

    fn connected_database(&mut self, ctx: &egui::Context, f: &mut DatabaseForm, summary: &str, without_tls: bool) -> Out {
        let (text, color, tip) = self.cloud.status(pal_of(self.dark), self.dark);
        let last = match self.cloud.last_ok.map(|t| t.elapsed().as_secs()) {
            Some(s) if s < 60 => "Última conferida: agora há pouco".to_string(),
            Some(s) => format!("Última conferida: há {} min", s / 60),
            None => "Ainda não conferido desde que o app abriu".to_string(),
        };
        let (mut now, mut shut_down, mut folder) = (false, false, false);
        let (close, _) = modal(ctx, "dlg_database_ok", "Banco de dados", 500.0, false, |ui| {
            let p = pal(ui);
            ui.horizontal(|ui| {
                dot(ui, color);
                ui.label(rt(text, 15.0, 600.0, p.ink));
            });
            ui.add(egui::Label::new(rt(tip, 13.0, 430.0, p.text)).wrap());
            ui.add_space(10.0);
            ui.add(egui::Label::new(rt(summary, 13.0, 430.0, p.sub)).wrap());
            ui.label(rt(last, 13.0, 430.0, p.sub));
            if without_tls {
                ui.add(egui::Label::new(rt("Conexão sem criptografia: evite usar em Wi-Fi público.", 12.5, 500.0, notice(ui.visuals().dark_mode))).wrap());
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                now = ActionButton::new(Btn::Primary, "Sincronizar agora").show(ui).clicked();
                f.swap = ActionButton::new(Btn::Default, "Trocar conexão").show(ui).clicked();
                shut_down = ActionButton::new(Btn::Default, "Desconectar").show(ui).on_hover_text("Volta a salvar só neste PC e esquece a conexão. O banco não é apagado.").clicked();
            });
            ui.add_space(8.0);
            folder = ActionButton::new(Btn::Link, "Abrir a pasta da cópia local").icon(Icon::FolderOpen).show(ui).clicked();
        });
        if now {
            self.cloud.failure = None;
            self.cloud.next_at = Instant::now();
        }
        if f.swap {
            self.focus_first = true;
        }
        if shut_down {
            vault::forget_address();
            self.cloud.saved = None;
            self.go_local();
            return Out::Close;
        }
        if folder {
            self.open_folder();
        }
        if close {
            Out::Close
        } else {
            Out::Stay
        }
    }
}

pub(super) fn has_records(d: &Data) -> bool {
    !d.transactions.is_empty() || !d.transfers.is_empty()
}

/// Today's total, count and latest transaction, to recognize the data.
pub(super) fn summary(d: &Data) -> (String, String, String) {
    let today = Local::now().date_naive();
    let n = d.transactions.len();
    let last = d.transactions.iter().filter(|t| t.date <= today).max_by_key(|t| (t.date, t.id));
    (
        money_text(d.balance_until(today)),
        if n == 1 { "1 lançamento".into() } else { format!("{n} lançamentos") },
        last.map(|t| format!("Último: {} em {}", t.description, format_date(t.date))).unwrap_or_else(|| "Sem lançamentos".into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// The path of someone whose host has no SSL: first the warning, and it only connects
    /// without encryption after the click on "Conectar mesmo assim".
    #[test]
    fn database_without_ssl_warns_before_connecting() {
        // fake server: answers "N" (no SSL) and records whatever else it receives
        let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = srv.local_addr().unwrap().port();
        let (tx, received_rows) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for s in srv.incoming() {
                let mut s = s.unwrap();
                s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut b = [0u8; 256];
                s.read_exact(&mut b[..8]).unwrap();
                s.write_all(b"N").unwrap();
                let n = s.read(&mut b).unwrap_or(0);
                tx.send(n).unwrap();
            }
        });

        let ctx = egui::Context::default();
        let local_copy = LocalCopy::new_version(Data::with_defaults());
        let path = std::env::temp_dir().join(format!("buckme-test-{port}.json"));
        let mut cloud = Cloud::new_version(&local_copy, ctx.clone());
        cloud.address = None;
        let mut app = FinApp::build(&ctx, local_copy, path, cloud, false);

        let mut f = DatabaseForm { text: format!("postgresql://ana:s@1@127.0.0.1:{port}/b"), ..Default::default() };
        let step = |app: &mut FinApp, mut f: DatabaseForm| -> DatabaseForm {
            assert!(!app.connect_database(&mut f));
            assert!(f.is_testing && f.error.is_none());
            app.dialog = Some(Dialog::Bank(f));
            let r = app.cloud.job_data.wait_for(Duration::from_secs(8)).unwrap();
            app.receive(r);
            match app.dialog.take() {
                Some(Dialog::Bank(f)) => f,
                _ => panic!("a janela não podia fechar"),
            }
        };
        f = step(&mut app, f);
        assert!(f.without_tls && !f.is_testing && f.error.is_none());
        assert_eq!(received_rows.recv().unwrap(), 0, "nada pode ser enviado antes da decisão");
        f = step(&mut app, f);
        assert!(!f.without_tls && f.error.is_some(), "o servidor de mentira fecha a conexão");
        assert!(received_rows.recv().unwrap() > 0, "agora tentou entrar");
        assert!(app.cloud.address.is_none(), "conexão que falhou não fica configurada");
    }

    /// The whole path with a real PostgreSQL: paste, accept without SSL, add an entry,
    /// close, open again and join the same database from another PC.
    #[test]
    fn paste_connect_and_reopen() {
        let Some(e) = crate::database::samples::clean_database("t_screen") else { return };
        let folder = std::env::temp_dir().join(format!("buckme-screen-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let ctx = egui::Context::default();
        let open = |name: &str, new: Option<Data>| {
            let path = folder.join(name);
            let local_copy = new.map(LocalCopy::new_version).unwrap_or_else(|| LocalCopy::read(&path).unwrap());
            let cloud = Cloud::new_version(&local_copy, ctx.clone());
            FinApp::build(&ctx, local_copy, path, cloud, true)
        };
        let open_connection = |app: &mut FinApp| {
            let text = format!("  postgresql://{}:{}@{}:{}/{}\n", e.user, e.password, e.host, e.port, e.database);
            let mut f = DatabaseForm { text, ..Default::default() };
            for without_tls in [false, true] {
                assert_eq!(f.without_tls, without_tls, "{:?}", f.error);
                app.connect_database(&mut f);
                app.dialog = Some(Dialog::Bank(f));
                let r = app.cloud.job_data.wait_for(Duration::from_secs(10)).unwrap();
                app.receive(r);
                f = match app.dialog.take() {
                    Some(Dialog::Bank(f)) => f,
                    other_one => {
                        app.dialog = other_one;
                        return;
                    }
                };
            }
            panic!("não conectou: {:?}", f.error);
        };

        let mut app = open("pc.json", Some(data_file("first", 50, 100)));
        assert!(app.cloud.needs_setup());
        open_connection(&mut app);
        assert!(app.dialog.is_none() && app.cloud.address.is_some() && !app.cloud.pending);
        app.data.transactions.push(data_file("second", 51, 200).transactions.remove(0));
        app.dirty = true;
        app.last_sync();
        assert!(!app.cloud.pending && app.cloud.failure.is_none());
        drop(app);

        let mut app = open("pc.json", None);
        assert!(app.cloud.address.is_some(), "a conexão ficou no cofre do Windows");
        assert_eq!(app.data.transactions.len(), 2);

        // local mode: nothing leaves, and the connection stays saved
        app.go_local();
        app.data.transactions.push(data_file("third", 52, 300).transactions.remove(0));
        app.last_sync();
        assert!(!app.cloud.online() && app.cloud.flight.is_none());
        drop(app);
        let mut app = open("pc.json", None);
        assert!(!app.cloud.online() && !app.cloud.needs_setup() && app.cloud.summary().is_some());

        // back online: what was done in the meantime goes in without asking
        let go_back = |app: &mut FinApp| {
            app.go_online();
            assert!(app.cloud.connecting());
            let r = app.cloud.job_data.wait_for(Duration::from_secs(10)).unwrap();
            app.receive(r);
        };
        go_back(&mut app);
        assert!(app.dialog.is_none() && app.cloud.online() && !app.cloud.local_only);
        app.last_sync();
        assert_eq!(app.data.transactions.len(), 3);

        // but if the local data was replaced by a file, it asks which data wins
        app.go_local();
        app.data = data_file("do arquivo", 70, 7);
        app.cloud.replaced_all();
        go_back(&mut app);
        assert!(matches!(app.dialog, Some(Dialog::Choice)));
        app.choose(Some(false));
        assert_eq!(app.data.transactions.len(), 3);
        app.save();
        drop(app);

        vault::forget_address();
        let mut other = open("other.json", Some(data_file("sample", 90, 5)));
        open_connection(&mut other);
        assert!(matches!(other.dialog, Some(Dialog::Choice)));
        other.choose(Some(false));
        assert_eq!(other.data.transactions.len(), 3);
        assert!(other.cloud.address.is_some());
        vault::forget_address();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn data_file(desc: &str, id: u64, amount: i64) -> Data {
        let mut d = Data::with_defaults();
        d.transactions.push(Transaction {
            id,
            date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            description: desc.into(),
            amount_cents: amount,
            kind: Kind::Expense,
            category_id: None,
            payment: String::new(),
            notes: String::new(),
            account_id: None,
            is_bill: false,
            paid_on: None,
        });
        d
    }

    /// Everything works offline; when the internet is back, it asks before sending.
    #[test]
    fn asks_before_linking_offline_work() {
        let ctx = egui::Context::default();
        let base = data_file("Aluguel", 50, 900_00);
        let mut bank = base.clone();
        bank.transactions.push(data_file("Padaria", 60, 15_00).transactions.remove(0));
        let open = |leftover: bool| {
            let mut local_copy = LocalCopy::new_version(base.clone());
            (local_copy.base, local_copy.database_id, local_copy.revision) = (Some(base.clone()), Some("x".into()), 3);
            if leftover {
                local_copy.data.transactions.push(data_file("Mercado", 90, 80_00).transactions.remove(0));
            }
            let mut cloud = Cloud::new_version(&local_copy, ctx.clone());
            cloud.address = Address::read("postgresql://u:p@127.0.0.1:1/b").ok();
            FinApp::build(&ctx, local_copy, std::env::temp_dir().join("buckme-relink.json"), cloud, false)
        };
        let flight = |app: &mut FinApp, r| {
            app.cloud.flight = Some(Flight { sent: app.data.clone(), candidate: None });
            app.receive(r);
        };
        let was_read = || Ok(Some(SyncResult { remote: bank.clone(), database_id: "x".into(), revision: 4, replaced: false, read_only_pass: true }));

        // going offline with nothing to send raises no question at all
        let mut app = open(false);
        flight(&mut app, Err(Failure::NoConnection));
        assert!(!app.cloud.offline);
        app.data.transactions.push(data_file("bakery", 70, 15_00).transactions.remove(0));
        app.data.transactions.push(data_file("Uber", 71, 23_00).transactions.remove(0));
        app.cloud.pending = true;
        flight(&mut app, Err(Failure::NoConnection));
        assert!(app.cloud.offline && app.cloud.local_copy(&app.data).offline);

        // it is back: the dialog opens, and "agora não" keeps everything
        flight(&mut app, was_read());
        app.cloud.next_at = Instant::now() + Duration::from_secs(60);
        app.sync_now(&ctx);
        assert!(matches!(app.dialog.take(), Some(Dialog::Relink)));
        assert_eq!(app.cloud.relink.as_ref().unwrap().items.len(), 2);
        app.postpone_relink();
        assert!(app.data.transactions.len() == 3 && app.cloud.pending && app.cloud.postponed);
        assert_eq!(app.cloud.status(pal_of(false), false).0, "Falta vincular");

        // clicked the footer: asks again, and the repeated one stays out
        assert!(app.resume_relink());
        flight(&mut app, was_read());
        app.cloud.relink.as_mut().unwrap().answer(false);
        app.relink_now();
        assert!(!app.cloud.offline && app.cloud.pending);
        let names: Vec<_> = app.data.transactions.iter().map(|t| t.description.as_str()).collect();
        assert_eq!(names, ["Aluguel", "Uber"]);

        // what was left from the last run also asks
        assert!(open(true).cloud.offline && !open(false).cloud.offline);
    }

    /// Database and PC with different data: it asks, and the losing side stays in a file.
    #[test]
    fn data_on_both_sides_only_changes_by_choice() {
        for (case, choice) in [("pc", Some(true)), ("database", Some(false)), ("give_up", None)] {
            let folder = std::env::temp_dir().join(format!("buckme-choice-{}-{case}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let ctx = egui::Context::default();
            let local_copy = LocalCopy::new_version(data_file("mine", 50, 100));
            let mut cloud = Cloud::new_version(&local_copy, ctx.clone());
            cloud.address = None;
            let mut app = FinApp::build(&ctx, local_copy, folder.join("copia-local.json"), cloud, false);
            let mut bank = data_file("sample", 50, 999);
            bank.transactions.push(data_file("exemplo 2", 51, 5).transactions.remove(0));
            // address that does not exist: nothing leaves this test
            let e = Address::read("postgresql://u:p@127.0.0.1:1/b").unwrap();
            app.cloud.flight = Some(Flight { sent: app.data.clone(), candidate: Some(e) });
            app.receive(Ok(Some(SyncResult { remote: bank.clone(), database_id: "x".into(), revision: 7, replaced: true, read_only_pass: false })));
            assert!(matches!(app.dialog, Some(Dialog::Choice)));
            assert_eq!(app.data.transactions[0].description, "mine", "nada muda antes da escolha");
            assert!(app.cloud.address.is_none());

            app.choose(choice);
            let saved = |prefix: &str| {
                std::fs::read_dir(&folder).unwrap().filter_map(|f| {
                    let f = f.unwrap();
                    f.file_name().to_string_lossy().starts_with(prefix).then(|| LocalCopy::read(&f.path()).unwrap().data)
                }).next()
            };
            match choice {
                Some(true) => {
                    assert_eq!(app.data.transactions.len(), 1);
                    let c = app.cloud.local_copy(&app.data);
                    assert_eq!((c.database_id.as_deref(), c.revision), (Some("x"), 7));
                    // what the next upload will do to the database makes both equal
                    let d = DataDiff::between(c.base.as_ref().unwrap(), &c.data);
                    d.apply(&mut bank);
                    assert!(DataDiff::between(&bank, &app.data).empty());
                    assert_eq!(bank.transactions.len(), 1);
                    assert_eq!(saved("do-banco-").unwrap().transactions.len(), 2);
                    assert!(app.cloud.address.is_some() && app.cloud.pending);
                }
                Some(false) => {
                    assert_eq!(app.data.transactions.len(), 2);
                    assert_eq!(saved("antes-do-banco-").unwrap().transactions[0].description, "mine");
                    assert!(app.cloud.address.is_some());
                }
                None => {
                    assert_eq!(app.data.transactions[0].description, "mine");
                    assert!(app.cloud.address.is_none() && app.cloud.choice.is_none());
                }
            }
            std::fs::remove_dir_all(&folder).unwrap();
        }
        vault::forget_address();
    }

    /// The same form makes a paid expense, installments, a future expense and a repeating income.
    #[test]
    fn one_form_for_everything() {
        let ctx = egui::Context::default();
        let mut local_copy = LocalCopy::new_version(Data::with_defaults());
        local_copy.local_only = true;
        let cloud = Cloud::new_version(&local_copy, ctx.clone());
        let mut app = FinApp::build(&ctx, local_copy, std::env::temp_dir().join("buckme-form.json"), cloud, true);
        let today = Local::now().date_naive();
        let month = FinApp::current_month();
        let (bank, cash_id) = (app.data.default_account(), app.data.cash_account());
        let save = |app: &mut FinApp, kind: Kind, account: Option<u64>, changes: &dyn Fn(&mut TxForm)| {
            let n = app.data.transactions.len();
            let mut f = TxForm::new(&app.data, kind, month, account);
            f.amount = "100".into();
            f.description = "Teste".into();
            changes(&mut f);
            assert!(app.submit_tx(&mut f), "{:?}", f.error);
            app.data.transactions[n..].to_vec()
        };

        // paid at once: it already left the account, it is not a bill
        let t = save(&mut app, Kind::Expense, cash_id, &|_| {});
        assert!(t.len() == 1 && !t[0].is_bill && t[0].payment == "Dinheiro" && t[0].account_id == cash_id);
        assert_eq!(app.data.balance_by_kind(AccountKind::Cash, today), -10_000);

        // installments with the first one paid: the rest stays in Bills
        let t = save(&mut app, Kind::Expense, None, &|f| f.times = 3);
        assert_eq!(t.iter().map(|t| t.to_pay()).collect::<Vec<_>>(), [false, true, true]);
        assert!(t[0].description == "Teste (1/3)" && t[0].account_id == bank && t[0].payment.is_empty());
        assert_eq!(app.data.balance_by_kind(AccountKind::Bank, today), -10_000);

        // fixed bill, without numbering
        let t = save(&mut app, Kind::Expense, None, &|f| (f.times, f.to_pay, f.number_them) = (2, true, false));
        assert!(t.iter().all(|t| t.to_pay() && t.description == "Teste"));

        // a future date becomes a bill even when marked as paid
        let tomorrow = format_date(today + chrono::Duration::days(1));
        let t = save(&mut app, Kind::Expense, None, &|f| f.date = tomorrow.clone());
        assert!(t[0].to_pay());

        // income is never a bill
        let t = save(&mut app, Kind::Income, None, &|f| (f.times, f.to_pay) = (3, true));
        assert!(t.len() == 3 && t.iter().all(|t| !t.is_bill && t.description == "Teste"));
        assert_eq!(app.data.balance_by_kind(AccountKind::Bank, today), 0);

        // editing an installment neither duplicates it nor touches what was already paid
        let paid = app.data.transactions[1].clone();
        let n = app.data.transactions.len();
        let mut f = TxForm::edit(&paid);
        f.amount = "150".into();
        assert!(app.submit_tx(&mut f));
        assert_eq!(app.data.transactions.len(), n);
        assert!(app.data.transactions[1].paid_on == paid.paid_on && app.data.transactions[1].amount_cents == 15_000);
    }

    /// Bill in 3 installments, one of them paid with another account, and only then the balance changes.
    #[test]
    fn split_and_pay() {
        let ctx = egui::Context::default();
        let mut local_copy = LocalCopy::new_version(Data::with_defaults());
        local_copy.local_only = true;
        let cloud = Cloud::new_version(&local_copy, ctx.clone());
        let mut app = FinApp::build(&ctx, local_copy, std::env::temp_dir().join("buckme-installments.json"), cloud, true);
        let today = Local::now().date_naive();
        let month = FinApp::current_month();

        let mut f = TxForm::new(&app.data, Kind::Expense, month, None);
        f.to_pay = true;
        assert!(!app.submit_tx(&mut f) && f.error.is_some(), "sem valor não salva");
        f.description = "Celular".into();
        f.amount = "1.200,50".into();
        f.times = 3;
        assert!(app.submit_tx(&mut f));
        let names: Vec<_> = app.data.transactions.iter().map(|t| t.description.as_str()).collect();
        assert_eq!(names, ["Celular (1/3)", "Celular (2/3)", "Celular (3/3)"]);
        assert_eq!(app.data.bills_in(add_months(month, 2)).missing(), 120050);
        assert_eq!(app.data.committed().missing(), 3 * 120050);
        assert_eq!(app.data.balance_until(today), 0);

        let id = app.data.transactions[0].id;
        let mut p = PayForm::new(&app.data, vec![id]);
        p.account = app.data.cash_account();
        p.date = format_date(today + chrono::Duration::days(1));
        assert!(!app.submit_payment(&mut p), "não dá para pagar amanhã");
        p.date = format_date(today);
        assert!(app.submit_payment(&mut p));
        assert_eq!(app.data.bills_in(month).missing(), 0);
        assert_eq!(app.data.balance_by_kind(AccountKind::Cash, today), -120050);
        assert_eq!(app.data.balance_by_kind(AccountKind::Bank, today), 0);
    }
}
