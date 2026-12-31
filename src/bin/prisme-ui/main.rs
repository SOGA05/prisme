//! Interface de réglage : ouverte à la demande, elle ne consomme rien une fois fermée.
#![windows_subsystem = "windows"]
mod helpers;
mod own;
mod panels;
mod preview;
mod screens;
mod stage;
#[cfg(test)]
mod shots;
#[cfg(test)]
mod tests;
mod theme;
mod welcome;
mod widgets;

use eframe::egui::*;
use prisme::ipc::{self, Board, Ipc, Status};
use prisme::lang::{self, tf, tr};
use prisme::layout::{self, Led};
use prisme::model::*;
use prisme::server::Phase;
use prisme::{devices, expr, win};
use std::time::{Duration, Instant};
use theme::*;

#[derive(PartialEq, Clone, Copy, Debug)]
enum Tab {
    Layer,
    Devices,
    Screens,
    Settings,
}
/// Ce que la galerie est en train de choisir.
#[derive(PartialEq, Clone, Copy, Debug)]
enum Pick {
    Add,
    Change,
    Profile,
}

struct App {
    /// Langue de la dernière image dessinée.
    lang: Lang,
    ipc: Ipc,
    /// Faux dans les tests : ni moteur lancé, ni fichier écrit, ni registre modifié.
    live: bool,
    cfg: Config,
    seq: u32,
    status: Option<Status>,
    frame: Vec<Rgb>,
    leds: Vec<Led>,
    tab: Tab,
    sel: usize,
    stop: usize,
    brush: Rgb,
    brush_mode: LedMode,
    /// Appareil en cours de personnalisation, LED par LED.
    solo: Option<String>,
    /// Dernier appareil agrandi : la scène s'en éloigne en douceur.
    zoomed: String,
    others: helpers::Others,
    install: helpers::Install,
    updates: helpers::Updates,
    /// Résumé affiché par « Signaler un problème ».
    report: Option<String>,
    drag_zone: Option<(String, bool)>,
    rename: Option<(String, String)>,
    import: Option<(String, String)>,
    pick: Option<Pick>,
    toast: Option<(String, Instant, bool)>,
    undo: Vec<Config>,
    redo: Vec<Config>,
    changed_at: Instant,
    /// Appui de souris en cours, et celui du dernier changement (heure de l'appui).
    press: Option<f64>,
    changed_in: Option<f64>,
    /// La prochaine modification est une étape d'annulation à part entière.
    step: bool,
    autostart: bool,
    /// Matériel piloté directement et branché : (clavier, carte mère).
    found: devices::Detected,
    ram: Vec<prisme::ram::Stick>,
    apps: Vec<String>,
    script_err: (String, Option<String>),
    started: Instant,
    born: Instant,
    light: Light,
    previews: preview::Previews,
    /// Identités stables des calques affichés : elles permettent d'animer leur déplacement.
    ids: Vec<u64>,
    ids_of: String,
    next_id: u64,
    lift: Option<u64>,
    screens: screens::View,
    /// Où la scène est dessinée ; sa largeur donne l'échelle.
    scene: Rect,
    /// Étape de la visite guidée ; 0 est l'accueil.
    tour: Option<usize>,
    news: bool,
    greeted: bool,
    spots: welcome::Spots,
}

impl App {
    fn new(ipc: Ipc, board: Board, live: bool) -> App {
        if live && !ipc::engine_running() {
            Self::spawn_engine();
        }
        let t = Instant::now();
        while live && (ipc.seq() == 0 || !ipc::engine_running()) && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (seq, cfg) = ipc.get_config().unwrap_or_else(|| (0, if live { Config::load() } else { Config::default() }));
        App {
            lang: cfg.lang, leds: layout::build(&cfg), ipc, live, cfg, seq, status: None, frame: vec![], tab: Tab::Layer, sel: 0, stop: 0,
            brush: [255, 90, 0], brush_mode: LedMode::Fixed, solo: None, zoomed: String::new(), others: Default::default(), install: Default::default(), updates: Default::default(), report: None, drag_zone: None, rename: None, import: None, pick: None, toast: None, undo: vec![], redo: vec![],
            changed_at: Instant::now(), press: None, changed_in: None, step: true, autostart: live && win::autostart(),
            found: if live { devices::detected() } else { devices::Detected::ALL }, ram: if live { prisme::ram::sticks() } else { vec![] }, apps: vec![], script_err: Default::default(),
            started: Instant::now(), born: Instant::now(), light: Light::default(), previews: Default::default(),
            ids: vec![], ids_of: String::new(), next_id: 0, lift: None, screens: screens::View::new(board), scene: Rect::ZERO, tour: None, news: false, greeted: !live, spots: Default::default(),
        }
    }
    fn spawn_engine() {
        // fenêtre de développement : ne jamais disputer les LED au Prisme installé
        if ipc::space() != "Prisme" {
            return;
        }
        if let Ok(p) = std::env::current_exe() {
            let _ = std::process::Command::new(p.with_file_name("prisme.exe")).arg("--tray").spawn();
        }
    }
    fn browse(&self, to: &str) {
        if self.live {
            win::open_url(to);
        }
    }
    fn start_engine(&mut self) {
        if self.live {
            Self::spawn_engine();
        }
        self.started = Instant::now();
    }
    fn cur(&self) -> usize {
        self.cfg.profiles.iter().position(|p| p.name == self.cfg.active).unwrap_or(0)
    }
    fn select(&mut self, k: usize) {
        self.sel = k;
        self.stop = 0;
    }
    fn unique(&self, base: &str) -> String {
        let base = if base.trim().is_empty() { tr("Profil") } else { base.trim() };
        (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") })
            .find(|n| !self.cfg.profiles.iter().any(|p| p.name == *n)).unwrap()
    }
    fn add_profile(&mut self, p: Profile) {
        let name = self.unique(&p.name);
        self.cfg.active = name.clone();
        self.cfg.profiles.push(Profile { name, ..p });
        self.step = true;
        self.select(0);
    }
    fn copy_profile(&mut self, i: usize) {
        self.add_profile(self.cfg.profiles[i].clone());
    }
    fn say(&mut self, text: String, undo: bool) {
        self.toast = Some((text, Instant::now(), undo));
        self.step |= undo;
    }
    /// Attribue une identité à chaque calque du profil affiché.
    fn sync_ids(&mut self, i: usize) {
        let p = &self.cfg.profiles[i];
        if self.ids_of != p.name || self.ids.len() != p.layers.len() {
            self.ids_of = p.name.clone();
            self.ids = (0..p.layers.len() as u64).map(|k| self.next_id + 1 + k).collect();
            self.next_id += p.layers.len() as u64;
            self.lift = None;
        }
    }

    // ------------------------------------------------------------ Modifications

    fn commit(&mut self, before: Config) {
        // avoir vu la visite ou les nouveautés n'est pas une étape à annuler
        if (Config { welcomed: self.cfg.welcomed, seen: self.cfg.seen.clone(), ..before.clone() }) == self.cfg {
            return self.send();
        }
        // un geste compte pour une seule étape, même lent : tant que le bouton de la souris n'est pas relâché
        let same = self.press.is_some() && self.press == self.changed_in;
        self.changed_in = self.press;
        if self.step || (!same && self.changed_at.elapsed() > Duration::from_millis(600)) {
            self.undo.push(before);
            if self.undo.len() > 60 {
                self.undo.remove(0);
            }
        }
        self.step = false;
        self.redo.clear();
        self.changed_at = Instant::now();
        self.send();
    }
    fn undo(&mut self) {
        if let Some(c) = self.undo.pop() {
            let old = std::mem::replace(&mut self.cfg, c);
            self.restored(&old);
            self.redo.push(old);
        }
    }
    fn redo(&mut self) {
        if let Some(c) = self.redo.pop() {
            let old = std::mem::replace(&mut self.cfg, c);
            self.restored(&old);
            self.undo.push(old);
        }
    }
    fn restored(&mut self, old: &Config) {
        (self.cfg.welcomed, self.cfg.seen) = (old.welcomed, old.seen.clone());
        self.step = true;
        let n = self.cfg.profiles[self.cur()].layers.len();
        self.select(self.sel.min(n.saturating_sub(1)));
        self.send();
    }
    fn send(&mut self) {
        self.cfg.normalize();
        self.leds = layout::build(&self.cfg);
        if let Some(s) = self.ipc.put_config(&self.cfg, true) {
            self.seq = s;
        }
        if self.status.is_none() && self.live {
            let _ = self.cfg.save();
        }
    }

    fn poll(&mut self) {
        // changement venu du moteur (menu, raccourci) : le reprendre
        if self.ipc.seq() != self.seq {
            if let Some((s, c)) = self.ipc.get_config() {
                (self.seq, self.cfg) = (s, c);
                self.leds = layout::build(&self.cfg);
            }
        }
        let was = self.status.is_some();
        self.status = self.ipc.get_status(&mut self.frame);
        if was && self.status.is_none() {
            self.started = Instant::now();
        }
    }

    // ------------------------------------------------------------ Menu et barre du haut

    fn nav(&mut self, ui: &mut Ui, r: Rect) {
        const H: f32 = 60.0;
        let ctx = ui.ctx().clone();
        let all = [(Tab::Layer, icon::COLOR, "Éclairage"), (Tab::Devices, icon::KEYS, "Appareils"), (Tab::Screens, icon::SCREEN, "Écrans"), (Tab::Settings, icon::GEAR, "Réglages")];
        let at = |k: f32| Rect::from_min_size(r.min + vec2(8.0, 12.0 + k * (H + 6.0)), vec2(r.width() - 16.0, H));
        let k = all.iter().position(|a| a.0 == self.tab).unwrap_or(0);
        let y = glide(&ctx, Id::unique("page-active"), at(k as f32).top() - r.top());
        ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + 8.0, r.top() + y), vec2(r.width() - 16.0, H)), 12.0, RAISED);
        // un trait de lumière suit la page ouverte
        let mark = Rect::from_center_size(pos2(r.left() + 9.5, r.top() + y + H / 2.0), vec2(3.0, 26.0));
        ui.painter().add(Shadow { offset: [0, 0], blur: 16, spread: 1, color: accent(&ctx).gamma_multiply(0.45) }.as_shape(mark, 2));
        ui.painter().rect_filled(mark, 2.0, accent(&ctx));
        for (i, (t, ico, name)) in all.into_iter().enumerate() {
            let name = tr(name);
            let c = at(i as f32);
            let resp = ui.interact(c, Id::unique(("page", i)), Sense::click());
            let on = t == self.tab;
            resp.widget_info(|| WidgetInfo::selected(accesskit::Role::Tab, true, on, name));
            let h = anim(&ctx, resp.id, on || resp.hovered());
            let sel = anim(&ctx, resp.id.with("choisi"), on);
            let col = DIM.lerp_to_gamma(TEXT, h);
            ui.painter().text(c.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, ico, icons(20.0), col.lerp_to_gamma(accent(&ctx), sel));
            ui.painter().text(c.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, name, if on { bold(12.0) } else { font(12.0) }, col);
            if resp.has_focus() {
                ui.painter().rect_stroke(c, 12.0, Stroke::new(1.5, TEXT), StrokeKind::Inside);
            }
            if resp.clicked() && !on {
                self.tab = t;
                self.solo = None;
                if self.live {
                    self.found = devices::detected();
                }
            }
        }
        // le coût du moteur reste toujours visible
        let b = Rect::from_min_max(pos2(r.left() + 4.0, r.bottom() - 46.0), pos2(r.right() - 4.0, r.bottom() - 10.0));
        let c = b.center();
        if let Some(s) = self.status {
            ui.painter().text(c - vec2(0.0, 8.0), Align2::CENTER_CENTER, lang::num(format!("{:.2} %", s.cpu * 100.0)), bold(12.5), TEXT);
            ui.painter().text(c + vec2(0.0, 8.0), Align2::CENTER_CENTER, tf("{} Mo", &[&lang::num(format!("{:.1}", s.mem as f32 / 1048576.0))]), font(12.0), DIM);
            ui.interact(b, Id::unique("cout"), Sense::hover()).on_hover_text(tr("Ce que Prisme consomme en ce moment : processeur et mémoire du moteur."));
        }
    }

    /// Ce qui mérite l'attention de l'utilisateur, s'il y a quelque chose.
    fn notice(&self) -> Option<String> {
        let s = self.status?;
        let used = |f: &dyn Fn(&str) -> bool| self.cfg.lit().any(|(k, _)| f(k));
        if s.off > 0 {
            return Some(tr(["Éteint : session verrouillée", "Éteint : PC inactif"][(s.off as usize - 1).min(1)]).into());
        }
        [(s.kb, used(&|k| k == "kb"), "Clavier introuvable"), (s.al80, used(&|k| k == AL80), "Clavier introuvable"), (s.aio, used(&|k| k == AIO), "Watercooling introuvable"), (s.mobo, used(&on_board), "Carte mère introuvable"), (s.orgb, self.cfg.openrgb, if Phase::from(s.server) == Phase::Starting { "Recherche de ton matériel..." } else { "OpenRGB n'est pas prêt" })]
            .into_iter().find(|a| a.1 && a.0 == 0).map(|a| tr(a.2).into())
    }

    fn header(&mut self, ui: &mut Ui, r: Rect, jump: &mut i32) {
        let name = match self.tab {
            Tab::Layer => self.cfg.active.clone(),
            Tab::Devices => tr("Appareils").into(),
            Tab::Screens => tr("Écrans").into(),
            Tab::Settings => tr("Réglages").into(),
        };
        let mut ui = ui.new_child(UiBuilder::new().id_salt("haut").max_rect(r).layout(Layout::right_to_left(Align::Center)));
        let ui = &mut ui;
        widgets::switch(ui, &mut self.cfg.enabled, "Allumer ou éteindre toutes les LED");
        ui.add_space(4.0);
        ui.add_enabled_ui(self.cfg.enabled, |ui| {
            let mut b = self.cfg.brightness * 100.0;
            let (n, _) = ui.allocate_exact_size(vec2(44.0, 20.0), Sense::hover());
            ui.painter().text(n.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, format!("{b:.0} %"), font(13.5), if self.cfg.enabled { TEXT } else { DIM });
            if widgets::rail(ui, "Luminosité générale", &mut b, 0.0..=100.0, false, 130.0) {
                self.cfg.brightness = b / 100.0;
            }
            let (i, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            ui.painter().text(i.center(), Align2::CENTER_CENTER, icon::LIGHT, icons(15.0), DIM);
        });
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 2.0;
        if widgets::icon_button(ui, icon::REDO, "Rétablir (Ctrl+Y)", !self.redo.is_empty()).clicked() {
            *jump = 1;
        }
        if widgets::icon_button(ui, icon::UNDO, "Annuler (Ctrl+Z)", !self.undo.is_empty()).clicked() {
            *jump = -1;
        }
        ui.add_space(10.0);
        if self.status.is_none() && self.started.elapsed() > Duration::from_secs(3) {
            if widgets::btn(ui, tr("Démarrer le moteur")).clicked() {
                self.start_engine();
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr("Moteur arrêté")).size(13.0).color(WARN));
        } else if let Some(t) = self.notice() {
            ui.label(RichText::new(t).size(13.0).color(WARN));
        }
        if let Some(r) = &self.updates.found {
            ui.add_space(6.0);
            if widgets::btn(ui, tf("Prisme {} est disponible", &[&r.version])).clicked() {
                self.tab = Tab::Settings;
            }
        }
        let left = ui.available_rect_before_wrap();
        // le nom suivant prend la place de l'ancien en fondu
        let k = ease(age(ui.ctx(), Id::unique(("titre", &name))), 0.0, 0.25);
        let mut j = text::LayoutJob::simple_singleline(name, bold(24.0), TEXT);
        j.wrap = text::TextWrapping::truncate_at_width((left.width() - 16.0).max(60.0));
        let g = ui.painter().layout_job(j);
        ui.painter().add(epaint::TextShape::new(pos2(r.left() + 4.0 + 10.0 * (1.0 - k), r.center().y - g.size().y / 2.0), g, TEXT).with_opacity_factor(k));
    }

    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll();
        lang::set(self.cfg.lang);
        if self.lang != self.cfg.lang {
            self.lang = self.cfg.lang;
            self.screens.forget_names();
        }
        let calm = !self.cfg.animations || (self.live && !win::animations());
        let speed = if calm { 0.0 } else { 0.2 };
        if motion(&ctx) != speed {
            ctx.global_style_mut(|s| s.animation_time = speed);
        }
        let (dt, time) = ctx.input(|i| (i.stable_dt.min(0.1), i.time));
        self.light.update(&self.leds, if self.status.is_some() { &self.frame } else { &[] }, dt);
        set_accent(&ctx, self.light.accent());
        if !calm || time < 1.0 {
            self.previews.tick(time);
        }
        self.previews.sweep(ctx.cumulative_pass_nr());
        self.poll_helpers();

        let before = self.cfg.clone();
        let (undo, redo) = if ctx.egui_wants_keyboard_input() {
            (false, false)
        } else {
            ctx.input_mut(|i| {
                let redo = i.consume_key(Modifiers::COMMAND, Key::Y) || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
                (i.consume_key(Modifiers::COMMAND, Key::Z), redo)
            })
        };
        let mut jump = 0i32;
        if undo || redo {
            jump = if undo { -1 } else { 1 };
        }

        if self.tab == Tab::Screens {
            self.poll_screens(&ctx);
        } else {
            self.screens.rest();
        }
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, BG);
        // toute la fenêtre baigne dans la lumière des LED
        set_sky(&ctx, &self.light, full);
        spill(ui.painter(), full.with_max_y(full.top() + full.height() * 0.8), &self.light.below, 0.075);
        let nav = Rect::from_min_size(full.min, vec2(80.0, full.height()));
        self.nav(ui, nav);
        let body = Rect::from_min_max(pos2(nav.right(), full.top()), full.max - vec2(GAP, 0.0));
        let head = Rect::from_min_size(body.min, vec2(body.width(), 56.0));
        self.header(ui, head, &mut jump);
        let body = body.with_min_y(head.bottom());

        // le contenu d'une page arrive en fondu
        let id = Id::unique("contenu");
        // (page, arrivée, page d'avant)
        let shown: Option<(u8, f64, u8)> = ctx.data(|d| d.get_temp(id));
        let since = match shown {
            Some((t, s, from)) if t == self.tab as u8 => (s, from),
            _ => {
                let from = shown.map_or(self.tab as u8, |s| s.0);
                ctx.data_mut(|d| d.insert_temp(id, (self.tab as u8, time, from)));
                (time, from)
            }
        };
        let way = (self.tab as i32 - since.1 as i32).signum() as f32;
        let keep = [since.1, self.tab as u8].iter().all(|t| *t == Tab::Layer as u8 || *t == Tab::Devices as u8);
        let tab = self.tab;
        let since = if motion(&ctx) > 0.0 { (time - since.0) as f32 } else { 9.0 };
        if since < 0.4 {
            ctx.request_repaint();
        }
        let part = |ui: &mut Ui, name: &str, r: Rect, f: &mut dyn FnMut(&mut Ui)| {
            // la scène reste en place entre Éclairage et Appareils ; le reste glisse dans le sens du menu
            let (k, r) = match name {
                "scene" if keep => (1.0, r),
                "scene" => (ease(since, 0.0, 0.25), r),
                _ => {
                    let k = ease(since, if name == "panneau" { 0.04 } else { 0.0 }, 0.3);
                    (k, r.translate(vec2(0.0, 22.0 * way * (1.0 - k))))
                }
            };
            let mut ui = ui.new_child(UiBuilder::new().id_salt((name, tab as u8)).max_rect(r).layout(Layout::top_down(Align::LEFT)));
            ui.set_clip_rect(r.expand(4.0).intersect(full));
            ui.multiply_opacity(k);
            f(&mut ui);
        };
        if tab == Tab::Settings {
            let r = body.with_max_x(body.left() + body.width().min(1240.0));
            part(ui, "page", r, &mut |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.settings(ui));
            });
        } else {
            let side = body.with_min_x(body.right() - 340.0);
            let main = body.with_max_x(side.left() - GAP);
            let help = if self.solo.is_some() { "Clic gauche : peindre. Clic droit : effacer. Glisse pour en faire plusieurs d'un coup." } else { "Glisse un appareil pour le placer comme chez toi. Le point en bas à droite change sa taille." };
            // la page « Appareils » donne toute la place à la scène
            let h = match tab {
                Tab::Devices => body.height() - GAP - 8.0 - ui.painter().layout(tr(help).into(), theme::font(13.0), DIM, main.width()).size().y,
                _ => (main.width() * 0.6).min(body.height() * if tab == Tab::Screens { 0.58 } else { 0.62 }),
            };
            // la hauteur change en douceur d'une page à l'autre, sans traîner quand on agrandit la fenêtre
            let h = body.height() * glide(&ctx, Id::unique("hauteur"), h / body.height() * 1000.0) / 1000.0;
            let stage = Rect::from_min_size(main.min, vec2(main.width(), h));
            // la lumière des LED déborde de la scène sur la fenêtre
            let under = Rect::from_min_size(stage.left_bottom() - vec2(0.0, 20.0), vec2(stage.width(), 170.0));
            spill(ui.painter(), under, &self.light.below, 0.15);
            ui.painter().rect_filled(stage, ROUND + 2, STAGE);
            part(ui, "scene", stage, &mut |ui| if tab == Tab::Screens { self.screen_stage(ui, h) } else { self.stage(ui, h) });
            ui.painter().rect_stroke(stage, ROUND + 2, Stroke::new(1.0, Color32::from_white_alpha(14)), StrokeKind::Inside);
            let rest = main.with_min_y(stage.bottom() + GAP);
            self.spots = welcome::Spots { head: head.with_min_x(head.right() - 330.0), stage, below: rest.with_max_y(rest.bottom() - 4.0), side: side.with_max_y(side.bottom() - 4.0) };
            part(ui, "dessous", rest, &mut |ui| match tab {
                Tab::Layer => self.profiles(ui),
                Tab::Screens => self.screen_shelf(ui),
                _ => widgets::hint(ui, help),
            });
            part(ui, "panneau", side, &mut |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match tab {
                    Tab::Layer => self.inspector(ui),
                    Tab::Devices => self.devices(ui),
                    _ => self.screen_panel(ui),
                });
            });
        }
        self.gallery(&ctx);
        self.import_window(&ctx);
        self.others_window(&ctx);
        self.report_window(&ctx);
        self.welcome(&ctx, full);
        // l'appui en cours reste connu jusqu'à l'image où il est relâché
        let (press, released) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.any_released()));
        if press.is_some() || !released {
            self.press = press;
        }
        if self.cfg != before {
            self.commit(before);
        }
        match jump {
            -1 => self.undo(),
            1 => self.redo(),
            _ => {}
        }
        self.toast(&ctx);

        let (focus, mini) = ctx.input(|i| (i.focused, i.viewport().minimized == Some(true)));
        ctx.request_repaint_after(Duration::from_millis(if mini { 1000 } else if focus { 33 } else { 100 }));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        Rgba::from(BG).to_array()
    }
}

/// Tient sur un portable de 1080 lignes agrandi à 175 %.
const SMALLEST: [f32; 2] = [900.0, 520.0];

fn main() {
    let Some(_one) = ipc::single_instance(ipc::UI_MUTEX) else {
        return win::focus_ui();
    };
    let (Ok(ipc), Ok(board)) = (Ipc::open(), Board::named(&ipc::space())) else { return };
    prisme::report::watch("prisme-ui");
    prisme::update::tidy();
    lang::set(Lang::Auto);
    let opt = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title("Prisme").with_inner_size([1280.0, 820.0]).with_min_inner_size(SMALLEST).with_icon(logo()),
        ..Default::default()
    };
    let r = eframe::run_native("Prisme", opt, Box::new(|cc| {
        theme::install(&cc.egui_ctx);
        win::tint_title_bar([BG.r(), BG.g(), BG.b()]);
        Ok(Box::new(App::new(ipc, board, true)))
    }));
    if let Err(e) = r {
        // sans ce message, un clic sur Prisme semblerait ne rien faire
        win::alert(&format!("{}\n\n{e}", tr("La fenêtre de Prisme ne peut pas s'ouvrir : la carte graphique ne répond pas. Installe ou mets à jour son pilote. L'éclairage, lui, continue.")));
    }
}

fn logo() -> IconData {
    let n = 64u32;
    let rgba = (0..n * n)
        .flat_map(|i| {
            let (dx, dy) = ((i % n) as f32 - 31.5, (i / n) as f32 - 31.5);
            let a = (9.0 - (dx.hypot(dy) - 21.0).abs()).clamp(0.0, 1.0);
            let c = expr::hsv(dy.atan2(dx) / std::f32::consts::TAU, 0.85, 1.0);
            [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (a * 255.0) as u8]
        })
        .collect();
    IconData { rgba, width: n, height: n }
}
