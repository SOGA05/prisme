//! La scène : tous les appareils à leur place, avec leur vraie lumière.
use crate::theme::*;
use crate::{App, Tab};
use eframe::egui::*;
use prisme::lang::tr;
use prisme::model::*;

pub fn has_center(e: Effect) -> bool {
    matches!(e, Effect::Radial | Effect::Spiral | Effect::Pulse | Effect::Script | Effect::Gradient | Effect::Wave | Effect::Comet | Effect::Vortex | Effect::Kaleido | Effect::Galaxy | Effect::Heartbeat)
}

/// Halo doux autour d'une LED, en lumière additive.
fn halo(m: &mut Mesh, r: Rect, reach: f32, c: [f32; 3]) {
    const N: u32 = 14;
    let base = m.vertices.len() as u32;
    m.colored_vertex(r.center(), add(c, 0.30));
    for (k, a) in [(0.45, 0.13), (1.0, 0.0)] {
        for i in 0..N {
            let (s, co) = (i as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
            m.colored_vertex(r.center() + vec2(co * (r.width() / 2.0 + reach) * k, s * (r.height() / 2.0 + reach) * k), add(c, a));
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (a, b, x, y) = (base + 1 + i, base + 1 + j, base + 1 + N + i, base + 1 + N + j);
        m.add_triangle(base, a, b);
        m.add_triangle(a, b, x);
        m.add_triangle(b, x, y);
    }
}

fn short(name: &str, room: usize) -> String {
    if name.chars().count() <= room { name.into() } else { name.chars().take(room.saturating_sub(1)).chain(['…']).collect() }
}

impl App {
    pub fn stage(&mut self, ui: &mut Ui, height: f32) {
        let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
        let s = full.width().min(full.height() / 0.6) * 0.95;
        let r = Rect::from_center_size(full.center(), vec2(s, s * 0.6));
        let zoom = self.zoom(ui.ctx());
        let (s, r) = match self.cfg.zones.get(&self.zoomed).filter(|_| zoom > 0.0) {
            Some(z) => {
                let near = (full.width() * 0.88 / (z.w * s)).min(full.height() * 0.74 / (z.h * s)).clamp(1.0, 9.0);
                let k = lerp(1.0..=near, zoom);
                let c = r.center() - r.min;
                let to = vec2(z.x + z.w / 2.0, z.y + z.h / 2.0) * s;
                let eye = c + (to - c) * zoom;
                (s * k, Rect::from_min_size(full.center() - eye * k, r.size() * k))
            }
            None => (s, r),
        };
        let p = ui.painter().with_clip_rect(full);
        let ctx = ui.ctx().clone();
        self.scene = r;
        let at = |x: f32, y: f32| r.min + vec2(x, y) * s;
        let back = |q: Pos2| ((q.x - r.left()) / s, (q.y - r.top()) / s);
        let edit = self.tab == Tab::Devices && self.solo.is_none();
        let edit_t = anim(&ctx, Id::unique("edition"), edit);

        // les autres appareils s'effacent quand on s'approche de l'un d'eux
        let seen = |id: &str| if id == self.zoomed { 1.0 } else { 1.0 - zoom };
        // supports des appareils
        for (id, z) in self.cfg.lit().filter(|(id, _)| seen(id) > 0.0) {
            let zr = Rect::from_min_max(at(z.x, z.y), at(z.x + z.w, z.y + z.h));
            let (pad, round) = if matches!(z.kind(id), Kind::Keyboard | Kind::Matrix) { (6.0, 9.0) } else { (3.0, 5.0) };
            p.rect(zr.expand(pad), round, PLATE.gamma_multiply(seen(id)), Stroke::new(1.0, Color32::from_gray(38).gamma_multiply(seen(id))), StrokeKind::Inside);
        }

        // à l'ouverture, la lumière traverse la scène une seule fois
        let t = if motion(&ctx) > 0.0 { self.born.elapsed().as_secs_f32() } else { 9.0 };
        let reveal = |x: f32| emath::easing::cubic_out(((t - 0.15 - x * 0.55) / 0.45).clamp(0.0, 1.0));
        if t < 1.3 {
            ctx.request_repaint();
        }
        let live = self.frame.len() == self.leds.len() && self.status.is_some();
        let color = |i: usize| -> [f32; 3] {
            let k = reveal(self.leds[i].x) * seen(&self.leds[i].zid);
            if live { self.frame[i].map(|v| v as f32 / 255.0 * k) } else { [0.0; 3] }
        };
        let mut m = Mesh::default();
        for (i, l) in self.leds.iter().enumerate() {
            let c = color(i);
            if c[0] + c[1] + c[2] > 0.06 {
                halo(&mut m, Rect::from_center_size(at(l.x, l.y), vec2(l.w, l.h) * s), s * 0.03, c);
            }
        }
        p.add(m);
        for (i, l) in self.leds.iter().enumerate().filter(|(_, l)| seen(&l.zid) > 0.0) {
            let c = color(i);
            let strip = l.kind == Kind::Strip;
            let rr = Rect::from_center_size(at(l.x, l.y), vec2(l.w, l.h) * s).shrink(if strip { 0.75 } else { 1.25 });
            let round = (rr.width().min(rr.height()) * 0.18).clamp(1.0, 5.0);
            let off = 0.165;
            let face = c.map(|v| off + v * (1.0 - off));
            let shown = seen(&l.zid);
            p.rect_filled(rr, round, c32(face.map(|v| (v * 255.0) as u8)).gamma_multiply(shown));
            // reflet du bord supérieur : donne du relief à la touche
            if rr.height() > 14.0 && !strip {
                p.line_segment([rr.left_top() + vec2(round, 0.5), rr.right_top() + vec2(-round, 0.5)], Stroke::new(1.0, Color32::from_white_alpha((38.0 * shown) as u8)));
            }
            let label = tr(l.label);
            let size = (rr.height() * 0.4).min(rr.width() / label.chars().count().max(1) as f32 * 1.35).min(14.0);
            // un nom qui ne tient pas dans sa touche gênerait plus qu'il n'aiderait
            if !label.is_empty() && size > 5.5 {
                let lum = face[0] * 0.3 + face[1] * 0.59 + face[2] * 0.11;
                let col = if lum > 0.5 { Color32::from_black_alpha(200) } else { Color32::from_white_alpha(170) };
                p.text(rr.center(), Align2::CENTER_CENTER, label, font(size), col.gamma_multiply(shown));
            }
        }
        for (id, z) in self.cfg.lit() {
            let fade = if id == "kb" { edit_t } else { 1.0 } * seen(id) * (1.0 - zoom);
            if fade > 0.0 {
                let name = z.name(id);
                let room = ((z.w * s / 6.4) as usize).max(5);
                let text = if z.ext.is_none() && name.chars().count() > room { name.rsplit(' ').next().unwrap_or(&name).to_string() } else { name };
                p.text(at(z.x, z.y) - vec2(0.0, 7.0), Align2::LEFT_BOTTOM, short(&text, room), font(12.0), DIM.gamma_multiply(fade * 0.9));
                if z.leds == 0 {
                    p.text(at(z.x + z.w / 2.0, z.y + z.h / 2.0), Align2::CENTER_CENTER, tr("Combien de LED ?"), font(12.0), WARN.gamma_multiply(fade));
                }
            }
        }

        if self.solo.is_some() {
            self.paint_leds(ui, &p, &resp, s, &at, &back);
        }
        if self.leds.is_empty() && self.cfg.lit().next().is_none() {
            let c = full.center();
            p.text(c - vec2(0.0, 30.0), Align2::CENTER_CENTER, tr("Aucun appareil à éclairer"), bold(20.0), TEXT);
            // deux lignes au besoin : la fenêtre peut être étroite
            let mut job = text::LayoutJob::simple(tr("La plupart des appareils passent par OpenRGB, un logiciel gratuit que Prisme installe et lance pour toi.").into(), font(14.0), DIM, (full.width() - 40.0).min(420.0));
            job.halign = Align::Center;
            p.galley(c - vec2(0.0, 14.0), p.layout_job(job), DIM);
            if !edit && ui.put(Rect::from_center_size(c + vec2(0.0, 48.0), vec2(170.0, 30.0)), Button::new(tr("Voir les appareils"))).clicked() {
                self.tab = Tab::Devices;
            }
        }
        if edit_t > 0.0 {
            self.edit_zones(&ctx, &p, &resp, edit, edit_t, s, &at, &back);
        }
        if self.tab == Tab::Layer {
            self.edit_layer(ui, &p, &resp, s, &at, &back);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn edit_zones(&mut self, ctx: &Context, p: &Painter, resp: &Response, edit: bool, fade: f32, s: f32, at: &dyn Fn(f32, f32) -> Pos2, back: &dyn Fn(Pos2) -> (f32, f32)) {
        let hit = |cfg: &Config, x: f32, y: f32| {
            let m = 8.0 / s;
            cfg.lit().rev().find_map(|(id, z)| {
                (x > z.x - m && x < z.x + z.w + m && y > z.y - m && y < z.y + z.h + m)
                    .then(|| (id.clone(), (x - z.x - z.w).abs() < 2.0 * m && (y - z.y - z.h).abs() < 2.0 * m))
            })
        };
        let mut over = None;
        if edit {
            if resp.drag_started() {
                let o = ctx.input(|i| i.pointer.press_origin()).map(back);
                self.drag_zone = o.and_then(|(x, y)| hit(&self.cfg, x, y));
            }
            if let (true, Some((id, size))) = (resp.dragged(), &self.drag_zone) {
                let d = resp.drag_delta() / s;
                if let Some(z) = self.cfg.zones.get_mut(id) {
                    if *size {
                        z.w = (z.w + d.x).clamp(0.02, (1.0 - z.x).max(0.02));
                        z.h = (z.h + d.y).clamp(0.02, (0.6 - z.y).max(0.02));
                    } else {
                        z.x = (z.x + d.x).clamp(0.0, (1.0 - z.w).max(0.0));
                        z.y = (z.y + d.y).clamp(0.0, (0.6 - z.h).max(0.0));
                    }
                }
            }
            if resp.drag_stopped() {
                self.drag_zone = None;
            }
            over = self.drag_zone.clone().or_else(|| resp.hover_pos().map(back).and_then(|(x, y)| hit(&self.cfg, x, y)));
            if let Some((id, size)) = &over {
                ctx.set_cursor_icon(if *size { CursorIcon::ResizeNwSe } else if self.drag_zone.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab });
                if self.drag_zone.is_none() {
                    resp.clone().on_hover_text_at_pointer(self.cfg.zones[id].name(id));
                }
            }
        }
        for (id, z) in self.cfg.lit() {
            let h = anim(ctx, Id::unique(("zone", id)), over.as_ref().is_some_and(|o| o.0 == *id));
            let zr = Rect::from_min_max(at(z.x, z.y), at(z.x + z.w, z.y + z.h)).expand(6.0);
            let c = Color32::from_gray(120).lerp_to_gamma(Color32::WHITE, h).gamma_multiply(fade);
            p.rect_stroke(zr, 9.0, Stroke::new(1.0 + 0.5 * h, c), StrokeKind::Outside);
            p.circle(zr.max - vec2(3.0, 3.0), 4.5 + 1.5 * h, c, Stroke::new(2.0, STAGE.gamma_multiply(fade)));
        }
    }

    fn edit_layer(&mut self, ui: &Ui, p: &Painter, resp: &Response, s: f32, at: &dyn Fn(f32, f32) -> Pos2, back: &dyn Fn(Pos2) -> (f32, f32)) {
        let i = self.cur();
        let Some(l) = self.cfg.profiles[i].layers.get_mut(self.sel) else { return };
        let ptr = resp.interact_pointer_pos().map(back);
        if l.effect == Effect::Paint {
            let Some((x, y)) = ptr.or_else(|| resp.hover_pos().map(back)) else { return };
            let Some(d) = self.leds.iter().find(|d| (d.x - x).abs() <= d.w / 2.0 && (d.y - y).abs() <= d.h / 2.0) else { return };
            p.rect_stroke(Rect::from_center_size(at(d.x, d.y), vec2(d.w, d.h) * s), 4.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
            let (a, b) = ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
            if ptr.is_some() && a {
                l.paint.insert(d.id.clone(), self.brush);
            } else if resp.hovered() && b {
                l.paint.remove(&d.id);
            }
        } else if has_center(l.effect) && !self.leds.is_empty() {
            if let (true, Some((x, y))) = (resp.dragged() || resp.clicked(), ptr) {
                l.cx = x.clamp(0.0, 1.0);
                l.cy = y.clamp(0.0, 0.6);
            }
            let c = at(l.cx, l.cy);
            let c = pos2(glide(ui.ctx(), Id::unique("centre-x"), c.x), glide(ui.ctx(), Id::unique("centre-y"), c.y));
            let near = anim(ui.ctx(), Id::unique("centre"), resp.dragged() || resp.hover_pos().is_some_and(|q| q.distance(c) < 16.0));
            p.circle_stroke(c, 7.0 + 3.0 * near, Stroke::new(4.0, Color32::from_black_alpha(170)));
            p.circle_stroke(c, 7.0 + 3.0 * near, Stroke::new(1.75, Color32::WHITE));
        }
    }
}
