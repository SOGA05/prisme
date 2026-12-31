//! Panneaux : profils, calques, réglages, appareils, galerie d'effets.
use crate::stage::has_center;
use crate::theme::*;
use crate::widgets::*;
use crate::{preview, App, Pick, Tab};
use eframe::egui::*;
use prisme::model::*;
use prisme::lang::{self, msg, tf, tr};
use prisme::{expr, win};
use std::time::Duration;

/// Effets classés par intention, pas par ordre alphabétique.
pub const FAMILIES: &[(&str, &[Effect])] = &[
    ("Couleurs", &[Effect::Solid, Effect::Gradient, Effect::Breathing, Effect::Paint]),
    ("Vagues et mouvements", &[
        Effect::Wave, Effect::Cycle, Effect::Prism, Effect::Tide, Effect::Flow, Effect::Comet, Effect::Meteor, Effect::Scan,
        Effect::Stack, Effect::Cram, Effect::Spring, Effect::Helix, Effect::Heartbeat, Effect::Neon, Effect::Random, Effect::Beacon, Effect::Strobe,
    ]),
    ("Nature", &[
        Effect::Aurora, Effect::Fire, Effect::Water, Effect::Rain, Effect::Storm, Effect::Twinkle, Effect::Fireflies, Effect::Fireworks,
    ]),
    ("Formes hypnotiques", &[
        Effect::Plasma, Effect::Kaleido, Effect::Lava, Effect::Vortex, Effect::Spiral, Effect::Radial, Effect::Galaxy,
    ]),
    ("Réagit à tes touches", &[Effect::KeyFade, Effect::Ripple, Effect::Heatmap]),
    ("Réagit au son, à l'écran et au PC", &[Effect::Spectrum, Effect::Pulse, Effect::Ambient, Effect::Gauge]),
    ("À écrire soi-même", &[Effect::Script]),
];

impl App {
    // ------------------------------------------------------------ Profils

    /// Grandes vignettes animées sous la scène.
    pub fn profiles(&mut self, ui: &mut Ui) {
        line(ui, |ui| {
            title(ui, "Profils");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(ui, tr("Nouveau profil")).clicked() {
                    self.pick = Some(Pick::Profile);
                }
            });
        });
        let running = self.status.map(|s| s.running as usize);
        let ctx = ui.ctx().clone();
        ScrollArea::vertical().id_salt("profils").auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width();
            let cols = ((w + GAP) / (116.0 + GAP)).floor().clamp(2.0, 9.0);
            let tw = ((w - (cols - 1.0) * GAP) / cols).floor();
            let size = vec2(tw, (tw * 0.5).round() + 28.0);
            let n = self.cfg.profiles.len();
            let rows = n.div_ceil(cols as usize) as f32;
            let (area, _) = ui.allocate_exact_size(vec2(w, rows * (size.y + 8.0)), Sense::hover());
            let cell = |i: usize| Rect::from_min_size(area.min + vec2((i % cols as usize) as f32 * (tw + GAP), (i / cols as usize) as f32 * (size.y + 8.0)), size);
            let mut del = None;
            for i in 0..n {
                let name = self.cfg.profiles[i].name.clone();
                let r = cell(i);
                let pic = Rect::from_min_size(r.min, vec2(tw, size.y - 28.0));
                let text = r.with_min_y(pic.bottom());
                let edit = self.rename.as_ref().is_some_and(|r| r.0 == name);
                let on = name == self.cfg.active;
                let resp = ui.interact(r, Id::unique(("profil", i)), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(accesskit::Role::ListBoxOption, true, on, &name));
                // le profil actif reste visible, même changé depuis le moteur
                let shown = Id::unique("profil-montre");
                if resp.gained_focus() || (on && ctx.data(|d| d.get_temp::<usize>(shown)) != Some(i)) {
                    ui.scroll_to_rect(r, None);
                }
                if on {
                    ctx.data_mut(|d| d.insert_temp(shown, i));
                }
                let h = anim(&ctx, resp.id, resp.hovered() || resp.has_focus());
                let sel = anim(&ctx, resp.id.with("choisi"), on);
                let p = ui.painter().clone();
                let press = if resp.is_pointer_button_down_on() { 1.5 } else { 0.0 };
                shine(&p, pic, &self.cfg.profiles[i].layers, h.max(sel * 0.8));
                self.previews.paint(&p, pic.shrink(press), 10, &format!("profil {name}"), &self.cfg.profiles[i].layers);
                p.rect_stroke(pic.shrink(press), 10.0, Stroke::new(1.0, Color32::from_white_alpha((18.0 + 90.0 * h) as u8)), StrokeKind::Inside);
                if sel > 0.0 {
                    p.rect_stroke(pic.shrink(press + 2.5), 8.0, Stroke::new(2.0, BG.gamma_multiply(sel)), StrokeKind::Inside);
                    p.rect_stroke(pic.shrink(press), 10.0, Stroke::new(2.5, accent(&ctx).gamma_multiply(sel)), StrokeKind::Inside);
                }
                if edit {
                    self.rename_field(ui, i, text.shrink2(vec2(0.0, 1.0)));
                    continue;
                }
                let rule = running == Some(i) && !on;
                let col = if rule { accent(&ctx) } else { DIM.lerp_to_gamma(TEXT, h.max(sel)) };
                let g = one_line(&p, &name, if on { bold(13.5) } else { font(13.5) }, col, tw - 4.0);
                p.galley(pos2(text.left() + 2.0, text.center().y - g.size().y / 2.0), g, col);
                let resp = if rule { resp.on_hover_text(tr("Affiché en ce moment par une règle d'application")) } else { resp };
                if resp.clicked() && !on {
                    self.cfg.active = name.clone();
                    self.select(0);
                }
                if resp.double_clicked() || (resp.has_focus() && ui.input(|i| i.key_pressed(Key::F2))) {
                    self.rename = Some((name.clone(), name.clone()));
                }
                if n > 1 && resp.has_focus() && ui.input(|i| i.key_pressed(Key::Delete)) {
                    del = Some(i);
                }
                resp.context_menu(|ui| {
                    if btn(ui, tr("Renommer")).clicked() {
                        self.rename = Some((name.clone(), name.clone()));
                        ui.close();
                    }
                    if btn(ui, tr("Dupliquer")).clicked() {
                        self.copy_profile(i);
                        ui.close();
                    }
                    if btn(ui, tr("Copier pour partager")).clicked() {
                        ui.ctx().copy_text(serde_json::to_string_pretty(&self.cfg.profiles[i]).unwrap_or_default());
                        self.say(tf("« {} » est copié : colle-le où tu veux", &[&name]), false);
                        ui.close();
                    }
                    if n > 1 && btn(ui, tr("Supprimer")).clicked() {
                        del = Some(i);
                        ui.close();
                    }
                });
            }
            if let Some(i) = del {
                let p = self.cfg.profiles.remove(i);
                self.say(tf("Profil « {} » supprimé", &[&p.name]), true);
                if self.cfg.active == p.name {
                    self.cfg.active = self.cfg.profiles[i.min(self.cfg.profiles.len() - 1)].name.clone();
                    self.select(0);
                }
            }
        });
    }

    fn rename_field(&mut self, ui: &mut Ui, i: usize, at: Rect) {
        let Some((old, buf)) = &mut self.rename else { return };
        let r = ui.put(at, TextEdit::singleline(buf).font(font(13.5)).align(Align2::LEFT_CENTER).char_limit(40));
        r.widget_info(|| WidgetInfo::labeled(accesskit::Role::TextInput, true, tr("Nom du profil")));
        let id = r.id.with("premier");
        if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
            r.request_focus();
            ui.data_mut(|d| d.insert_temp(id, true));
        }
        let (enter, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if !(enter || esc || r.lost_focus()) {
            return;
        }
        ui.data_mut(|d| d.remove::<bool>(id));
        let (old, buf) = (old.clone(), buf.clone());
        self.rename = None;
        if esc || buf.trim() == old || buf.trim().is_empty() {
            return;
        }
        let n = self.unique(&buf);
        if self.cfg.active == old {
            self.cfg.active = n.clone();
        }
        self.cfg.rules.iter_mut().filter(|r| r.profile == old).for_each(|r| r.profile = n.clone());
        if self.cfg.start_on == old {
            self.cfg.start_on = n.clone();
        }
        self.cfg.profiles[i].name = n;
    }

    /// Ce que fait le moteur : coût et appareils reliés.
    fn engine(&mut self, ui: &mut Ui) {
        let info = |ui: &mut Ui, dot: Option<Color32>, a: &str, b: &str, c: Color32| {
            let (a, b) = (tr(a), tr(b));
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            if let Some(d) = dot {
                ui.painter().circle_filled(r.left_center() + vec2(4.0, 1.5), 3.5, d);
            }
            ui.painter().text(r.left_center() + vec2(if dot.is_some() { 16.0 } else { 0.0 }, 0.0), Align2::LEFT_CENTER, a, font(14.0), TEXT);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, b, font(14.0), c);
            resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Label, true, format!("{a} {b}")));
            resp
        };
        let Some(s) = self.status else {
            hint(ui, "Le moteur est arrêté : tes LED ne reçoivent rien.");
            return;
        };
        let used = |f: &dyn Fn(&str) -> bool| self.cfg.lit().any(|(k, _)| f(k));
        for (n, ok, used) in [
            ("Wooting 80HE", s.kb, used(&|k| k == "kb")),
            ("YUNZII AL80", s.al80, used(&|k| k == AL80)),
            ("Watercooling AORUS", s.aio, used(&|k| k == AIO)),
            ("Carte mère", s.mobo, used(&on_board)),
            ("OpenRGB", s.orgb, self.cfg.openrgb),
        ] {
            if used {
                let (t, c, d) = if ok != 0 { ("connecté", DIM, GOOD) } else { ("introuvable", WARN, WARN) };
                info(ui, Some(d), n, t, c);
            }
        }
        let cost = tf("{} %, {} Mo", &[&lang::num(format!("{:.2}", s.cpu * 100.0)), &lang::num(format!("{:.1}", s.mem as f32 / 1048576.0))]);
        info(ui, None, "Coût du moteur", &cost, DIM).on_hover_text(tf(
            "Mesuré en direct sur le moteur seul : part du processeur entier et mémoire privée.\nCette fenêtre ne consomme plus rien une fois fermée.\n{} images par seconde, {} µs de calcul par image.",
            &[&format!("{:.0}", s.fps), &format!("{:.0}", s.render_us)],
        ));
        info(ui, None, "Envoi", &tf("clavier {} ms, carte mère {} ms", &[&lang::num(format!("{:.1}", s.kb_us as f32 / 1000.0)), &lang::num(format!("{:.1}", s.mobo_us as f32 / 1000.0))]), DIM);
    }

    // ------------------------------------------------------------ Calques

    fn layers(&mut self, ui: &mut Ui) {
        let i = self.cur();
        line(ui, |ui| {
            title(ui, "Calques");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(ui, tr("Ajouter un effet")).clicked() {
                    self.pick = Some(Pick::Add);
                }
            });
        });
        self.sync_ids(i);
        let n = self.cfg.profiles[i].layers.len();
        if n == 0 {
            hint(ui, "Ce profil est vide : tes LED restent éteintes. Ajoute un effet pour commencer.");
            return;
        }
        const H: f32 = H_CARD;
        const STEP: f32 = H + 4.0;
        let ctx = ui.ctx().clone();
        let (mut del, mut dup, mut mv) = (None, None, None);
        {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), n as f32 * STEP - 4.0), Sense::hover());
            // le calque du dessus est affiché en premier ; celui qu'on déplace est peint en dernier
            let mut order: Vec<usize> = (0..n).rev().collect();
            order.sort_by_key(|k| self.lift == Some(self.ids[*k]));
            for k in order {
                let uid = self.ids[k];
                let id = Id::unique(("calque", uid));
                let slot = (n - 1 - k) as f32 * STEP;
                let lifted = self.lift == Some(uid);
                let pointer = ctx.pointer_interact_pos();
                let y = match (lifted, pointer) {
                    (true, Some(q)) => {
                        let y = (q.y - area.top() - H / 2.0).clamp(0.0, (n - 1) as f32 * STEP);
                        let pass = ctx.cumulative_pass_nr();
                        ctx.data_mut(|d| d.insert_temp(id.with("y"), (y, pass)));
                        let to = n - 1 - ((y / STEP).round() as usize).min(n - 1);
                        if to != k {
                            mv = Some((k, to));
                        }
                        y
                    }
                    _ => glide(&ctx, id.with("y"), slot),
                };
                let r = Rect::from_min_size(area.min + vec2(0.0, y), vec2(area.width(), H));
                let mut cu = ui.new_child(UiBuilder::new().id_salt(uid).max_rect(r).layout(Layout::right_to_left(Align::Center)));
                let act = self.layer_card(&mut cu, i, k, r, lifted);
                match act {
                    Act::Delete => del = Some(k),
                    Act::Copy => dup = Some(k),
                    Act::Up if k + 1 < n => mv = Some((k, k + 1)),
                    Act::Down if k > 0 => mv = Some((k, k - 1)),
                    _ => {}
                }
            }
        }
        if self.lift.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
            self.lift = None;
        }
        let ls = &mut self.cfg.profiles[i].layers;
        if let Some((a, b)) = mv {
            let l = ls.remove(a);
            ls.insert(b, l);
            let u = self.ids.remove(a);
            self.ids.insert(b, u);
            self.sel = b;
        }
        if let Some(k) = dup {
            let l = ls[k].clone();
            ls.insert(k + 1, l);
            self.next_id += 1;
            self.ids.insert(k + 1, self.next_id);
            self.select(k + 1);
        }
        if let Some(k) = del {
            let l = self.cfg.profiles[i].layers.remove(k);
            self.ids.remove(k);
            let keep = if self.sel > k { self.sel - 1 } else { self.sel };
            self.select(keep.min(self.ids.len().saturating_sub(1)));
            self.say(tf("Calque « {} » supprimé", &[l.title()]), true);
        }
    }

    fn layer_card(&mut self, ui: &mut Ui, i: usize, k: usize, r: Rect, lifted: bool) -> Act {
        let mut act = Act::None;
        let ctx = ui.ctx().clone();
        let on = k == self.sel;
        let title = self.cfg.profiles[i].layers[k].title().to_string();
        let resp = ui.interact(r, ui.scope_id().with("carte"), Sense::click_and_drag());
        resp.widget_info(|| WidgetInfo::selected(accesskit::Role::ListBoxOption, true, on, tf("Calque {}", &[&title])));
        let hov = anim(&ctx, resp.id, resp.hovered() || resp.has_focus());
        let sel = anim(&ctx, resp.id.with("choisi"), on);
        let up = anim(&ctx, resp.id.with("leve"), lifted);
        let p = ui.painter().clone();
        let bg = PANEL.lerp_to_gamma(RAISED, (hov * 0.5).max(sel).max(up));
        if up > 0.0 {
            p.add(Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha((150.0 * up) as u8) }.as_shape(r, 8.0));
        }
        p.rect_filled(r, 8.0, bg);
        if resp.has_focus() {
            p.rect_stroke(r.shrink(1.0), 8.0, Stroke::new(1.5, TEXT), StrokeKind::Inside);
        }
        let l = &mut self.cfg.profiles[i].layers[k];
        let vis = anim(&ctx, resp.id.with("visible"), l.enabled);
        p.text(r.left_center() + vec2(12.0, 0.0), Align2::CENTER_CENTER, icon::GRIP, icons(12.0), DIM.gamma_multiply(0.3 + 0.7 * hov));
        let thumb = Rect::from_min_size(r.min + vec2(24.0, 10.0), vec2(46.0, 28.0));
        self.previews.paint(&p, thumb, 6, &format!("calque {}", self.ids[k]), &[Layer { enabled: true, blend: Blend::Normal, opacity: 1.0, ..l.clone() }]);
        p.rect_filled(thumb, 6.0, bg.gamma_multiply(0.78 * (1.0 - vis)));
        let c = DIM.gamma_multiply(0.75).lerp_to_gamma(TEXT, vis);
        let room = r.width() - 80.0 - 90.0;
        // une seconde ligne seulement si elle apprend quelque chose
        let mut info = vec![];
        if l.blend != Blend::Normal || l.opacity < 0.995 {
            info.push(tf("{} à {}", &[l.blend.label(), &format!("{:.0} %", l.opacity * 100.0)]));
        }
        if l.signal != Signal::None {
            info.push(l.signal.label().to_string());
        }
        let two = if info.is_empty() { 0.0 } else { 8.0 };
        let put = |t: &str, f: FontId, c: Color32, dy: f32| {
            let g = one_line(&p, t, f, c, room);
            p.galley(pos2(r.left() + 80.0, r.center().y + dy - g.size().y / 2.0), g, c);
        };
        put(&title, if on { bold(14.0) } else { font(14.0) }, c, -two);
        if !info.is_empty() {
            put(&info.join(", "), font(12.0), DIM, 9.0);
        }

        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(4.0);
        if icon_button(ui, icon::DELETE, "Supprimer ce calque", true).clicked() {
            act = Act::Delete;
        }
        if icon_button(ui, icon::COPY, "Dupliquer ce calque", true).clicked() {
            act = Act::Copy;
        }
        let (ico, label) = if l.enabled { (icon::SHOW, "Masquer ce calque") } else { (icon::HIDE, "Afficher ce calque") };
        if icon_button(ui, ico, label, true).clicked() {
            l.enabled = !l.enabled;
        }
        if resp.drag_started() {
            self.lift = Some(self.ids[k]);
        }
        if resp.clicked() || resp.drag_started() {
            self.select(k);
            self.tab = Tab::Layer;
        }
        if resp.has_focus() {
            ui.input_mut(|i| {
                if i.consume_key(Modifiers::ALT, Key::ArrowUp) {
                    act = Act::Up;
                } else if i.consume_key(Modifiers::ALT, Key::ArrowDown) {
                    act = Act::Down;
                } else if i.consume_key(Modifiers::NONE, Key::Delete) {
                    act = Act::Delete;
                }
            });
        }
        resp.context_menu(|ui| {
            for (t, a) in [("Monter", Act::Up), ("Descendre", Act::Down), ("Dupliquer", Act::Copy), ("Supprimer", Act::Delete)] {
                if btn(ui, tr(t)).clicked() {
                    act = a;
                    ui.close();
                }
            }
        });
        act
    }

    // ------------------------------------------------------------ Réglages d'un calque

    pub fn inspector(&mut self, ui: &mut Ui) {
        card(ui, |ui| self.layers(ui));
        let i = self.cur();
        let sig = self.status.map(|s| s.signals).unwrap_or_default();
        let names: Vec<_> = self.cfg.zone_ids().into_iter().filter(|k| self.cfg.zones[k].enabled).map(|k| (k.clone(), self.cfg.zones[&k].name(&k))).collect();
        let Some(l) = self.cfg.profiles[i].layers.get_mut(self.sel) else { return };
        let e = l.effect;
        card(ui, |ui| {
            // l'effet en grand : cliquer ouvre la galerie
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, true, tr("Changer d'effet")));
            let h = anim(ui.ctx(), resp.id, resp.hovered() || resp.has_focus());
            let p = ui.painter().clone();
            self.previews.paint(&p, r, 10, "choisi", &[Layer { enabled: true, blend: Blend::Normal, opacity: 1.0, ..l.clone() }]);
            p.rect_stroke(r, 10.0, Stroke::new(1.5, Color32::WHITE.gamma_multiply(h * 0.7)), StrokeKind::Inside);
            let g = p.layout_no_wrap(tr("Changer").into(), bold(13.0), Color32::WHITE);
            let b = Rect::from_min_size(r.max - g.size() - vec2(28.0, 18.0), g.size() + vec2(20.0, 10.0));
            p.rect_filled(b, 8.0, Color32::from_black_alpha((150.0 + 70.0 * h) as u8));
            p.galley(b.center() - g.size() / 2.0, g, Color32::WHITE);
            if resp.clicked() {
                self.pick = Some(Pick::Change);
            }
            ui.add_space(2.0);
            ui.label(RichText::new(e.label()).font(bold(17.0)));

            if !matches!(e, Effect::Ambient | Effect::Paint) {
                palette_editor(ui, &mut l.palette, &mut self.stop);
            }
            if e == Effect::Paint {
                line(ui, |ui| {
                    ui.color_edit_button_srgb(&mut self.brush);
                    if btn(ui, tr("Tout remplir")).clicked() {
                        let zs = &l.zones;
                        let fill: Vec<_> = self.leds.iter().filter(|d| zs.is_empty() || zs.iter().any(|z| **z == *d.zid)).map(|d| (d.id.clone(), self.brush)).collect();
                        l.paint.extend(fill);
                    }
                    if btn(ui, tr("Effacer")).clicked() {
                        l.paint.clear();
                    }
                });
                hint(ui, "Clic gauche sur la scène : peindre. Clic droit : effacer.");
            }
            if e == Effect::Script {
                named(&ui.add(TextEdit::multiline(&mut l.script).code_editor().desired_rows(9).desired_width(f32::INFINITY).char_limit(8000)), accesskit::Role::MultilineTextInput, "Script");
                if self.script_err.0 != l.script {
                    self.script_err = (l.script.clone(), expr::compile(&l.script).err());
                }
                if let Some(m) = &self.script_err.1 {
                    ui.label(RichText::new(tf("Erreur, {}", &[&msg(m)])).color(WARN));
                }
                fold(ui, "Aide du langage", |ui| {
                    hint(ui, "La dernière ligne donne la couleur. Les lignes précédentes définissent des variables : nom = valeur;");
                    hint(ui, &tf("Variables : {}", &[&expr::VARS.join(", ")]));
                    hint(ui, "Couleurs : rgb(r, g, b), hsv(teinte, saturation, valeur), pal(position), screen(x, y)");
                    hint(ui, "Calcul : sin cos tan abs floor fract sqrt exp sat rand min max mod pow step atan length noise mix clamp smooth band, if(condition, oui, non)");
                    hint(ui, "Définis « alpha » pour rendre le calque transparent par endroits.");
                });
            }

            let speed = !e.is_static() && !matches!(e, Effect::KeyFade | Effect::Heatmap | Effect::Spectrum | Effect::Pulse | Effect::Ambient | Effect::Gauge);
            let (scale, angle) = (e.has_scale(), e.has_angle());
            let ps = e.params();
            let script = e == Effect::Script;
            if speed {
                pace(ui, &mut l.speed, if e == Effect::Ripple { 0.02 } else { -3.0 });
            }
            if scale {
                slider(ui, "Échelle", &mut l.scale, 0.1..=8.0, true, |d| d.max_decimals(2));
            }
            if angle {
                slide(ui, "Angle", &mut l.angle, -180.0..=180.0, 1.0, "°");
            }
            if let Some(n) = ps[0].or(script.then_some("p1")) {
                pct(ui, n, &mut l.p1);
            }
            if let Some(n) = ps[1].or(script.then_some("p2")) {
                if n == "Aller-retour" {
                    let mut b = l.p2 >= 0.5;
                    toggle(ui, &mut b, n);
                    l.p2 = b as u8 as f32;
                } else {
                    pct(ui, n, &mut l.p2);
                }
            }
            if has_center(e) {
                hint(ui, "Glisse le cercle sur la scène pour déplacer le centre.");
            }
        });

        group(ui, if e == Effect::Gauge { "Mesure affichée" } else { "Réaction" }, |ui| {
            row(ui, if e == Effect::Gauge { "Mesure" } else { "Réagit à" }, |ui| combo(ui, "Réagit à", &mut l.signal, Signal::ALL, Signal::label));
            if l.signal != Signal::None {
                let k = Signal::ALL.iter().position(|s| *s == l.signal).unwrap_or(0);
                if let Some(v) = sig.get(k.wrapping_sub(1)) {
                    row(ui, "Niveau actuel", |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(FIELD_W, 6.0), Sense::hover());
                        ui.painter().rect_filled(r, 3.0, RAISED);
                        let w = glide(ui.ctx(), Id::unique("niveau"), v.clamp(0.0, 1.0) * r.width());
                        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, 6.0)), 3.0, accent(ui.ctx()));
                    });
                }
                if e != Effect::Gauge {
                    row(ui, "Agit sur", |ui| combo(ui, "Agit sur", &mut l.target, Target::ALL, Target::label));
                    slide(ui, "Intensité", &mut l.amount, -200.0..=200.0, 100.0, " %");
                }
            }
        });

        card(ui, |ui| fold(ui, "Plus de réglages", |ui| {
            row(ui, "Nom", |ui| named(&ui.add(TextEdit::singleline(&mut l.name).hint_text(e.label()).desired_width(FIELD_W - 8.0).char_limit(40)), accesskit::Role::TextInput, "Nom"));
            row(ui, "Mélange", |ui| combo(ui, "Mélange", &mut l.blend, Blend::ALL, Blend::label));
            pct(ui, "Opacité", &mut l.opacity);
            ui.add_space(8.0);
            title(ui, "Zones éclairées");
            for (id, name) in &names {
                // aucune zone enregistrée signifie « toutes »
                let mut on = l.zones.is_empty() || l.zones.iter().any(|z| z == id);
                if toggle(ui, &mut on, name).changed() {
                    if l.zones.is_empty() {
                        l.zones = names.iter().map(|n| n.0.clone()).collect();
                    }
                    l.zones.retain(|z| z != id);
                    if on {
                        l.zones.push(id.clone());
                    }
                    let all = names.iter().all(|n| l.zones.contains(&n.0));
                    let none = !names.iter().any(|n| l.zones.contains(&n.0));
                    if all {
                        l.zones.clear();
                    } else if none {
                        // éteindre la dernière zone rallumerait tout : masquer le calque à la place
                        l.zones = vec![id.clone()];
                        l.enabled = false;
                    }
                }
            }
            toggle(ui, &mut l.fit, "Répéter l'effet sur chaque zone");
        }));
    }

    // ------------------------------------------------------------ Appareils

    pub fn devices(&mut self, ui: &mut Ui) {
        if self.solo.is_some() {
            return self.own_panel(ui);
        }
        let online = self.status.is_some_and(|s| s.orgb != 0);
        let found = self.found;
        let seen = |id: &str| found.has(id);
        let (shown, hidden): (Vec<_>, Vec<_>) =
            self.cfg.zone_ids().into_iter().partition(|id| self.cfg.zones[id].ext.is_some() || self.cfg.zones[id].enabled || seen(id));
        let mut forget = None;
        for id in &shown {
            let (gone, open) = card(ui, |ui| {
                let was = self.cfg.zones[id].enabled;
                let gone = self.zone(ui, id, online);
                if matches!(id.as_str(), AL80 | AIO) && !was && self.cfg.zones[id].enabled {
                    self.cfg.settle(id);
                }
                let open = self.cfg.zones[id].enabled && self.cfg.zones[id].leds > 0 && btn(ui, tr("Personnaliser")).clicked();
                (gone, open)
            });
            if open {
                self.open_solo(id);
            }
            if gone {
                forget = Some(id.clone());
            }
        }
        if let Some(id) = forget {
            let n = self.cfg.zones[&id].name(&id);
            self.cfg.zones.remove(&id);
            self.say(tf("« {} » est retiré", &[&n]), true);
        }
        card(ui, |ui| self.bridge(ui, online));
        card(ui, |ui| {
            if !hidden.is_empty() {
                fold(ui, "Pris en charge, mais non détecté", |ui| {
                    for id in &hidden {
                        let z = self.cfg.zones.get_mut(id).unwrap();
                        let n = z.name(id);
                        toggle(ui, &mut z.enabled, &n);
                    }
                });
            }
            fold(ui, "Les couleurs sautent ?", |ui| {
                hint(ui, "Un autre logiciel pilote sans doute les mêmes LED.");
                if btn(ui, tr("Chercher les autres logiciels RGB")).clicked() {
                    self.others.look(&self.cfg, true, self.live);
                }
            });
        });
    }

    /// Réglages d'une zone. Vrai si l'utilisateur demande à l'oublier.
    fn zone(&mut self, ui: &mut Ui, id: &str, online: bool) -> bool {
        let z = self.cfg.zones.get_mut(id).unwrap();
        let (kind, name) = (z.kind(id), z.name(id));
        toggle_with(ui, &mut z.enabled, &name, bold(15.0));
        let mut forget = false;
        if z.ext.is_some() && !online {
            row(ui, "Hors ligne", |ui| forget = btn(ui, tr("Retirer")).clicked());
        }
        // les réglages se déplient quand l'appareil est allumé
        let open = z.enabled;
        reveal(ui, Id::unique(("zone ouverte", id)), open, |ui| {
            if let Some(r) = z.ext.as_ref().filter(|e| e.resizable()).map(|e| e.range) {
                row(ui, "LED branchées", |ui| named(&ui.add(DragValue::new(&mut z.leds).range(r.0..=r.1).speed(0.2)), accesskit::Role::SpinButton, "LED branchées"));
                if z.leds == 0 {
                    ui.label(RichText::new(tr("Indique combien de LED sont branchées sur cette prise. C'est souvent écrit dans la notice du ventilateur ou de la bande.")).color(WARN).size(13.0));
                }
            }
            if id == AL80 {
                hint(ui, "À l'essai : personne ne l'a encore essayé avec Prisme. Ferme d'abord VIA et la page du site YUNZII.");
            }
            if id == AL80 && self.status.is_some_and(|s| s.al80 == 2) {
                hint(ui, "Avec son logiciel interne d'origine, ce clavier n'accepte qu'une couleur pour toutes les touches : elle suit le centre de l'effet.");
            }
            if id == AIO {
                hint(ui, "À l'essai : personne ne l'a encore essayé avec Prisme. Une seule couleur pour tous les ventilateurs ; l'écran de la pompe ne change pas.");
                say_warn(ui, "Garde GIGABYTE Control Center ouvert : il envoie la température qui règle la pompe et les ventilateurs. Mets-y l'éclairage du watercooling en couleur fixe. Prisme ne le fermera pas.");
            }
            pct(ui, "Luminosité", &mut z.brightness);
            fold(ui, "Régler", |ui| {
                if kind == Kind::Strip {
                    if z.ext.is_none() {
                        row(ui, "Nombre de LED", |ui| named(&ui.add(DragValue::new(&mut z.leds).range(0..=MAX_STRIP)), accesskit::Role::SpinButton, "Nombre de LED"));
                    }
                    toggle(ui, &mut z.reverse, "Sens inversé");
                }
                if id == "kb" {
                    row(ui, "Disposition", |ui| tabs(ui, "iso", &mut self.cfg.iso, &[(true, "ISO"), (false, "ANSI")], FIELD_W));
                }
                slide(ui, "Gamma", &mut z.gamma, 0.5..=3.0, 1.0, "");
                for (k, n) in ["Rouge", "Vert", "Bleu"].iter().enumerate() {
                    pct(ui, n, &mut z.gain[k]);
                }
            });
        });
        forget
    }

    // ------------------------------------------------------------ Réglages généraux

    pub fn settings(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.columns(2, |c| {
            c.iter_mut().for_each(|u| u.spacing_mut().item_spacing.x = 8.0);
            let ui = &mut c[0];
            group(ui, "Démarrage et énergie", |ui| {
                if toggle(ui, &mut self.autostart, "Lancer Prisme avec Windows").changed() && self.live {
                    win::set_autostart(self.autostart);
                    self.autostart = win::autostart();
                }
                row(ui, "Autres logiciels RGB", |ui| combo(ui, "Autres logiciels RGB", &mut self.cfg.others, Others::ALL, Others::label));
                toggle(ui, &mut self.cfg.off_on_lock, "Éteindre si la session est verrouillée");
                slider(ui, "Éteindre si le PC est inactif", &mut self.cfg.idle_minutes, 0..=120, false, |d| {
                    d.custom_formatter(|v, _| if v < 1.0 { tr("jamais").into() } else { format!("{v:.0} min") })
                });
            });
            group(ui, "À l'allumage du PC", |ui| self.power_on(ui));
            group(ui, "Affichage", |ui| {
                if row(ui, "Langue", |ui| combo(ui, "Langue", &mut self.cfg.lang, Lang::ALL, Lang::label)) {
                    lang::set(self.cfg.lang);
                    lang::rename_known(&mut self.cfg);
                    self.step = true;
                }
                slider(ui, "Images par seconde", &mut self.cfg.fps, 5..=60, false, |d| d);
                slider(ui, "Fondu entre deux profils", &mut self.cfg.fade_ms, 0..=3000, false, |d| d.suffix(" ms"));
                toggle(ui, &mut self.cfg.animations, "Animations de cette fenêtre");
            });
            group(ui, "Raccourcis", |ui| {
                toggle(ui, &mut self.cfg.hotkeys, "Raccourcis clavier globaux");
                hint(ui, "Ctrl+Alt+Page suiv. ou Page préc. change de profil, Ctrl+Alt+Fin allume ou éteint.");
                hint(ui, "Dans cette fenêtre : Ctrl+Z annule, Ctrl+Y rétablit, F2 renomme un profil, Alt+↑ et Alt+↓ déplacent un calque.");
            });
            let ui = &mut c[1];
            group(ui, "Moteur", |ui| self.engine(ui));
            group(ui, "Profil par application", |ui| self.rules(ui));
            group(ui, "À propos", |ui| {
                hint(ui, &tf("Prisme {}, logiciel libre (GPL-3.0)", &[env!("CARGO_PKG_VERSION")]));
                self.about_updates(ui);
                ui.horizontal_wrapped(|ui| {
                    if btn(ui, tr("Quoi de neuf ?")).clicked() {
                        self.news = true;
                    }
                    if btn(ui, tr("Revoir la visite")).clicked() {
                        self.start_tour();
                    }
                });
                ui.separator();
                if btn(ui, tr("Signaler un problème")).clicked() {
                    self.make_report();
                }
                if btn(ui, tr("Ouvrir le dossier de configuration")).clicked() {
                    self.browse(&Config::dir().to_string_lossy());
                }
            });
        });
    }

    /// Tour d'allumage, puis profil ou couleur fixe.
    fn power_on(&mut self, ui: &mut Ui) {
        toggle(ui, &mut self.cfg.intro, "Une lumière fait le tour des LED");
        row(ui, "Puis afficher", |ui| {
            let last = tr("Le dernier profil utilisé");
            let shown = if self.cfg.start_on.is_empty() { last.to_string() } else { self.cfg.start_on.clone() };
            let r = ComboBox::from_id_salt("allumage").width(FIELD_W).height(420.0).selected_text(shown).truncate().show_ui(ui, |ui| {
                ui.selectable_value(&mut self.cfg.start_on, String::new(), last);
                if ui.button(tr("Une couleur fixe...")).clicked() {
                    let name = self.unique(tr("Couleur fixe"));
                    self.cfg.profiles.push(Profile { name: name.clone(), layers: vec![Layer::new(Effect::Solid)], ..Default::default() });
                    self.cfg.start_on = name;
                    self.step = true;
                    ui.close();
                }
                ui.separator();
                for p in &self.cfg.profiles {
                    ui.selectable_value(&mut self.cfg.start_on, p.name.clone(), &p.name);
                }
            });
            named(&r.response, accesskit::Role::ComboBox, "Puis afficher");
        });
        // une simple couleur se choisit ici même
        let on = &self.cfg.start_on;
        if let Some([l]) = self.cfg.profiles.iter_mut().find(|p| p.name == *on).map(|p| &mut p.layers[..]) {
            if let (Effect::Solid, Some(s)) = (l.effect, l.palette.first_mut()) {
                row(ui, "Couleur", |ui| named(&ui.color_edit_button_srgb(&mut s.color), accesskit::Role::ColorWell, "Couleur"));
            }
        }
        if btn(ui, tr("Voir le tour")).clicked() {
            self.ipc.replay_intro();
        }
        hint(ui, if self.autostart {
            "Le tour part dès l'ouverture de ta session, au réveil du PC et quand tu rallumes l'éclairage. Avant, c'est la carte mère qui commande les LED."
        } else {
            "Active « Lancer Prisme avec Windows » pour que le tour parte tout seul à l'ouverture de ta session."
        });
    }

    fn rules(&mut self, ui: &mut Ui) {
        hint(ui, "Le profil s'active quand l'application passe au premier plan.");
        let mut del = None;
        for (k, r) in self.cfg.rules.iter_mut().enumerate() {
            ui.push_id(k, |ui| {
                ui.horizontal(|ui| {
                    named(&ui.add(TextEdit::singleline(&mut r.exe).hint_text(tr("jeu.exe")).desired_width(104.0).char_limit(120)), accesskit::Role::TextInput, "Application");
                    let c = ComboBox::from_id_salt("profil").width(112.0).selected_text(r.profile.as_str()).truncate().show_ui(ui, |ui| {
                        for p in &self.cfg.profiles {
                            ui.selectable_value(&mut r.profile, p.name.clone(), &p.name);
                        }
                    });
                    named(&c.response, accesskit::Role::ComboBox, "Profil de cette application");
                    if icon_button(ui, icon::DELETE, "Retirer cette règle", true).clicked() {
                        del = Some(k);
                    }
                });
            });
        }
        if let Some(k) = del {
            self.cfg.rules.remove(k);
        }
        let m = ui.menu_button(tr("Ajouter une application"), |ui| {
            for a in &self.apps {
                if btn(ui, a).clicked() {
                    self.cfg.rules.push(Rule { exe: a.clone(), profile: self.cfg.active.clone() });
                    ui.close();
                }
            }
            if btn(ui, tr("Saisir un nom...")).clicked() {
                self.cfg.rules.push(Rule { exe: String::new(), profile: self.cfg.active.clone() });
                ui.close();
            }
        });
        if m.response.clicked() {
            self.apps = win::open_apps();
        }
    }

    // ------------------------------------------------------------ Galerie

    pub fn gallery(&mut self, ctx: &Context) {
        let Some(pick) = self.pick else { return };
        let mut done = false;
        let size = ctx.content_rect().size();
        let cols = (((size.x - 120.0) / 174.0) as usize).clamp(3, 5);
        let width = cols as f32 * 164.0 + (cols - 1) as f32 * 10.0;
        let r = modal(ctx, "galerie", width, |ui| {
            ui.horizontal(|ui| {
                ui.heading(tr(match pick {
                    Pick::Add => "Ajouter un effet",
                    Pick::Change => "Changer d'effet",
                    Pick::Profile => "Nouveau profil",
                }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| done |= icon_button(ui, icon::CLOSE, "Fermer", true).clicked());
            });
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(size.y - 190.0).min_scrolled_height(size.y - 190.0).show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                if pick == Pick::Profile {
                    ui.horizontal(|ui| {
                        if btn(ui, tr("Profil vide")).clicked() {
                            self.add_profile(Profile { name: tr("Mon profil").into(), ..Default::default() });
                            done = true;
                        }
                        if btn(ui, tr("Copie du profil actif")).clicked() {
                            self.copy_profile(self.cur());
                            done = true;
                        }
                        if btn(ui, tr("Coller un profil partagé")).clicked() {
                            self.import = Some(Default::default());
                            done = true;
                        }
                    });
                    ui.add_space(4.0);
                    title(ui, "Partir d'un modèle");
                    let all = presets();
                    for line in all.chunks(cols) {
                        ui.horizontal(|ui| {
                            for p in line {
                                if self.choice(ui, &p.name, &p.layers) {
                                    self.add_profile(p.clone());
                                    done = true;
                                }
                            }
                        });
                    }
                    return;
                }
                for (family, effects) in FAMILIES {
                    title(ui, family);
                    for line in effects.chunks(cols) {
                        ui.horizontal(|ui| {
                            for e in line {
                                if self.choice(ui, e.label(), &preview::demo(*e)) {
                                    self.take(pick, *e);
                                    done = true;
                                }
                            }
                        });
                    }
                    ui.add_space(4.0);
                }
            });
        });
        if done || r.should_close() {
            self.pick = None;
        }
    }

    fn choice(&mut self, ui: &mut Ui, name: &str, layers: &[Layer]) -> bool {
        self.tile(ui, vec2(164.0, 106.0), name, layers)
    }
    /// Vignette animée ; au survol, elle se soulève et éclaire ce qui l'entoure de ses propres couleurs.
    pub fn tile(&mut self, ui: &mut Ui, size: Vec2, name: &str, layers: &[Layer]) -> bool {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, true, name));
        if resp.gained_focus() {
            resp.scroll_to_me(None);
        }
        if !ui.is_rect_visible(r) {
            return false;
        }
        let h = anim(ui.ctx(), resp.id, resp.hovered() || resp.has_focus());
        let press = if resp.is_pointer_button_down_on() { 1.5 } else { 0.0 };
        let p = ui.painter().clone();
        let img = Rect::from_min_size(r.min, vec2(r.width(), size.y - 26.0)).shrink(press).translate(vec2(0.0, -2.0 * h));
        shine(&p, img, layers, h);
        self.previews.paint(&p, img, 10, &format!("galerie {name}"), layers);
        p.rect_stroke(img, 10.0, Stroke::new(1.0 + h, Color32::from_white_alpha((18.0 + 200.0 * h) as u8)), StrokeKind::Inside);
        let (f, c) = (font(if size.x < 150.0 { 13.0 } else { 14.0 }), DIM.lerp_to_gamma(TEXT, h));
        let g = one_line(&p, name, f, c, r.width() - 2.0);
        p.galley(pos2(r.left() + 2.0, r.bottom() - 12.0 - g.size().y / 2.0), g, c);
        resp.clicked()
    }

    fn take(&mut self, pick: Pick, e: Effect) {
        let i = self.cur();
        let d = Layer::new(e);
        self.step = true;
        if pick == Pick::Add {
            self.sync_ids(i);
            self.cfg.profiles[i].layers.push(d);
            self.next_id += 1;
            self.ids.push(self.next_id);
            self.select(self.ids.len() - 1);
            self.tab = Tab::Layer;
        } else if let Some(l) = self.cfg.profiles[i].layers.get_mut(self.sel).filter(|l| l.effect != e) {
            // repartir de réglages adaptés au nouvel effet, sans perdre le reste
            (l.effect, l.p1, l.p2, l.speed, l.palette) = (e, d.p1, d.p2, d.speed, d.palette);
            if e == Effect::Gauge {
                l.signal = d.signal;
            }
            self.stop = 0;
        }
    }

    pub fn import_window(&mut self, ctx: &Context) {
        let Some((mut txt, mut err)) = self.import.take() else { return };
        let mut keep = true;
        let r = modal(ctx, "import", 440.0, |ui| {
            ui.heading(tr("Coller un profil partagé"));
            hint(ui, "Colle ici le texte d'un profil copié depuis Prisme.");
            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                let e = ui.add(TextEdit::multiline(&mut txt).code_editor().desired_rows(8).desired_width(f32::INFINITY));
                e.widget_info(|| WidgetInfo::labeled(accesskit::Role::MultilineTextInput, true, tr("Texte du profil")));
            });
            if !err.is_empty() {
                ui.label(RichText::new(&err).color(WARN));
            }
            ui.horizontal(|ui| {
                if btn(ui, tr("Ajouter ce profil")).clicked() {
                    match serde_json::from_str::<Profile>(&txt) {
                        Ok(p) if p.layers.is_empty() && p.own.is_empty() => err = tf("Ce texte n'est pas un profil valide (ligne {}).", &["1"]),
                        Ok(p) => {
                            self.add_profile(p);
                            keep = false;
                        }
                        Err(e) => err = tf("Ce texte n'est pas un profil valide (ligne {}).", &[&e.line().to_string()]),
                    }
                }
                if btn(ui, tr("Annuler")).clicked() {
                    keep = false;
                }
            });
        });
        if keep && !r.should_close() {
            self.import = Some((txt, err));
        }
    }

    /// Message bref en bas de la fenêtre, avec retour en arrière si l'action est destructrice.
    pub fn toast(&mut self, ctx: &Context) {
        let Some((text, at, undo)) = self.toast.clone() else { return };
        let age = at.elapsed().as_secs_f32();
        let life = if undo { 7.0 } else { 3.5 };
        let still = motion(ctx) <= 0.0;
        let k = if still { (age < life) as u8 as f32 } else { emath::easing::cubic_out((age / 0.22).min(1.0)) * ((life - age) / 0.25).clamp(0.0, 1.0) };
        if age >= life {
            self.toast = None;
            return;
        }
        Area::new(Id::unique("message")).order(Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -8.0 - 14.0 * k)).fade_in(false).show(ctx, |ui| {
            ui.multiply_opacity(k);
            Frame::new().fill(HOVER).corner_radius(9).shadow(ctx.global_style().visuals.popup_shadow).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(27.0);
                    ui.label(text);
                    if undo {
                        ui.add_space(6.0);
                        if btn(ui, tr("Annuler la suppression")).clicked() {
                            self.undo();
                            self.toast = None;
                        }
                    }
                });
            });
        });
        ctx.request_repaint_after(Duration::from_millis(if k < 1.0 { 0 } else { 100 }));
    }
}

/// Lueur autour d'une vignette, à la couleur moyenne de ce qu'elle montre.
fn shine(p: &Painter, r: Rect, layers: &[Layer], k: f32) {
    let Some(l) = layers.iter().rev().find(|l| l.enabled).filter(|_| k > 0.0) else { return };
    let c = (0..5).map(|i| c32(sample(&l.palette, 0.1 + i as f32 * 0.2))).fold([0u32; 3], |a, c| [a[0] + c.r() as u32, a[1] + c.g() as u32, a[2] + c.b() as u32]);
    let hi = c.iter().max().copied().unwrap_or(1).max(1) as f32;
    let c = c.map(|v| (v as f32 / hi * 255.0) as u8);
    p.add(Shadow { offset: [0, 3], blur: 20, spread: 0, color: c32(c).gamma_multiply(0.42 * k) }.as_shape(r, 10));
}

const H_CARD: f32 = 48.0;

#[derive(Clone, Copy)]
enum Act {
    None,
    Delete,
    Copy,
    Up,
    Down,
}
