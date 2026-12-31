//! Apparence : panneaux gris neutres, et pour seule couleur la lumière des LED.
use eframe::egui::*;
use prisme::layout::Led;
use prisme::model::Rgb;

/// Fond de la fenêtre, scène, cartes posées dessus, puis composants.
pub const BG: Color32 = Color32::from_rgb(0x15, 0x16, 0x18);
pub const STAGE: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0b);
pub const PLATE: Color32 = Color32::from_rgb(0x19, 0x1a, 0x1b);
pub const LINE: Color32 = Color32::from_rgb(0x15, 0x16, 0x18);
pub const PANEL: Color32 = Color32::from_rgb(0x20, 0x21, 0x24);
pub const RAISED: Color32 = Color32::from_rgb(0x2e, 0x30, 0x34);
pub const HOVER: Color32 = Color32::from_rgb(0x3b, 0x3e, 0x43);
pub const TEXT: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xee);
pub const DIM: Color32 = Color32::from_rgb(0xa2, 0xa5, 0xa9);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0xb4, 0x54);
pub const GOOD: Color32 = Color32::from_rgb(0x5f, 0xd0, 0x8a);
/// Espace entre les cartes, et arrondi des cartes.
pub const GAP: f32 = 12.0;
pub const ROUND: u8 = 14;

/// Icônes de la police livrée avec Windows 10 et 11.
pub mod icon {
    pub const DELETE: &str = "\u{E74D}";
    pub const COPY: &str = "\u{E8C8}";
    pub const SHOW: &str = "\u{E7B3}";
    pub const HIDE: &str = "\u{ED1A}";
    pub const UNDO: &str = "\u{E7A7}";
    pub const REDO: &str = "\u{E7A6}";
    pub const GRIP: &str = "\u{E76F}";
    pub const CLOSE: &str = "\u{E8BB}";
    pub const LIGHT: &str = "\u{E706}";
    pub const KEYS: &str = "\u{E765}";
    pub const SCREEN: &str = "\u{E7F4}";
    pub const GEAR: &str = "\u{E713}";
    pub const SWAP: &str = "\u{E8AB}";
    pub const DICE: &str = "\u{E8B1}";
    pub const COLOR: &str = "\u{E790}";
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}
pub fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
/// Lumière qui s'ajoute à ce qui est dessous.
pub fn add(c: [f32; 3], k: f32) -> Color32 {
    let [r, g, b] = c.map(|v| (v * k * 255.0).clamp(0.0, 255.0) as u8);
    Color32::from_rgba_premultiplied(r, g, b, 0)
}

pub fn install(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let mut load = |name: &str, file: &str, weight: Option<f32>| {
        let Ok(b) = std::fs::read(format!("C:/Windows/Fonts/{file}")) else { return false };
        let mut d = FontData::from_owned(b);
        if let Some(w) = weight {
            d.tweak.coords = epaint::text::VariationCoords::new([(b"wght", w)]);
        }
        f.font_data.insert(name.into(), std::sync::Arc::new(d));
        true
    };
    // polices de Windows, absentes d'un système réduit : chaque famille garde un repli
    let main = (load("ui", "SegUIVar.ttf", Some(400.0)) && load("ui-bold", "SegUIVar.ttf", Some(620.0))) || (load("ui", "segoeui.ttf", None) && load("ui-bold", "seguisb.ttf", None));
    let segoe = load("segoe", "segoeui.ttf", None);
    let ico = load("icons", "SegoeIcons.ttf", None) || load("icons", "segmdl2.ttf", None);
    // en dernier recours : symboles et émojis dans les noms choisis par l'utilisateur
    let symbols = load("symboles", "seguisym.ttf", None);
    let base = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let family = |first: Option<&str>| {
        let extra = segoe.then(|| "segoe".to_string());
        first.map(String::from).into_iter().chain(extra).chain(base.iter().cloned()).chain(symbols.then(|| "symboles".to_string())).collect::<Vec<_>>()
    };
    f.families.insert(FontFamily::Proportional, family(main.then_some("ui")));
    f.families.insert(FontFamily::Name("bold".into()), family(main.then_some("ui-bold")));
    f.families.insert(FontFamily::Name("icons".into()), family(ico.then_some("icons")));
    if symbols {
        f.families.entry(FontFamily::Monospace).or_default().push("symboles".into());
    }
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        use TextStyle::*;
        // « 0,25 » en français, « 0.25 » en anglais
        s.number_formatter = style::NumberFormatter::new(|v, d| prisme::lang::num(emath::format_with_decimals_in_range(v, d)));
        s.text_styles = [(Heading, bold(18.0)), (Body, font(14.0)), (Button, font(14.0)), (Small, font(12.0)), (Monospace, FontId::monospace(13.0))].into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 18.0;
        s.spacing.slider_width = 112.0;
        s.spacing.slider_rail_height = 4.0;
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.scroll = style::ScrollStyle::floating();
        let v = &mut s.visuals;
        v.slider_trailing_fill = true;
        v.selection.bg_fill = Color32::from_gray(200);
        v.selection.stroke = Stroke::new(1.0, ink(Color32::from_gray(200)));
        v.handle_shape = style::HandleShape::Circle;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = LINE;
        v.window_stroke = Stroke::new(1.0, RAISED);
        v.window_corner_radius = CornerRadius::same(18);
        v.menu_corner_radius = CornerRadius::same(10);
        v.popup_shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(110) };
        v.window_shadow = Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(140) };
        v.error_fg_color = WARN;
        for (w, bg, fg) in [
            (&mut v.widgets.noninteractive, PANEL, TEXT),
            (&mut v.widgets.inactive, RAISED, TEXT),
            (&mut v.widgets.hovered, HOVER, Color32::WHITE),
            (&mut v.widgets.active, Color32::from_rgb(0x50, 0x53, 0x56), Color32::WHITE),
            (&mut v.widgets.open, HOVER, TEXT),
        ] {
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.fg_stroke = Stroke::new(1.0, fg);
            w.bg_stroke = Stroke::NONE;
            w.corner_radius = CornerRadius::same(8);
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, RAISED);
        // le focus clavier doit rester visible
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x74, 0x77, 0x7a));
    });
}

// ---------------------------------------------------------------- Mouvement

/// Durée de base des animations ; 0 si l'utilisateur ou Windows les a coupées.
pub fn motion(ctx: &Context) -> f32 {
    ctx.global_style().animation_time
}
/// Transition douce entre 0 et 1.
pub fn anim(ctx: &Context, id: Id, on: bool) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, motion(ctx), emath::easing::cubic_out)
}
/// Valeur qui rejoint sa cible en ralentissant, et peut changer de cible en route.
pub fn glide(ctx: &Context, id: Id, target: f32) -> f32 {
    let (dt, pass) = (ctx.input(|i| i.stable_dt).min(0.05), ctx.cumulative_pass_nr());
    let last: Option<(f32, u64)> = ctx.data(|d| d.get_temp(id));
    let v = match last {
        // absente de l'image précédente : elle réapparaît en place au lieu de traverser l'écran
        Some((v, p)) if motion(ctx) > 0.0 && pass.saturating_sub(p) <= 2 => {
            let v = v + (target - v) * (1.0 - (-dt * 20.0).exp());
            if (v - target).abs() < 0.3 { target } else { v }
        }
        _ => target,
    };
    ctx.data_mut(|d| d.insert_temp(id, (v, pass)));
    if v != target {
        ctx.request_repaint();
    }
    v
}

/// Secondes depuis que `id` est à l'écran ; repart de zéro s'il avait disparu. Infini si les animations sont coupées.
pub fn age(ctx: &Context, id: Id) -> f32 {
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let last: Option<(f64, u64)> = ctx.data(|d| d.get_temp(id.with("age")));
    let start = last.filter(|(_, p)| pass.saturating_sub(*p) <= 2).map_or(now, |l| l.0);
    ctx.data_mut(|d| d.insert_temp(id.with("age"), (start, pass)));
    if motion(ctx) <= 0.0 {
        return f32::INFINITY;
    }
    let t = (now - start) as f32;
    if t < 0.8 {
        ctx.request_repaint();
    }
    t
}
/// Avancée d'une arrivée, de 0 à 1, après un délai.
pub fn ease(age: f32, delay: f32, time: f32) -> f32 {
    emath::easing::cubic_out(((age - delay) / time).clamp(0.0, 1.0))
}

// ---------------------------------------------------------------- Lumière

pub const COLS: usize = 24;

/// Lumière des LED qui déborde sur la fenêtre, lissée pour ne jamais clignoter.
#[derive(Clone)]
pub struct Light {
    pub below: [[f32; 3]; COLS],
    mean: [f32; 3],
}
impl Default for Light {
    fn default() -> Self {
        Light { below: [[0.0; 3]; COLS], mean: [0.0; 3] }
    }
}
impl Light {
    pub fn update(&mut self, leds: &[Led], frame: &[Rgb], dt: f32) {
        let mut n = Light::default();
        let mut w = Light::default();
        if leds.len() == frame.len() {
            for (l, c) in leds.iter().zip(frame) {
                let c = c.map(|v| v as f32 / 255.0);
                let put = |s: &mut [f32; 3], t: &mut [f32; 3], k: f32| {
                    for i in 0..3 {
                        s[i] += c[i] * k;
                    }
                    t[0] += k;
                };
                for i in 0..COLS {
                    let d = (i as f32 + 0.5) / COLS as f32 - l.x;
                    put(&mut n.below[i], &mut w.below[i], (-(d * 9.0).powi(2) - (0.6 - l.y) * 5.0).exp());
                }
                let sat = c.iter().fold(0.0f32, |a, b| a.max(*b)) - c.iter().fold(1.0f32, |a, b| a.min(*b));
                put(&mut n.mean, &mut w.mean, 0.02 + sat * sat);
            }
        }
        let k = 1.0 - (-dt * 5.0).exp();
        let mix = |a: &mut [f32; 3], b: &[f32; 3], w: f32| {
            for i in 0..3 {
                a[i] += (b[i] / w.max(0.35) - a[i]) * k;
            }
        };
        self.below.iter_mut().zip(n.below.iter().zip(&w.below)).for_each(|(a, (b, w))| mix(a, b, w[0]));
        mix(&mut self.mean, &n.mean, w.mean[0]);
    }
    /// Accent de l'interface : la teinte de l'éclairage, à une clarté toujours lisible.
    pub fn accent(&self) -> Color32 {
        let m = self.mean;
        let (hi, lo) = (m.iter().fold(0.0f32, |a, b| a.max(*b)), m.iter().fold(1.0f32, |a, b| a.min(*b)));
        if hi < 0.02 {
            return Color32::from_gray(200);
        }
        let sat = ((hi - lo) / hi).min(0.72);
        let c = m.map(|v| {
            let t = if hi > lo { (v - lo) / (hi - lo) } else { 1.0 };
            0.95 * (1.0 - sat + sat * t)
        });
        let c = Rgba::from_rgb(c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2));
        // les teintes sombres (bleu, violet) sont éclaircies jusqu'à rester lisibles sur les panneaux
        let lum = 0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b();
        let t = ((0.23 - lum) / (1.0 - lum)).max(0.0);
        (c * (1.0 - t) + Rgba::WHITE * t).into()
    }
}

pub fn luminance(c: Color32) -> f32 {
    let r = Rgba::from(c);
    0.2126 * r.r() + 0.7152 * r.g() + 0.0722 * r.b()
}
/// Texte lisible sur un fond donné.
pub fn ink(bg: Color32) -> Color32 {
    if luminance(bg) > 0.19 { Color32::from_rgb(0x12, 0x12, 0x13) } else { Color32::WHITE }
}
pub fn accent(ctx: &Context) -> Color32 {
    ctx.data(|d| d.get_temp(Id::unique("accent"))).unwrap_or(Color32::from_gray(200))
}
pub fn set_accent(ctx: &Context, c: Color32) {
    let old = accent(ctx);
    let far = (0..3).any(|i| old[i].abs_diff(c[i]) > 2);
    if far {
        ctx.data_mut(|d| d.insert_temp(Id::unique("accent"), c));
        ctx.global_style_mut(|s| {
            s.visuals.selection.bg_fill = c;
            s.visuals.selection.stroke = Stroke::new(1.0, ink(c));
        });
    }
}

type Sky = std::sync::Arc<([[f32; 3]; COLS], Rect)>;
/// Partage la lumière du moment avec toutes les cartes de la fenêtre.
pub fn set_sky(ctx: &Context, l: &Light, full: Rect) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("ciel"), Sky::new((l.below, full))));
}
/// Lumière qui tombe sur une surface, selon sa place dans la fenêtre.
fn falling(ctx: &Context, r: Rect) -> Option<Vec<[f32; 3]>> {
    let s: Sky = ctx.data(|d| d.get_temp(Id::unique("ciel")))?;
    let (c, full) = (&s.0, s.1);
    Some((0..13).map(|i| {
        let x = ((lerp(r.x_range(), i as f32 / 12.0) - full.left()) / full.width()).clamp(0.0, 1.0) * (COLS - 1) as f32;
        let (a, b) = (c[x as usize], c[(x as usize + 1).min(COLS - 1)]);
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * x.fract())
    }).collect())
}
/// Une surface éclairée par les LED : un voile de couleur en haut, et l'arête qui accroche la lumière.
pub fn lit(ctx: &Context, r: Rect, round: u8, fill: Color32) -> Shape {
    let mut v = vec![Shape::rect_filled(r, round, fill), Shape::rect_stroke(r, round, Stroke::new(1.0, Color32::from_white_alpha(9)), StrokeKind::Inside)];
    if let Some(c) = falling(ctx, r) {
        let edge = Rect::from_min_size(r.min, vec2(r.width(), r.height().min(90.0))).shrink2(vec2(round as f32 * 0.5, 0.0));
        v.push(Shape::mesh(spill_mesh(edge, &c, 0.10)));
        let mut m = Mesh::default();
        let line = r.shrink2(vec2(round as f32, 0.0));
        for (i, c) in c.iter().enumerate() {
            let t = i as f32 / 12.0;
            let k = (t.min(1.0 - t) * 4.0).min(1.0);
            let x = lerp(line.x_range(), t);
            m.colored_vertex(pos2(x, r.top()), add(*c, 0.62 * k));
            m.colored_vertex(pos2(x, r.top() + 1.0), add(*c, 0.62 * k));
            if i > 0 {
                let b = i as u32 * 2;
                m.add_triangle(b - 2, b - 1, b);
                m.add_triangle(b - 1, b, b + 1);
            }
        }
        v.push(Shape::mesh(m));
    }
    Shape::Vec(v)
}

/// Lumière qui s'éteint en descendant, et sur les côtés.
pub fn spill(p: &Painter, r: Rect, c: &[[f32; 3]], k: f32) {
    p.add(spill_mesh(r, c, k));
}
fn spill_mesh(r: Rect, c: &[[f32; 3]], k: f32) -> Mesh {
    let mut m = Mesh::default();
    let n = c.len();
    for (i, c) in c.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let edge = (t.min(1.0 - t) * 5.0).min(1.0);
        let k = k * edge * edge * (3.0 - 2.0 * edge);
        for (d, a) in [(0.0, 1.0), (0.2, 0.62), (0.45, 0.28), (0.7, 0.09), (1.0, 0.0)] {
            m.colored_vertex(pos2(lerp(r.x_range(), t), lerp(r.y_range(), d)), add(*c, k * a));
        }
        if i > 0 {
            let b = i as u32 * 5;
            for j in 0..4 {
                m.add_triangle(b + j - 5, b + j - 4, b + j);
                m.add_triangle(b + j - 4, b + j, b + j + 1);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme::{layout, model::Config};
    #[test]
    fn accent_toujours_lisible() {
        let leds = layout::build(&Config::default());
        for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [0, 0, 0], [3, 0, 9], [255, 0, 255], [40, 30, 0]] {
            let mut l = Light::default();
            for _ in 0..400 {
                l.update(&leds, &vec![c; leds.len()], 0.05);
            }
            let a = l.accent();
            let contrast = |x: Color32, y: Color32| {
                let (x, y) = (luminance(x) + 0.05, luminance(y) + 0.05);
                x.max(y) / x.min(y)
            };
            assert!(contrast(a, PANEL) > 3.0, "{c:?} {a:?} sur le panneau : {}", contrast(a, PANEL));
            assert!(contrast(a, ink(a)) > 4.5, "{c:?} {a:?} texte : {}", contrast(a, ink(a)));
        }
    }
    #[test]
    fn lumiere_bornee_et_sans_clignotement() {
        let leds = layout::build(&Config::default());
        let mut l = Light::default();
        let mut last = l.accent();
        for i in 0..200 {
            let on = if i % 2 == 0 { [255; 3] } else { [255, 0, 0] };
            l.update(&leds, &vec![on; leds.len()], 0.033);
            assert!(l.below.iter().flatten().all(|v| (0.0..=1.01).contains(v)));
            let a = l.accent();
            if i > 60 {
                assert!((0..3).all(|k| a[k].abs_diff(last[k]) < 40), "{last:?} {a:?}");
            }
            last = a;
        }
        l.update(&leds, &[], 0.033);
    }
}
