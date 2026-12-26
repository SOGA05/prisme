//! Dessin de l'image envoyée à un écran. L'aperçu de l'interface utilise le même code.
use super::*;
use crate::layout::Led;
use ab_glyph::{Font, FontVec, PxScale, ScaleFont, VariableFont};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    /// Rouge, vert, bleu ; ligne par ligne.
    pub px: Vec<u8>,
}
impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas { w, h, px: vec![0; (w * h * 3) as usize] }
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if (self.w, self.h) != (w, h) {
            *self = Canvas::new(w, h);
        }
    }
    #[inline]
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || a <= 0.0 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 3) as usize;
        let a = (a.min(1.0) * 256.0) as u32;
        for k in 0..3 {
            let b = self.px[i + k] as u32;
            self.px[i + k] = ((c[k] as u32 * a + b * (256 - a)) >> 8) as u8;
        }
    }
    fn fill(&mut self, f: impl Fn(u32, u32) -> Rgb) {
        let w = self.w;
        for (y, line) in self.px.chunks_exact_mut((w * 3) as usize).enumerate() {
            for (x, p) in line.chunks_exact_mut(3).enumerate() {
                p.copy_from_slice(&f(x as u32, y as u32));
            }
        }
    }
    /// Peint les pixels d'un cadre dont `d` donne la distance signée au bord (négative à l'intérieur).
    fn shape(&mut self, b: [f32; 4], c: Rgb, alpha: f32, d: impl Fn(f32, f32) -> f32) {
        let (x0, y0) = (b[0].floor().max(0.0) as i32, b[1].floor().max(0.0) as i32);
        let (x1, y1) = (b[2].ceil().min(self.w as f32) as i32, b[3].ceil().min(self.h as f32) as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                let a = (0.5 - d(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                self.blend(x, y, c, a * alpha);
            }
        }
    }
}

const GRID: (usize, usize) = (24, 14);

#[derive(Default)]
pub struct Painter {
    fonts: Option<[Option<FontVec>; 2]>,
}
fn load(weight: f32) -> Option<FontVec> {
    let read = |f: &str| std::fs::read(format!("C:/Windows/Fonts/{f}")).ok().and_then(|b| FontVec::try_from_vec(b).ok());
    if let Some(mut f) = read("bahnschrift.ttf") {
        f.set_variation(b"wght", weight);
        return Some(f);
    }
    read("segoeui.ttf").or_else(|| read("arial.ttf"))
}

impl Painter {
    /// Texte centré ; renvoie sa largeur. Réduit pour tenir dans `room`.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, c: &mut Canvas, s: &str, cx: f32, cy: f32, size: f32, col: Rgb, alpha: f32, bold: bool, align: f32, room: f32) -> f32 {
        let fonts = self.fonts.get_or_insert_with(|| [load(400.0), load(600.0)]);
        let Some(f) = &fonts[bold as usize] else { return 0.0 };
        let width = |px: f32| {
            let sf = f.as_scaled(PxScale::from(px));
            s.chars().map(|ch| sf.h_advance(f.glyph_id(ch))).sum::<f32>()
        };
        let mut size = size.max(5.0);
        let mut w = width(size);
        if w > room && w > 0.0 {
            size = (size * room / w).max(4.0);
            w = width(size);
        }
        let sf = f.as_scaled(PxScale::from(size));
        // centré sur la hauteur des chiffres : plus juste à l'œil que la hauteur de ligne
        let cap = f.outline_glyph(f.glyph_id('0').with_scale(size)).map_or(size * 0.7, |g| -g.px_bounds().min.y);
        let (mut x, y) = (cx - w * align, cy + cap / 2.0);
        for ch in s.chars() {
            let id = f.glyph_id(ch);
            if let Some(g) = f.outline_glyph(id.with_scale_and_position(size, ab_glyph::point(x, y))) {
                let b = g.px_bounds();
                g.draw(|gx, gy, a| c.blend(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, col, a * alpha));
            }
            x += sf.h_advance(id);
        }
        w
    }

    fn background(&mut self, c: &mut Canvas, s: &Screen, media: Option<&Canvas>, lights: &[Rgb]) {
        let (w, h) = (c.w as f32, c.h as f32);
        match s.back {
            Back::Media => match media {
                Some(m) if (m.w, m.h) == (c.w, c.h) => c.px.copy_from_slice(&m.px),
                _ => c.px.fill(0),
            },
            Back::Color => {
                let k = s.palette[0].color;
                c.fill(|_, _| k);
            }
            Back::Gradient => {
                let ramp: Vec<Rgb> = (0..=255).map(|i| sample(&s.palette, i as f32 / 255.0)).collect();
                let (sin, cos) = s.angle.to_radians().sin_cos();
                let reach = (cos.abs() * w + sin.abs() * h).max(1.0);
                c.fill(|x, y| {
                    let t = ((x as f32 - w / 2.0) * cos + (y as f32 - h / 2.0) * sin) / reach + 0.5;
                    ramp[(t.clamp(0.0, 1.0) * 255.0) as usize]
                });
            }
            Back::Lights if lights.len() == GRID.0 * GRID.1 => {
                let at = |x: usize, y: usize| lights[y.min(GRID.1 - 1) * GRID.0 + x.min(GRID.0 - 1)];
                c.fill(|x, y| {
                    let (fx, fy) = (((x as f32 + 0.5) / w * GRID.0 as f32 - 0.5).max(0.0), ((y as f32 + 0.5) / h * GRID.1 as f32 - 0.5).max(0.0));
                    let (ix, iy, tx, ty) = (fx as usize, fy as usize, fx.fract(), fy.fract());
                    let (a, b, d, e) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
                    std::array::from_fn(|k| {
                        let l = |p: u8, q: u8, t: f32| p as f32 + (q as f32 - p as f32) * t;
                        let (u, v) = (l(a[k], b[k], tx), l(d[k], e[k], tx));
                        (u + (v - u) * ty) as u8
                    })
                });
            }
            Back::Lights => c.px.fill(0),
        }
    }

    /// Dessine tout l'écran. `lights` vient de [`light_grid`].
    pub fn draw(&mut self, c: &mut Canvas, s: &Screen, live: &Live, media: Option<&Canvas>, lights: &[Rgb]) {
        self.background(c, s, media, lights);
        for w in &s.widgets {
            self.widget(c, w, live);
        }
        if s.brightness < 1.0 {
            let k = (s.brightness * 256.0) as u32;
            c.px.iter_mut().for_each(|v| *v = ((*v as u32 * k) >> 8) as u8);
        }
    }

    fn widget(&mut self, c: &mut Canvas, w: &Widget, live: &Live) {
        let (value, level) = live.read(w);
        let b = bounds(w, c.w, c.h, value.chars().count());
        let (cx, cy, size) = (w.x * c.w as f32, w.y * c.h as f32, w.size * c.w.min(c.h) as f32);
        let room = c.w as f32 * 0.98;
        let label = if w.label && w.info.is_level() { w.info.short() } else { "" };
        match w.look {
            Look::Text if label.is_empty() => {
                self.text(c, &value, cx, cy, size, w.color, 1.0, true, 0.5, room);
            }
            Look::Text => {
                self.text(c, label, cx, cy - size * 0.42, size * 0.34, w.color, 0.65, false, 0.5, room);
                self.text(c, &value, cx, cy + size * 0.16, size * 0.82, w.color, 1.0, true, 0.5, room);
            }
            Look::Ring => {
                let (r, th) = (size * 0.44, size * 0.075);
                // trois quarts de tour, ouvert vers le bas
                const OPEN: f32 = std::f32::consts::FRAC_PI_4;
                let arc = move |to: f32| {
                    move |x: f32, y: f32| {
                        let (dx, dy) = (x - cx, y - cy);
                        // 0 en bas, dans le sens des aiguilles d'une montre
                        let a = (-dx).atan2(dy).rem_euclid(std::f32::consts::TAU).clamp(OPEN, to);
                        let ring = (dx.hypot(dy) - r).abs() - th / 2.0;
                        // bouts arrondis : distance au point extrême de l'arc
                        let raw = (-dx).atan2(dy).rem_euclid(std::f32::consts::TAU);
                        if raw >= OPEN && raw <= to { ring } else {
                            let end = |a: f32| (dx + a.sin() * r).hypot(dy - a.cos() * r) - th / 2.0;
                            end(a).min(end(OPEN)).min(end(to))
                        }
                    }
                };
                let full = std::f32::consts::TAU - OPEN;
                c.shape(b, w.color, 0.18, arc(full));
                if level > 0.005 {
                    c.shape(b, w.color, 1.0, arc(OPEN + (full - OPEN) * level));
                }
                self.text(c, &value, cx, cy, size * 0.24, w.color, 1.0, true, 0.5, r * 1.6);
                self.text(c, label, cx, cy + r * 0.82, size * 0.11, w.color, 0.7, false, 0.5, r);
            }
            Look::Bar => {
                let th = size * 0.26;
                let y = cy + size * 0.3;
                let bar = |to: f32| {
                    let (x0, x1) = (b[0] + th / 2.0, (b[0] + th / 2.0).max(to - th / 2.0));
                    move |x: f32, py: f32| (x - x.clamp(x0, x1)).hypot(py - y) - th / 2.0
                };
                c.shape(b, w.color, 0.18, bar(b[2]));
                if level > 0.005 {
                    c.shape(b, w.color, 1.0, bar(b[0] + (b[2] - b[0]) * level));
                }
                self.text(c, label, b[0], cy - size * 0.2, size * 0.5, w.color, 0.75, false, 0.0, room / 2.0);
                self.text(c, &value, b[2], cy - size * 0.2, size * 0.5, w.color, 1.0, true, 1.0, room / 2.0);
            }
        }
    }

    /// Aperçu des infos qu'un écran TRYX superpose lui-même à son média.
    pub fn panel(&mut self, c: &mut Canvas, infos: &[Info], color: Rgb, live: &Live) {
        let k = c.h as f32 / 1080.0;
        for (i, info) in infos.iter().enumerate() {
            let (value, _) = live.read(&Widget { info: *info, ..Default::default() });
            let (x, y) = (60.0 * k, (tryx::row(i, infos.len()) as f32 + 70.0) * k);
            let title = if *info == Info::Time { live.date.clone() } else { tryx::metric(*info).title.to_string() };
            self.text(c, &title, x + 4.0 * k, y - 85.0 * k, 34.0 * k, color, 1.0, false, 0.0, 2000.0);
            self.text(c, &value, x, y + 10.0 * k, 170.0 * k, color, 1.0, false, 0.0, 2000.0);
        }
    }
}

/// Cadre d'un élément, en pixels ; sert au dessin et à la souris.
pub fn bounds(w: &Widget, cw: u32, ch: u32, chars: usize) -> [f32; 4] {
    let (cx, cy, size) = (w.x * cw as f32, w.y * ch as f32, w.size * cw.min(ch) as f32);
    let (hw, hh) = match w.look {
        Look::Text => ((chars.max(1) as f32 * size * 0.27).min(cw as f32 * 0.49), size * 0.5),
        Look::Ring => (size * 0.5, size * 0.5),
        Look::Bar => ((size * 3.2).min(cw as f32 * 0.44), size * 0.5),
    };
    [cx - hw, cy - hh, cx + hw, cy + hh]
}

/// Étale la lumière des LED sur une grille floue qui couvre tout l'écran.
pub fn light_grid(leds: &[Led], frame: &[Rgb]) -> Vec<Rgb> {
    if leds.is_empty() || leds.len() != frame.len() {
        return vec![];
    }
    let (mut x0, mut x1, mut y0, mut y1) = (1.0f32, 0.0f32, 1.0f32, 0.0f32);
    for l in leds {
        (x0, x1, y0, y1) = (x0.min(l.x), x1.max(l.x), y0.min(l.y), y1.max(l.y));
    }
    let (w, h) = ((x1 - x0).max(0.05), (y1 - y0).max(0.05));
    let mut out = Vec::with_capacity(GRID.0 * GRID.1);
    for gy in 0..GRID.1 {
        for gx in 0..GRID.0 {
            let (px, py) = ((gx as f32 + 0.5) / GRID.0 as f32, (gy as f32 + 0.5) / GRID.1 as f32);
            let (mut s, mut k) = ([0.0f32; 3], 1e-6f32);
            for (l, c) in leds.iter().zip(frame) {
                let d = ((l.x - x0) / w - px).powi(2) + ((l.y - y0) / h - py).powi(2);
                let g = 1.0 / (d + 0.004).powi(2);
                k += g;
                (0..3).for_each(|i| s[i] += c[i] as f32 * g);
            }
            out.push(s.map(|v| (v / k) as u8));
        }
    }
    out
}

pub fn sample(p: &[Stop], x: f32) -> Rgb {
    let mut s = p.to_vec();
    s.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let Some(f) = s.first() else { return [0; 3] };
    if x <= f.pos {
        return f.color;
    }
    for w in s.windows(2) {
        if x <= w[1].pos {
            let t = (x - w[0].pos) / (w[1].pos - w[0].pos).max(1e-6);
            return std::array::from_fn(|i| (w[0].color[i] as f32 + (w[1].color[i] as f32 - w[0].color[i] as f32) * t) as u8);
        }
    }
    s[s.len() - 1].color
}

#[cfg(test)]
mod tests {
    use super::*;
    fn live() -> Live {
        Live { time: "12:34".into(), date: "sam. 26 déc.".into(), cpu: 0.5, ram: 1.0, gpu: Some(0.0), temp: Some(60.0) }
    }
    #[test]
    fn toutes_les_mises_en_page_a_toutes_les_tailles() {
        let mut p = Painter::default();
        for (w, h) in [(240, 240), (320, 240), (1920, 462), (462, 1920), (1, 1), (3, 900)] {
            let mut c = Canvas::new(w, h);
            for back in Back::ALL {
                for (_, widgets) in layouts() {
                    let s = Screen { back: *back, widgets, ..Default::default() };
                    p.draw(&mut c, &s, &live(), None, &[]);
                    assert_eq!(c.px.len(), (w * h * 3) as usize);
                }
            }
        }
    }
    #[test]
    fn fond_et_luminosite() {
        let mut c = Canvas::new(8, 8);
        let s = Screen { back: Back::Color, palette: crate::model::stops(&[(0.0, 0xc86432)]), widgets: vec![], brightness: 0.5, ..Default::default() };
        Painter::default().draw(&mut c, &s, &live(), None, &[]);
        assert_eq!(&c.px[..3], &[100, 50, 25]);
    }
    #[test]
    fn anneau_proportionnel() {
        // plus la mesure monte, plus l'anneau est rempli ; à gauche d'abord
        let mut lit = vec![];
        for cpu in [0.0, 0.25, 0.5, 1.0] {
            let mut c = Canvas::new(200, 200);
            let w = Widget { info: Info::Cpu, look: Look::Ring, size: 1.0, label: false, ..Default::default() };
            let s = Screen { back: Back::Color, palette: crate::model::stops(&[(0.0, 0)]), widgets: vec![w], ..Default::default() };
            Painter::default().draw(&mut c, &s, &Live { cpu, ..live() }, None, &[]);
            let bright = |x0: usize, x1: usize| (0..200).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| {
                let r = (*x as f32 - 100.0).hypot(*y as f32 - 100.0);
                r > 78.0 && c.px[(y * 200 + x) * 3] > 200
            }).count();
            lit.push((bright(0, 100), bright(100, 200)));
        }
        assert_eq!(lit[0], (0, 0));
        assert!(lit[1].0 > 300 && lit[1].1 == 0, "{lit:?}");
        assert!(lit[2].0 > lit[1].0 && lit[2].1 < 120, "{lit:?}");
        assert!(lit[3].1 > lit[2].1 + 500, "{lit:?}");
    }
    #[test]
    fn lumieres_reprises() {
        let cfg = crate::model::Config::default();
        let leds = crate::layout::build(&cfg);
        let g = light_grid(&leds, &vec![[10, 200, 30]; leds.len()]);
        assert_eq!(g.len(), GRID.0 * GRID.1);
        assert!(g.iter().all(|c| c[1] >= 198 && c[0] <= 10));
        assert!(light_grid(&leds, &[]).is_empty());
    }
}
