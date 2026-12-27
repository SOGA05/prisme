//! Onglet « Écrans » : aperçu fidèle, éléments à glisser et réglages de chaque écran du PC.
use crate::preview::picture;
use crate::theme::*;
use crate::widgets::*;
use crate::{App, Tab};
use eframe::egui::*;
use prisme::inputs::Sensors;
use prisme::ipc::Board;
use prisme::lang::{self, msg, tf, tr};
use prisme::screens::canvas::{bounds, light_grid, Canvas, Painter as Brush};
use prisme::screens::media::{self, Media};
use prisme::screens::{Link, Widget, *};
use prisme::win;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Grand côté de l'aperçu, en pixels.
const DETAIL: f32 = 960.0;

pub struct View {
    pub board: Board,
    pub found: Vec<Found>,
    looked: Option<Instant>,
    pub states: States,
    read: Option<Instant>,
    pub id: String,
    pub item: usize,
    drag: Option<(usize, bool)>,
    /// Où l'aperçu est dessiné.
    pub at: Rect,
    brush: Brush,
    canvas: Canvas,
    tex: Option<TextureHandle>,
    media: Option<Media>,
    broken: Option<(String, String)>,
    drawn: Option<(Screen, Live, String)>,
    pub live: Live,
    sensors: Sensors,
    sampled: Option<Instant>,
    /// Vignettes et noms des médias rangés sur l'écran.
    thumbs: HashMap<String, (Option<TextureHandle>, String)>,
    minis: HashMap<usize, (TextureHandle, Screen, Live)>,
}
impl View {
    pub fn new(board: Board) -> View {
        View {
            board, found: vec![], looked: None, states: States::new(), read: None, id: String::new(), item: 0, drag: None, at: Rect::ZERO,
            brush: Brush::default(), canvas: Canvas::default(), tex: None, media: None, broken: None, drawn: None, live: Live::default(),
            sensors: Sensors::default(), sampled: None, thumbs: HashMap::new(), minis: HashMap::new(),
        }
    }
    /// Les noms des médias dépendent de la langue.
    pub fn forget_names(&mut self) {
        self.thumbs.clear();
    }
    /// Rien ne tourne quand l'onglet est fermé : ni décodage, ni mesure.
    pub fn rest(&mut self) {
        (self.media, self.broken, self.drawn, self.looked) = (None, None, None, None);
        self.minis.clear();
    }
    fn state(&self) -> Option<&State> {
        self.states.get(&self.id)
    }
}

fn is_panel(f: &Found) -> bool {
    f.link == Link::Tryx
}
/// Écran du clavier : il garde les images dans sa mémoire et a sa propre horloge.
fn is_keyboard(f: &Found) -> bool {
    f.link == Link::Al80
}
/// Réglages d'un écran jamais touché.
fn first(f: &Found) -> Screen {
    if is_keyboard(f) { keyboard::first(&f.name) } else { Screen { name: f.name.clone(), ..Default::default() } }
}
/// Nom d'un fichier, sans son dossier.
fn file_name(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or(p).to_string()
}
fn stem(name: &str) -> &str {
    name.split(".h264").next().unwrap_or(name)
}
/// « 2026-12-25_23-01-20-048.png » → « Image du 25/12 à 23:01 »
fn dated(name: &str) -> String {
    let s = stem(name);
    let what = match s.rsplit('.').next() {
        Some("png") => "Image",
        Some("gif") => "GIF",
        _ => "Vidéo",
    };
    match (s.get(5..7), s.get(8..10), s.get(11..13), s.get(14..16)) {
        (Some(m), Some(d), Some(h), Some(n)) if [m, d, h, n].iter().all(|x| x.bytes().all(|b| b.is_ascii_digit())) => tf("{} du {}/{} à {}:{}", &[tr(what), d, m, h, n]),
        _ => s.to_string(),
    }
}
fn texture(ctx: &Context, name: &str, c: &Canvas) -> TextureHandle {
    ctx.load_texture(name, ColorImage::from_rgb([c.w as usize, c.h as usize], &c.px), TextureOptions::LINEAR)
}
fn image(p: &Painter, t: &TextureHandle, r: Rect, round: u8) {
    picture(p, t.id(), r, round, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
}

impl App {
    fn current(&self) -> Option<Found> {
        self.screens.found.iter().find(|f| f.id == self.screens.id).cloned()
    }
    fn screen_cfg(&self, f: &Found) -> Screen {
        self.cfg.screens.get(&f.id).cloned().unwrap_or_else(|| first(f))
    }
    fn keep(&mut self, f: &Found, mut s: Screen) {
        s.name.clone_from(&f.name);
        // un écran jamais touché n'encombre pas la configuration
        if self.cfg.screens.get(&f.id).map_or(s != first(f), |old| *old != s) {
            self.cfg.screens.insert(f.id.clone(), s);
        }
    }
    pub fn poll_screens(&mut self, ctx: &Context) {
        let v = &mut self.screens;
        if self.live && v.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            (v.found, v.looked) = (detect(), Some(Instant::now()));
        }
        // les écrans utilisables d'abord, le watercooling en tête
        v.found.sort_by_key(|f| (!f.supported, !is_panel(f)));
        if !v.found.iter().any(|f| f.id == v.id) {
            v.id = v.found.first().map(|f| f.id.clone()).unwrap_or_default();
            v.item = 0;
        }
        if v.read.is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
            v.read = Some(Instant::now());
            v.states = v.board.get().unwrap_or_default();
        }
        if self.live && v.sampled.is_none_or(|t| t.elapsed() > Duration::from_millis(990)) {
            v.sampled = Some(Instant::now());
            v.live.sample(&mut v.sensors, true);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()));
        if let (Some(p), Some(f)) = (dropped, self.current()) {
            self.take_file(&f, p.to_string_lossy().into_owned());
        }
    }
    fn take_file(&mut self, f: &Found, path: String) {
        if media::kind(&path).is_none() {
            self.say(tr("Prisme lit les images, les GIF et les vidéos, pas ce type de fichier.").into(), false);
            return;
        }
        let mut s = self.screen_cfg(f);
        (s.media, s.back, s.picture) = (path, Back::Media, true);
        s.panel.stored.clear();
        self.step = true;
        self.keep(f, s);
    }

    // ------------------------------------------------------------ Aperçu

    pub fn screen_stage(&mut self, ui: &mut Ui, height: f32) {
        let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
        let p = ui.painter().with_clip_rect(full);
        let Some(f) = self.current() else {
            let c = full.center();
            p.text(c - vec2(0.0, 26.0), Align2::CENTER_CENTER, tr("Aucun écran à configurer"), bold(20.0), TEXT);
            p.text(c + vec2(0.0, 4.0), Align2::CENTER_CENTER, tr("Branche un watercooling à écran, un petit écran USB ou un clavier à écran."), font(14.0), DIM);
            p.text(c + vec2(0.0, 26.0), Align2::CENTER_CENTER, tr("Il apparaît ici tout seul."), font(14.0), DIM);
            return;
        };
        let mut s = self.screen_cfg(&f);
        let real = self.screens.state().map(|x| x.size).filter(|x| x.0 > 0).unwrap_or(match s.rotation % 180 {
            90 => (f.size.1, f.size.0),
            _ => f.size,
        });
        let (rw, rh) = (real.0 as f32, real.1 as f32);
        let many = self.screens.found.len() > 1;
        let area = full.shrink2(vec2(44.0, 34.0)).with_min_y(full.top() + if many { 58.0 } else { 34.0 });
        let k = (area.width() / rw).min(area.height() / rh);
        let r = Rect::from_center_size(area.center(), vec2(rw, rh) * k);
        self.screens.at = r;
        let d = (DETAIL / rw.max(rh)).min(1.0);
        let (w, h) = (((rw * d) as u32).max(1), ((rh * d) as u32).max(1));
        self.render(ui.ctx(), &f, &s, w, h);

        // l'écran, posé dans son cadre, éclaire la scène autour de lui
        let c = &self.screens.canvas;
        let glow = |x: usize, y: usize| {
            let i = ((y * (c.h as usize - 1) / 3) * c.w as usize + x * (c.w as usize - 1) / 3) * 3;
            [c.px[i], c.px[i + 1], c.px[i + 2]].map(|v| v as f32 / 255.0)
        };
        let sum: [f32; 3] = (0..16).map(|i| glow(i % 4, i / 4)).fold([0.0; 3], |a, b| std::array::from_fn(|k| a[k] + b[k] / 16.0));
        for i in 0..5 {
            let e = 10.0 + i as f32 * 14.0;
            p.rect_filled(r.expand(e), 14.0 + e, add(sum, 0.045));
        }
        p.rect(r.expand(9.0), 13.0, PLATE, Stroke::new(1.0, Color32::from_gray(48)), StrokeKind::Inside);
        if let Some(t) = &self.screens.tex {
            image(&p, t, r, 5);
        }
        if many {
            let all: Vec<(String, String)> = self.screens.found.iter().map(|f| (f.id.clone(), f.name.clone())).collect();
            let mut x = full.left() + 16.0;
            // noms raccourcis seulement s'ils ne tiennent pas
            let each = (full.width() - 26.0) / all.len() as f32 - 30.0;
            let total: f32 = all.iter().map(|a| p.layout_no_wrap(a.1.clone(), bold(13.5), TEXT).size().x + 30.0).sum();
            for (id, name) in all {
                let g = one_line(&p, &name, bold(13.5), TEXT, if total > full.width() - 26.0 { each } else { f32::INFINITY });
                let b = Rect::from_min_size(pos2(x, full.top() + 12.0), vec2(g.size().x + 24.0, 28.0));
                x = b.right() + 6.0;
                let q = ui.interact(b, Id::unique(("ecran", &id)), Sense::click());
                let on = id == self.screens.id;
                q.widget_info(|| WidgetInfo::selected(accesskit::Role::Tab, true, on, &name));
                let t = anim(ui.ctx(), q.id, on || q.hovered());
                p.rect_filled(b, 7.0, PLATE.lerp_to_gamma(HOVER, t));
                p.galley(b.center() - g.size() / 2.0, g, TEXT);
                if q.clicked() {
                    (self.screens.id, self.screens.item, self.screens.drawn) = (id, 0, None);
                }
            }
        }
        if !f.supported || is_panel(&f) || (is_keyboard(&f) && !s.picture) {
            return;
        }
        self.edit_items(ui, &p, &resp, r, (w, h), &mut s);
        self.keep(&f, s);
    }

    /// Redessine l'aperçu si quelque chose a changé, avec le code qui dessine le vrai écran.
    fn render(&mut self, ctx: &Context, f: &Found, s: &Screen, w: u32, h: u32) {
        let moving = matches!(media::kind(&s.media), Some(media::Kind::Gif | media::Kind::Video)) && s.back == Back::Media;
        let own = is_keyboard(f).then(|| keyboard::drawn(s, moving));
        let s = own.as_ref().unwrap_or(s);
        let lights = if s.back == Back::Lights { light_grid(&self.leds, &self.frame) } else { vec![] };
        let playing = self.screens.state().map(|x| x.playing.clone()).unwrap_or_default();
        let stored = if s.panel.stored.is_empty() { playing } else { s.panel.stored.clone() };
        let v = &mut self.screens;
        let now = Instant::now();
        let mut fresh = (v.canvas.w, v.canvas.h) != (w, h);
        v.canvas.resize(w, h);
        if (is_panel(f) || s.back == Back::Media) && !s.media.is_empty() {
            if !v.media.as_ref().is_some_and(|m| m.is(&s.media, w, h, s.fill)) && v.broken.as_ref().is_none_or(|b| b.0 != s.media) {
                v.media = None;
                match Media::open(&s.media, w, h, s.fill) {
                    Ok(m) => (v.media, v.broken) = (Some(m), None),
                    Err(e) => v.broken = Some((s.media.clone(), e)),
                }
                fresh = true;
            }
            match v.media.as_mut().map(|m| m.advance(now)) {
                Some(Ok(new)) => fresh |= new,
                Some(Err(e)) => (v.media, v.broken, fresh) = (None, Some((s.media.clone(), e)), true),
                None => {}
            }
        } else {
            (v.media, v.broken) = (None, None);
        }
        let key = (s.clone(), v.live.clone(), stored.clone());
        if !fresh && lights.is_empty() && v.drawn.as_ref() == Some(&key) {
            return;
        }
        if is_panel(f) {
            v.canvas.px.fill(0);
            if s.panel.power != Some(false) {
                if let Some(m) = &v.media {
                    v.canvas.px.copy_from_slice(&m.canvas.px);
                } else if self.live && s.media.is_empty() {
                    if let Some(p) = thumb_path(&stored, "") {
                        if let Ok(m) = Media::open(&p.to_string_lossy(), w, h, true) {
                            v.canvas.px.copy_from_slice(&m.canvas.px);
                        }
                    }
                }
                v.brush.panel(&mut v.canvas, &s.panel.infos, s.color, &v.live);
            }
        } else {
            v.brush.draw(&mut v.canvas, s, &v.live, v.media.as_ref().map(|m| &m.canvas), &lights);
        }
        match &mut v.tex {
            Some(t) => t.set(ColorImage::from_rgb([w as usize, h as usize], &v.canvas.px), TextureOptions::LINEAR),
            None => v.tex = Some(texture(ctx, "ecran", &v.canvas)),
        }
        v.drawn = Some(key);
    }

    /// Éléments à déplacer et à agrandir directement sur l'aperçu.
    fn edit_items(&mut self, ui: &Ui, p: &Painter, resp: &Response, r: Rect, (w, h): (u32, u32), s: &mut Screen) {
        let ctx = ui.ctx();
        let live = self.screens.live.clone();
        let k = r.width() / w as f32;
        let frame = |i: &Widget| {
            let b = bounds(i, w, h, live.read(i).0.chars().count());
            Rect::from_min_max(r.min + vec2(b[0], b[1]) * k, r.min + vec2(b[2], b[3]) * k)
        };
        let item = self.screens.item;
        let hit = |s: &Screen, q: Pos2| {
            // la poignée de l'élément choisi passe avant ses voisins
            if let Some(i) = s.widgets.get(item) {
                if frame(i).max.distance(q) < 12.0 {
                    return Some((item, true));
                }
            }
            s.widgets.iter().enumerate().rev().find(|(_, i)| frame(i).expand(4.0).contains(q)).map(|(n, _)| (n, false))
        };
        if resp.drag_started() {
            self.screens.drag = ctx.input(|i| i.pointer.press_origin()).and_then(|q| hit(s, q));
            if let Some((n, _)) = self.screens.drag {
                self.screens.item = n;
                self.step = true;
            }
        }
        if resp.clicked() {
            if let Some((n, _)) = resp.interact_pointer_pos().and_then(|q| hit(s, q)) {
                self.screens.item = n;
            }
        }
        let mut guide = [false; 2];
        if let (true, Some((n, size)), Some(q)) = (resp.dragged(), self.screens.drag, resp.interact_pointer_pos()) {
            if let Some(i) = s.widgets.get_mut(n) {
                if size {
                    let c = r.min + vec2(i.x * r.width(), i.y * r.height());
                    // la poignée suit la souris, quelle que soit la forme du cadre
                    let half = frame(i).max - c;
                    let grow = ((q.x - c.x) / half.x.max(1.0)).max((q.y - c.y) / half.y.max(1.0));
                    i.size = (i.size * grow.clamp(0.5, 2.0)).clamp(0.04, 1.0);
                } else {
                    let d = resp.drag_delta() / r.size();
                    let id = Id::unique("ecran-libre");
                    let (mut fx, mut fy): (f32, f32) = ctx.data(|d| d.get_temp(id)).filter(|_| !resp.drag_started()).unwrap_or((i.x, i.y));
                    (fx, fy) = ((fx + d.x).clamp(0.0, 1.0), (fy + d.y).clamp(0.0, 1.0));
                    ctx.data_mut(|d| d.insert_temp(id, (fx, fy)));
                    // aimanté au milieu
                    let snap = |v: f32, len: f32| if (v - 0.5).abs() * len < 7.0 { (0.5, true) } else { (v, false) };
                    ((i.x, guide[0]), (i.y, guide[1])) = (snap(fx, r.width()), snap(fy, r.height()));
                }
            }
        }
        if resp.drag_stopped() {
            self.screens.drag = None;
        }
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Delete)) && item < s.widgets.len() && self.tab == Tab::Screens {
            s.widgets.remove(item);
            self.screens.item = item.saturating_sub(1);
            self.say(tr("Élément supprimé").into(), true);
        }
        let over = self.screens.drag.or_else(|| resp.hover_pos().and_then(|q| hit(s, q)));
        if let Some((_, size)) = over {
            ctx.set_cursor_icon(if size { CursorIcon::ResizeNwSe } else if self.screens.drag.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        let line = Stroke::new(1.0, accent(ctx));
        if guide[0] {
            p.line_segment([r.center_top(), r.center_bottom()], line);
        }
        if guide[1] {
            p.line_segment([r.left_center(), r.right_center()], line);
        }
        // les repères ne s'affichent que si la souris est sur la scène : l'aperçu reste lisible
        let near = anim(ctx, Id::unique("ecran-reperes"), resp.hovered() || resp.dragged());
        for (n, i) in s.widgets.iter().enumerate() {
            let on = n == self.screens.item;
            let t = anim(ctx, Id::unique(("element", n)), on || over.is_some_and(|o| o.0 == n)) * near;
            if t > 0.0 {
                let b = frame(i);
                p.rect_stroke(b, 5.0, Stroke::new(3.0, Color32::from_black_alpha((90.0 * t) as u8)), StrokeKind::Outside);
                p.rect_stroke(b, 5.0, Stroke::new(1.25, Color32::WHITE.gamma_multiply(t)), StrokeKind::Outside);
                if on {
                    p.circle(b.max, 5.0, Color32::WHITE.gamma_multiply(t), Stroke::new(2.0, STAGE.gamma_multiply(t)));
                }
            }
        }
    }

    // ------------------------------------------------------------ Sous l'aperçu

    pub fn screen_shelf(&mut self, ui: &mut Ui) {
        let Some(f) = self.current().filter(|f| f.supported) else { return };
        let mut s = self.screen_cfg(&f);
        if is_panel(&f) {
            self.stored(ui, &f, &mut s);
        } else if !is_keyboard(&f) || s.picture {
            title(ui, "Mises en page");
            ScrollArea::vertical().id_salt("mises en page").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                let real = self.screens.at.size();
                let k = (180.0 / real.x.max(1.0)).min(84.0 / real.y.max(1.0));
                let (w, h) = ((real.x * k).max(40.0), (real.y * k).max(30.0));
                for (n, (name, widgets)) in (if is_keyboard(&f) { keyboard::layouts() } else { layouts() }).into_iter().enumerate() {
                    let on = s.widgets == widgets;
                    let v = &mut self.screens;
                    // le vrai fond, sauf s'il bouge : les vignettes restent gratuites
                    let back = if matches!(s.back, Back::Media | Back::Lights) { Back::Gradient } else { s.back };
                    let want = Screen { widgets: widgets.clone(), back, palette: s.palette.clone(), angle: s.angle, brightness: 1.0, ..Default::default() };
                    if v.minis.get(&n).is_none_or(|m| m.1 != want || m.2 != v.live) {
                        let mut c = Canvas::new((w * 1.5) as u32, (h * 1.5) as u32);
                        v.brush.draw(&mut c, &want, &v.live, None, &[]);
                        v.minis.insert(n, (texture(ui.ctx(), name, &c), want, v.live.clone()));
                    }
                    if tile(ui, vec2(w.max(84.0), h), Some(&v.minis[&n].0), tr(name), "", on).clicked() {
                        (s.widgets, v.item) = (widgets, 0);
                        self.step = true;
                    }
                }
            });
            ui.add_space(4.0);
            hint(ui, "Glisse un élément sur l'aperçu pour le déplacer ; tire son coin pour l'agrandir. Tu peux aussi déposer une image ou une vidéo dans la fenêtre.");
            });
        }
        self.keep(&f, s);
    }

    /// Médias rangés dans la mémoire de l'écran.
    fn stored(&mut self, ui: &mut Ui, f: &Found, s: &mut Screen) {
        title(ui, "Dans la mémoire de l'écran");
        let (list, playing) = self.screens.state().map(|x| (x.stored.clone(), x.playing.clone())).unwrap_or_default();
        if list.is_empty() {
            hint(ui, if s.on { "La liste apparaît dès que l'écran est connecté." } else { "Active cet écran pour voir ses images et ses vidéos, et en choisir une d'un clic." });
            return;
        }
        ScrollArea::vertical().id_salt("medias").auto_shrink([false, false]).show(ui, |ui| {
            let cols = ((ui.available_width() + 10.0) / 160.0).floor().max(1.0);
            let w = ((ui.available_width() - 10.0 * (cols - 1.0)) / cols).floor() - 0.5;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                // les plus récents d'abord ; les demi-largeurs servent à un mode que Prisme n'utilise pas
                for m in list.iter().rev().filter(|m| m.name.ends_with("2240x1080")) {
                    let live = self.live;
                    let (tex, name) = self.screens.thumbs.entry(m.name.clone()).or_insert_with(|| {
                        let t = thumb_path(&m.name, "").filter(|_| live).and_then(|p| Media::open(&p.to_string_lossy(), 336, 162, true).ok());
                        let n = thumb_path(&m.name, ".txt").filter(|_| live).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| t.lines().next().map(|l| l.trim().to_string()));
                        (t.map(|t| texture(ui.ctx(), &m.name, &t.canvas)), n.filter(|n| !n.is_empty()).unwrap_or_else(|| dated(&m.name)))
                    });
                    let on = s.media.is_empty() && if s.panel.stored.is_empty() { playing == m.name } else { s.panel.stored == m.name };
                    let size = tf("{} Mo", &[&lang::num(format!("{:.1}", m.size as f32 / 1e6))]);
                    if tile(ui, vec2(w, (w * 0.482).round()), tex.as_ref(), name, if m.preset { tr("fourni") } else { &size }, on).clicked() {
                        s.media.clear();
                        s.panel.stored.clone_from(&m.name);
                        self.step = true;
                    }
                }
            });
        });
        self.keep(f, s.clone());
    }

    // ------------------------------------------------------------ Réglages

    pub fn screen_panel(&mut self, ui: &mut Ui) {
        let Some(f) = self.current() else {
            group(ui, "Écrans pris en charge", |ui| {
            for t in [
                "Watercooling TRYX PANORAMA",
                "Watercooling Thermalright, Lian Li et Corsair à écran",
                "Ventilateurs Lian Li à écran",
                "Petits écrans USB Turing, UsbMonitor et XuanFang",
                "Clavier YUNZII AL80, branché en USB",
            ] {
                ui.label(RichText::new(tr(t)).size(13.5));
            }
            ui.add_space(4.0);
            hint(ui, "Prisme regarde seulement la liste des appareils de Windows. Rien n'est envoyé à un écran tant que tu ne l'actives pas.");
            });
            return;
        };
        let mut s = self.screen_cfg(&f);
        card(ui, |ui| {
            ui.label(RichText::new(msg(&f.name)).font(bold(17.0)));
            hint(ui, &format!("{}, {} × {}", tr(f.what), f.size.0, f.size.1));
            if f.supported {
                toggle_with(ui, &mut s.on, "Piloter cet écran", bold(14.5));
                self.screen_state(ui, &f, &s);
            } else {
                ui.label(RichText::new(tr("Prisme reconnaît ce modèle mais ne le pilote pas encore : il faudrait écrire dans la mémoire de l'écran à chaque image, ce qui l'userait.")).color(WARN));
            }
        });
        if !f.supported {
            return;
        }
        if is_panel(&f) { self.panel_settings(ui, &f, &mut s) } else { self.canvas_settings(ui, &f, &mut s) }
        self.keep(&f, s);
    }

    fn screen_state(&self, ui: &mut Ui, f: &Found, s: &Screen) {
        if !s.on {
            let t = match f.link {
                Link::Al80 => "À l'essai : personne ne l'a encore essayé avec Prisme. Ferme d'abord VIA et la page du site YUNZII.",
                _ if !f.tested => "Modèle à l'essai : son pilote vient de projets libres, mais personne ne l'a encore essayé avec Prisme. Ferme d'abord le logiciel de la marque.",
                _ => "Ferme d'abord le logiciel de la marque : un seul programme peut parler à l'écran.",
            };
            hint(ui, t);
            return;
        }
        let (t, c, progress) = match self.screens.state() {
            Some(x) => (x.text.clone(), match x.phase { Phase::On => Color32::from_rgb(0x5f, 0xd0, 0x8a), Phase::Problem => WARN, _ => DIM }, x.progress),
            None if self.status.is_none() => ("Le moteur est arrêté.".into(), WARN, None),
            None => ("Démarrage…".into(), DIM, None),
        };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
            ui.painter().circle_filled(r.center() + vec2(0.0, 1.5), 3.5, c);
            ui.add(Label::new(RichText::new(msg(&t)).size(13.0).color(if c == WARN { WARN } else { TEXT })).wrap());
        });
        if let Some(v) = progress {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(r, 3.0, LINE);
            let w = glide(ui.ctx(), Id::unique("envoi"), v * r.width());
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, 6.0)), 3.0, accent(ui.ctx()));
        }
    }

    fn choose_media(&mut self, ui: &mut Ui, f: &Found, s: &mut Screen) {
        if ui.button(tr(if s.media.is_empty() { "Choisir une image ou une vidéo" } else { "Changer de fichier" })).clicked() && self.live {
            if let Some(p) = win::pick_file(tr("Images, GIF et vidéos"), media::PICTURES.iter().chain(&["gif"]).chain(media::VIDEOS)) {
                self.take_file(f, p);
                *s = self.screen_cfg(f);
            }
        }
        if !s.media.is_empty() {
            ui.add(Label::new(RichText::new(file_name(&s.media)).size(13.0)).truncate()).on_hover_text(&s.media);
            row(ui, "Cadrage", |ui| tabs(ui, "cadrage", &mut s.fill, &[(true, "Remplir"), (false, "Tout voir")], FIELD_W));
        }
        if let Some((_, e)) = &self.screens.broken {
            ui.label(RichText::new(msg(e)).size(13.0).color(WARN));
        }
    }

    fn panel_settings(&mut self, ui: &mut Ui, f: &Found, s: &mut Screen) {
        group(ui, "Image affichée", |ui| {
        self.choose_media(ui, f, s);
        hint(ui, "Prisme convertit le fichier puis le range dans l'écran, sans rien y effacer.");
        });
        group(ui, "Écran", |ui| {
        let now = self.screens.state().cloned().unwrap_or_default();
        let mut on = s.panel.power.or(now.power).unwrap_or(true);
        if toggle(ui, &mut on, "Allumé").changed() {
            s.panel.power = Some(on);
        }
        let mut l = s.panel.light.or(now.light).unwrap_or(100);
        if slider(ui, "Luminosité", &mut l, 0..=100, false, |d| d.suffix(" %")) {
            s.panel.light = Some(l);
        }
        });
        group(ui, "Infos par-dessus l'image", |ui| {
        for i in PANEL_INFOS {
            let mut on = s.panel.infos.contains(i);
            let free = on || s.panel.infos.len() < PANEL_MAX;
            ui.add_enabled_ui(free, |ui| {
                if toggle(ui, &mut on, i.label()).changed() {
                    s.panel.infos.retain(|x| x != i);
                    if on {
                        s.panel.infos.push(*i);
                    }
                }
            });
        }
        if !s.panel.infos.is_empty() {
            row(ui, "Couleur", |ui| ui.color_edit_button_srgb(&mut s.color));
        }
        hint(ui, "Trois infos au maximum : c'est la limite de l'écran.");
        });
    }

    fn canvas_settings(&mut self, ui: &mut Ui, f: &Found, s: &mut Screen) {
        let keys = is_keyboard(f);
        if keys {
            group(ui, "Affichage", |ui| {
            tabs(ui, "affichage", &mut s.picture, &[(false, "Horloge"), (true, "Mon image")], ui.available_width());
            hint(ui, if s.picture {
                "Prisme range l'image dans la mémoire de l'écran, qui s'use un peu à chaque envoi. Les mesures sont donc actualisées toutes les 5 minutes au plus."
            } else {
                "Le clavier dessine lui-même son horloge. Prisme la met à l'heure, sans rien écrire dans sa mémoire d'images."
            });
            });
            if !s.picture {
                return;
            }
        }
        group(ui, "Fond", |ui| {
        let backs: Vec<Back> = Back::ALL.iter().copied().filter(|b| !keys || *b != Back::Lights).collect();
        row(ui, "Type", |ui| combo(ui, "Type de fond", &mut s.back, &backs, Back::label));
        match s.back {
            Back::Color => {
                row(ui, "Couleur", |ui| ui.color_edit_button_srgb(&mut s.palette[0].color));
            }
            Back::Gradient => {
                palette_editor(ui, &mut s.palette, &mut self.stop);
                slide(ui, "Angle", &mut s.angle, -180.0..=180.0, 1.0, "°");
            }
            Back::Lights => hint(ui, "L'écran prolonge en direct les couleurs de ton clavier et de ton boîtier."),
            Back::Media => self.choose_media(ui, f, s),
        }
        if keys && s.back == Back::Media {
            hint(ui, "Un GIF ou une vidéo est limité à ses 6 premières secondes, sans mesures par-dessus. L'envoi prend plus d'une minute, puis l'animation joue toute seule.");
        } else if matches!(s.back, Back::Lights | Back::Media) {
            slider(ui, "Images par seconde", &mut s.fps, 1..=30, false, |d| d);
        }
        });
        card(ui, |ui| {
        line(ui, |ui| {
            ui.label(RichText::new(tr("Éléments")).font(bold(15.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(tr("Ajouter"), |ui| {
                    // l'heure serait toujours en retard sur l'écran du clavier, qui a son horloge
                    for i in Info::ALL.iter().filter(|i| !keys || **i != Info::Time) {
                        if ui.button(i.label()).clicked() && s.widgets.len() < MAX_WIDGETS {
                            let look = if i.is_level() { Look::Ring } else { Look::Text };
                            let text = if *i == Info::Text { tr("Mon PC").into() } else { String::new() };
                            s.widgets.push(Widget { info: *i, look, text, size: if i.is_level() { 0.4 } else { 0.2 }, ..Default::default() });
                            self.screens.item = s.widgets.len() - 1;
                            self.step = true;
                            ui.close();
                        }
                    }
                });
            });
        });
        let mut del = None;
        for (n, i) in s.widgets.iter().enumerate() {
            let on = n == self.screens.item;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
            let name = if i.info == Info::Text && !i.text.is_empty() { &i.text } else { i.info.label() };
            resp.widget_info(|| WidgetInfo::selected(accesskit::Role::ListBoxOption, true, on, tf("Élément {}", &[name])));
            let t = anim(ui.ctx(), resp.id, on || resp.hovered());
            ui.painter().rect_filled(r, 6.0, HOVER.gamma_multiply(t));
            ui.painter().circle_filled(r.left_center() + vec2(14.0, 0.0), 5.0, c32(i.color));
            ui.painter().with_clip_rect(r.with_max_x(r.right() - 34.0)).text(r.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, name, font(14.0), TEXT);
            let mut cu = ui.new_child(UiBuilder::new().id_salt(("element", n)).max_rect(r).layout(Layout::right_to_left(Align::Center)));
            if icon_button(&mut cu, icon::DELETE, "Supprimer cet élément", true).clicked() {
                del = Some(n);
            } else if resp.clicked() {
                self.screens.item = n;
            }
        }
        if let Some(n) = del {
            s.widgets.remove(n);
            self.screens.item = self.screens.item.min(s.widgets.len().saturating_sub(1));
            self.say(tr("Élément supprimé").into(), true);
        }
        if let Some(i) = s.widgets.get_mut(self.screens.item) {
            ui.add_space(4.0);
            if i.info == Info::Text {
                row(ui, "Texte", |ui| named(&ui.add(TextEdit::singleline(&mut i.text).desired_width(FIELD_W).char_limit(60)), accesskit::Role::TextInput, "Texte"));
            }
            if i.info.is_level() {
                row(ui, "Forme", |ui| tabs(ui, "forme", &mut i.look, &[(Look::Text, "Texte"), (Look::Ring, "Anneau"), (Look::Bar, "Barre")], FIELD_W));
                toggle(ui, &mut i.label, "Afficher le nom");
            }
            slide(ui, "Taille", &mut i.size, 4.0..=100.0, 100.0, " %");
            row(ui, "Couleur", |ui| ui.color_edit_button_srgb(&mut i.color));
        } else if s.widgets.is_empty() {
            hint(ui, "Ajoute l'heure, une mesure ou ton propre texte.");
        }
        if self.screens.live.temp.is_none() && s.needs_gpu() && self.live {
            hint(ui, "La carte graphique n'est mesurée que sur les modèles NVIDIA.");
        }
        });
        group(ui, "Écran", |ui| {
        pct(ui, "Luminosité", &mut s.brightness);
        if !keys {
            row(ui, "Sens", |ui| tabs(ui, "sens", &mut s.rotation, &[(0, "0°"), (90, "90°"), (180, "180°"), (270, "270°")], FIELD_W));
        }
        if !keys {
            toggle(ui, &mut s.follow, "S'éteint avec les lumières");
        }
        });
    }
}

/// Vignette cliquable, avec son nom dessous.
fn tile(ui: &mut Ui, size: Vec2, tex: Option<&TextureHandle>, name: &str, note: &str, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(size + vec2(0.0, 24.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(accesskit::Role::ListBoxOption, true, on, name));
    let t = anim(ui.ctx(), resp.id, resp.hovered() || resp.has_focus());
    let pic = Rect::from_min_size(r.min, size);
    let p = ui.painter();
    p.rect_filled(pic, 10.0, PANEL);
    if let Some(x) = tex {
        // image entière, sans déformation
        let k = (size.x / x.resolution_vec2().x).min(size.y / x.resolution_vec2().y);
        image(p, x, Rect::from_center_size(pic.center(), x.resolution_vec2() * k), 10);
    }
    let ring = Color32::WHITE.gamma_multiply(t * 0.7).lerp_to_gamma(accent(ui.ctx()), anim(ui.ctx(), resp.id.with("choisi"), on));
    p.rect_stroke(pic, 10.0, Stroke::new(2.0, ring), StrokeKind::Inside);
    let n = if note.is_empty() { 0.0 } else { p.text(pos2(r.right(), r.bottom() - 9.0), Align2::RIGHT_CENTER, note, font(12.0), DIM).width() + 8.0 };
    let g = one_line(p, name, font(13.0), DIM.lerp_to_gamma(TEXT, t.max(on as u8 as f32)), r.width() - n - 1.0);
    p.galley(pos2(r.left() + 1.0, r.bottom() - 9.0 - g.size().y / 2.0), g, TEXT);
    resp.on_hover_text(name)
}

/// Vignette d'un média rangé sur l'écran, faite par Prisme ou par TRYX Control.
fn thumb_path(name: &str, more: &str) -> Option<std::path::PathBuf> {
    if !tryx::safe_name(name) {
        return None;
    }
    let file = format!("{}.jpg{more}", stem(name));
    let other = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("TryxControl").join("thumbs");
    [local_dir(), other].into_iter().map(|d| d.join(&file)).find(|p| p.is_file())
}
