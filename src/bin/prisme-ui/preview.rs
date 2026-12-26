//! Aperçus animés : le même moteur de rendu que les LED, sur une grille miniature.
use crate::theme::c32;
use eframe::egui::*;
use prisme::layout::Led;
use prisme::model::*;
use prisme::render::*;
use std::collections::HashMap;

const COLS: usize = 25;
const ROWS: usize = 9;
const STEP: f64 = 1.0 / 24.0;
/// Frappes imaginaires (rangée, colonne), toujours dans le même ordre.
const KEYS: [(usize, usize); 8] = [(4, 6), (2, 17), (6, 12), (3, 3), (5, 21), (1, 9), (7, 16), (4, 13)];

struct Preview {
    r: Renderer,
    layers: Vec<Layer>,
    at: f64,
    cells: Vec<[f32; 3]>,
    pass: u64,
    tex: Option<TextureHandle>,
    drawn: f64,
}
#[derive(Default)]
pub struct Previews {
    all: HashMap<String, Preview>,
    inp: Inputs,
    time: f64,
}

/// Touche du clavier (6 rangées sur 17) qui couvre une case.
fn key_at(r: usize, c: usize) -> u16 {
    (r * 6 / ROWS * 21 + c * 17 / COLS) as u16
}
fn grid() -> Vec<Led> {
    (0..COLS * ROWS)
        .map(|i| {
            let (c, r) = (i % COLS, i / COLS);
            let (u, v) = ((c as f32 + 0.5) / COLS as f32, (r as f32 + 0.5) / ROWS as f32);
            // mêmes identifiants que le clavier : une peinture par LED reste reconnaissable
            let key = key_at(r, c);
            Led {
                id: format!("kb:{}:{}", r * 6 / ROWS, c * 17 / COLS), zid: "apercu".into(), kind: Kind::Matrix, zone: 0,
                x: u, y: v * PLANE_H, u, v, w: 1.0 / COLS as f32, h: PLANE_H / ROWS as f32, hw: key, key: Some(key), label: "",
            }
        })
        .collect()
}

impl Previews {
    /// À appeler une fois par image : fait vivre un son, un écran et des frappes imaginaires.
    pub fn tick(&mut self, time: f64) {
        if time - self.time < STEP {
            return;
        }
        // une frappe est neuve si elle date d'après l'image précédente, quelle que soit la cadence
        let since = (time - self.time) as f32;
        self.time = time;
        let t = time as f32;
        let i = &mut self.inp;
        let beat = (1.0 - (t * 1.9).fract()).powi(3);
        for (k, b) in i.bands.iter_mut().enumerate() {
            let k = k as f32 / BANDS as f32;
            *b = (0.35 + 0.3 * (t * 3.1 + k * 9.0).sin() + 0.25 * (t * 5.3 - k * 17.0).sin() + beat * (0.6 - k)).clamp(0.0, 1.0);
        }
        i.vol = 0.35 + 0.5 * beat;
        (i.cpu, i.ram, i.gpu, i.temp) = (0.55 + 0.35 * (t * 0.9).sin(), 0.5, 0.5 + 0.3 * (t * 0.7).cos(), 0.6);
        i.screen = (0..SW * SH)
            .map(|k| {
                let (x, y) = ((k % SW) as f32 / SW as f32, (k / SW) as f32 / SH as f32);
                [0.5 + 0.5 * (x * 4.0 + t).sin(), 0.35 + 0.3 * (y * 5.0 - t * 0.7).sin(), 0.6 + 0.4 * (x * 3.0 - y * 2.0 + t * 0.5).cos()]
            })
            .collect();
        // une frappe toutes les 0,45 s, toujours au même rythme
        let n = (t / 0.45) as u32;
        i.hits = (0..9u32)
            .filter(|k| *k <= n)
            .map(|k| {
                let (r, c) = KEYS[(n - k) as usize % KEYS.len()];
                let age = t - (n - k) as f32 * 0.45;
                Hit { hw: key_at(r, c), age, fresh: age < since }
            })
            .collect();
    }
    /// Oublie les aperçus qui ne sont plus affichés.
    pub fn sweep(&mut self, pass: u64) {
        self.all.retain(|_, p| pass.saturating_sub(p.pass) < 600);
    }
    pub fn colors(&mut self, key: &str, layers: &[Layer], pass: u64) -> &[[f32; 3]] {
        let p = self.all.entry(key.to_string()).or_insert_with(|| Preview { r: Renderer::default(), layers: vec![], at: -1.0, cells: vec![], pass, tex: None, drawn: -1.0 });
        p.pass = pass;
        if p.at < 0.0 || p.layers != layers {
            p.layers = layers.to_vec();
            let free = layers.iter().map(|l| Layer { zones: vec![], ..l.clone() }).collect();
            p.r.set(grid(), &Profile { name: String::new(), layers: free, ..Default::default() }, 0.0);
            // démarrer en plein mouvement plutôt que sur une image vide
            if p.at < 0.0 {
                (0..20).for_each(|_| { p.r.render(0.07, &self.inp); });
            }
            p.at = self.time - STEP;
        }
        if self.time > p.at {
            p.cells = p.r.render((self.time - p.at).clamp(0.0, 0.1) as f32, &self.inp).to_vec();
            p.at = self.time;
        }
        &p.cells
    }
    /// Une petite texture lissée par la carte graphique : arrondie, et presque gratuite.
    pub fn paint(&mut self, p: &Painter, r: Rect, round: u8, key: &str, layers: &[Layer]) {
        let same = self.all.get(key).is_some_and(|x| x.layers == layers);
        self.colors(key, layers, p.ctx().cumulative_pass_nr());
        let x = self.all.get_mut(key).unwrap();
        if x.tex.is_none() || !same || x.drawn != x.at {
            let px = x.cells.iter().map(|c| c32(c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8))).collect();
            let img = ColorImage::new([COLS, ROWS], px);
            match &mut x.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => x.tex = Some(p.ctx().load_texture("apercu", img, TextureOptions::LINEAR)),
            }
            x.drawn = x.at;
        }
        // du centre de la première case au centre de la dernière
        let (u, v) = (0.5 / COLS as f32, 0.5 / ROWS as f32);
        picture(p, x.tex.as_ref().unwrap().id(), r, round, Rect::from_min_max(pos2(u, v), pos2(1.0 - u, 1.0 - v)));
    }
}
/// Image aux coins vraiment arrondis.
pub fn picture(p: &Painter, tex: TextureId, r: Rect, round: u8, uv: Rect) {
    p.add(epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(tex, uv));
}

/// Calques qui montrent un effet à son avantage.
pub fn demo(e: Effect) -> Vec<Layer> {
    let mut l = Layer::new(e);
    l.blend = Blend::Normal;
    match e {
        Effect::Paint => {
            for led in grid() {
                let k = ((led.u * 5.0) as usize + (led.v * 3.0) as usize) % 4;
                l.paint.insert(led.id, [[255, 70, 90], [255, 190, 40], [40, 200, 150], [60, 120, 255]][k]);
            }
        }
        Effect::Gauge => l.p2 = 0.1,
        Effect::Strobe => (l.speed, l.p1) = (0.7, 0.5),
        Effect::Solid => l.palette = stops(&[(0.0, 0xff7a3c)]),
        Effect::Breathing => l.palette = stops(&[(0.0, 0x4d8dff)]),
        Effect::Gradient => l.palette = stops(&[(0.0, 0xff0a78), (0.5, 0x7a1cff), (1.0, 0x00e5ff)]),
        Effect::Script => l.palette = rainbow(),
        _ => {}
    }
    vec![l]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chaque_effet_a_un_apercu_visible() {
        let (mut p, mut time) = (Previews::default(), 0.0);
        for &e in Effect::ALL {
            let (l, mut peak) = (demo(e), 0.0f32);
            for _ in 1..120 {
                time += 0.05;
                p.tick(time);
                for c in p.colors(e.label(), &l, 1).iter().flatten() {
                    assert!(c.is_finite());
                    peak = peak.max(*c);
                }
            }
            assert!(peak > 0.3, "{e:?} : aperçu noir");
        }
        p.sweep(9999);
        assert!(p.all.is_empty());
    }
    #[test]
    fn apercu_suit_les_reglages() {
        let mut p = Previews::default();
        p.tick(1.0);
        let l = |c| vec![Layer { palette: stops(&[(0.0, c)]), zones: vec!["zone absente".into()], ..Layer::new(Effect::Solid) }];
        assert_eq!(p.colors("a", &l(0xff0000), 1)[0], [1.0, 0.0, 0.0]);
        p.tick(1.1);
        assert_eq!(p.colors("a", &l(0x0000ff), 2)[0], [0.0, 0.0, 1.0]);
    }
}
