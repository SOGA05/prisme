//! Personnaliser un appareil : peindre ses LED une par une, ou lui donner un effet à lui.
use crate::theme::*;
use crate::widgets::*;
use crate::App;
use eframe::egui::*;
use prisme::lang::{tf, tr};
use prisme::model::*;

impl App {
    pub fn open_solo(&mut self, id: &str) {
        self.solo = Some(id.into());
        self.zoomed = id.into();
        self.stop = 0;
        self.drag_zone = None;
    }
    /// Rapprochement de la scène vers l'appareil personnalisé, de 0 à 1.
    pub fn zoom(&mut self, ctx: &Context) -> f32 {
        // l'appareil a pu être éteint, retiré ou annulé entre-temps
        if self.solo.as_ref().is_some_and(|id| !self.cfg.lit().any(|(k, z)| k == id && z.leds > 0)) {
            self.solo = None;
        }
        if self.solo.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) && !ctx.any_popup_open() {
            self.solo = None;
        }
        anim(ctx, Id::unique("rapprochement"), self.solo.is_some())
    }

    pub fn paint_leds(&mut self, ui: &Ui, p: &Painter, resp: &Response, s: f32, at: &dyn Fn(f32, f32) -> Pos2, back: &dyn Fn(Pos2) -> (f32, f32)) {
        let Some(id) = self.solo.clone() else { return };
        let i = self.cur();
        let near = |q: Pos2| {
            let (x, y) = back(q);
            self.leds.iter().find(|d| *d.zid == *id && (d.x - x).abs() <= d.w / 2.0 && (d.y - y).abs() <= d.h / 2.0)
        };
        // repère des LED réglées à la main
        if let Some(o) = self.cfg.profiles[i].own.get(&id) {
            for d in self.leds.iter().filter(|d| *d.zid == *id && o.leds.contains_key(&d.id)) {
                let r = Rect::from_center_size(at(d.x, d.y), vec2(d.w, d.h) * s).shrink(1.0);
                p.rect_stroke(r, 4.0, Stroke::new(1.5, Color32::from_white_alpha(120)), StrokeKind::Inside);
            }
        }
        let (a, b, from) = ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down(), i.pointer.press_origin()));
        let Some(q) = resp.interact_pointer_pos().or_else(|| resp.hover_pos()) else { return };
        // un geste commencé ailleurs (menu, couleur) ne peint pas
        let ours = resp.contains_pointer() && from.is_some_and(|o| resp.rect.contains(o));
        // un geste rapide saute des LED : suivre tout le trajet depuis l'image précédente
        let delta = if ours { ui.input(|i| i.pointer.delta()) } else { Vec2::ZERO };
        let steps = (delta.length() / 4.0).ceil().clamp(1.0, 200.0) as usize;
        let mut hit: Vec<String> = (0..=steps).filter_map(|k| near(q - delta * (k as f32 / steps as f32))).map(|d| d.id.clone()).collect();
        hit.dedup();
        if let Some(d) = near(q) {
            p.rect_stroke(Rect::from_center_size(at(d.x, d.y), vec2(d.w, d.h) * s), 4.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
        }
        if hit.is_empty() || !ours {
            return;
        }
        let o = self.cfg.profiles[i].own.entry(id).or_default();
        for led in hit {
            if a {
                o.leds.insert(led, OwnLed { color: self.brush, mode: self.brush_mode });
            } else if b {
                o.leds.remove(&led);
            }
        }
        let empty: Vec<String> = self.cfg.profiles[i].own.iter().filter(|(_, o)| o.is_empty()).map(|(k, _)| k.clone()).collect();
        for k in empty {
            self.cfg.profiles[i].own.remove(&k);
        }
    }

    pub fn own_panel(&mut self, ui: &mut Ui) {
        let Some(id) = self.solo.clone() else { return };
        let i = self.cur();
        let name = self.cfg.zones[&id].name(&id);
        let keys = self.leds.iter().any(|d| *d.zid == *id && d.key.is_some());
        let mut own = self.cfg.profiles[i].own.get(&id).cloned().unwrap_or_default();
        card(ui, |ui| {
            if ui.button(tr("Retour aux appareils")).clicked() {
                self.solo = None;
            }
            ui.add_space(4.0);
            ui.label(RichText::new(&name).font(bold(17.0)));
            hint(ui, &tf("Réglé pour le profil « {} ».", &[&self.cfg.profiles[i].name]));
        });
        group(ui, if keys { "Touche par touche" } else { "LED par LED" }, |ui| {
            row(ui, "Couleur", |ui| {
                ui.color_edit_button_srgb(&mut self.brush);
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for c in [0xff2a1a, 0xff7a00, 0xffd400, 0x2ee65a, 0x00d5ff, 0x2a5bff, 0xb43cff, 0xffffff, 0x000000] {
                    let rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    let on = self.brush == rgb;
                    let code = format!("#{c:06x}");
                    resp.widget_info(|| WidgetInfo::selected(accesskit::Role::Button, true, on, &code));
                    let h = anim(ui.ctx(), resp.id, on || resp.hovered() || resp.has_focus());
                    ui.painter().circle(r.center(), 9.0 + h, c32(rgb), Stroke::new(1.0 + h, Color32::from_gray(80).lerp_to_gamma(Color32::WHITE, h)));
                    if resp.clicked() {
                        self.brush = rgb;
                    }
                }
            });
            ui.add_space(4.0);
            let all: Vec<(LedMode, &str)> = [(LedMode::Fixed, "Fixe"), (LedMode::Breathe, "Respire"), (LedMode::Press, "À la frappe")].into_iter().filter(|m| keys || m.0 != LedMode::Press).collect();
            if !all.iter().any(|m| m.0 == self.brush_mode) {
                self.brush_mode = LedMode::Fixed;
            }
            let w = ui.available_width();
            tabs(ui, "comportement", &mut self.brush_mode, &all, w);
            if self.brush_mode == LedMode::Press {
                hint(ui, "La touche s'allume dans cette couleur quand tu appuies dessus.");
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Tout peindre")).clicked() {
                    let l = OwnLed { color: self.brush, mode: self.brush_mode };
                    own.leds.extend(self.leds.iter().filter(|d| *d.zid == *id).map(|d| (d.id.clone(), l)));
                    self.step = true;
                }
                if ui.add_enabled(!own.leds.is_empty(), Button::new(tr("Tout effacer"))).clicked() {
                    own.leds.clear();
                    self.step = true;
                }
            });
            hint(ui, "Peins sur l'appareil, à gauche. Ce que tu ne peins pas suit le profil.");
        });
        group(ui, "Effet de cet appareil", |ui| {
            toggle(ui, &mut own.alone, "Un effet rien que pour lui");
            if !own.alone {
                hint(ui, "Sinon, il suit les effets du profil comme les autres.");
                return;
            }
            let l = own.effect.get_or_insert_with(|| Layer::new(Effect::Wave));
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
            let p = ui.painter().clone();
            self.previews.paint(&p, r, 10, "appareil", &[Layer { enabled: true, blend: Blend::Normal, opacity: 1.0, ..l.clone() }]);
            let mut e = l.effect;
            let all: Vec<Effect> = Effect::ALL.iter().copied().filter(|e| !matches!(e, Effect::Paint | Effect::Script) && (keys || !e.uses_keys())).collect();
            if row(ui, "Effet", |ui| combo(ui, "Effet", &mut e, &all, Effect::label)) {
                *l = Layer::new(e);
                self.stop = 0;
                self.step = true;
            }
            if e != Effect::Ambient {
                palette_editor(ui, &mut l.palette, &mut self.stop);
            }
            if !e.is_static() && !e.uses_keys() && !matches!(e, Effect::Spectrum | Effect::Pulse | Effect::Ambient | Effect::Gauge) {
                slide(ui, "Vitesse", &mut l.speed, -3.0..=3.0, 1.0, "");
            }
            if matches!(e, Effect::Gradient | Effect::Wave | Effect::Aurora | Effect::Comet | Effect::Gauge) {
                slide(ui, "Angle", &mut l.angle, -180.0..=180.0, 1.0, "°");
            }
            if e == Effect::Gauge {
                row(ui, "Mesure", |ui| combo(ui, "Mesure", &mut l.signal, &Signal::ALL[1..], Signal::label));
            }
        });
        let map = &mut self.cfg.profiles[i].own;
        if own.is_empty() {
            map.remove(&id);
        } else if map.get(&id) != Some(&own) {
            map.insert(id, own);
        }
    }
}
