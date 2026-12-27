//! Moteur de rendu : empile les calques d'un profil et produit une couleur par LED.
use crate::expr::{self, hash, noise, Env, Program, Scratch, V, VARS};
use crate::layout::{Led, KB_COLS};
use crate::model::*;
use std::f32::consts::TAU;

pub const BANDS: usize = 32;
pub const SW: usize = 32;
pub const SH: usize = 18;
/// Hauteur du plan (la largeur vaut 1).
pub const PLANE_H: f32 = 0.6;
/// Au-delà, une frappe n'influence plus rien.
pub const KEY_LIFE: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub hw: u16,
    pub age: f32,
    /// Frappe survenue depuis l'image précédente.
    pub fresh: bool,
}

#[derive(Clone)]
pub struct Inputs {
    pub bands: [f32; BANDS],
    pub vol: f32,
    pub cpu: f32,
    pub ram: f32,
    pub gpu: f32,
    pub temp: f32,
    pub screen: Vec<V>,
    pub hits: Vec<Hit>,
}
impl Default for Inputs {
    fn default() -> Self {
        Inputs { bands: [0.0; BANDS], vol: 0.0, cpu: 0.0, ram: 0.0, gpu: 0.0, temp: 0.0, screen: vec![], hits: vec![] }
    }
}
impl Inputs {
    fn avg(&self, a: usize, b: usize) -> f32 {
        self.bands[a..b].iter().sum::<f32>() / (b - a) as f32
    }
    pub fn signal(&self, s: Signal) -> f32 {
        match s {
            Signal::None => 0.0,
            Signal::Volume => self.vol,
            Signal::Bass => self.avg(0, 7),
            Signal::Mid => self.avg(7, 20),
            Signal::Treble => self.avg(20, BANDS),
            Signal::Cpu => self.cpu,
            Signal::Ram => self.ram,
            Signal::Gpu => self.gpu,
            Signal::GpuTemp => self.temp,
            Signal::Typing => (self.hits.len() as f32 / (KEY_LIFE * 7.0)).min(1.0),
        }
    }
    fn band(&self, p: f32) -> f32 {
        let f = p.clamp(0.0, 1.0) * (BANDS - 1) as f32;
        let i = f as usize;
        lerp(self.bands[i], self.bands[(i + 1).min(BANDS - 1)], f.fract())
    }
    fn screen_at(&self, x: f32, y: f32) -> V {
        if self.screen.len() < SW * SH {
            return [0.0; 3];
        }
        let i = ((x.clamp(0.0, 1.0) * SW as f32) as usize).min(SW - 1);
        let j = ((y.clamp(0.0, 1.0) * SH as f32) as usize).min(SH - 1);
        self.screen[j * SW + i]
    }
}

/// Entrées dont un profil a réellement besoin : le reste n'est jamais démarré.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Needs {
    pub animated: bool,
    pub audio: bool,
    pub screen: bool,
    pub keys: bool,
    pub system: bool,
    pub gpu: bool,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn mix(a: V, b: V, t: f32) -> V {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct LayerRt {
    lut: Vec<V>,
    cyclic: bool,
    /// Double précision : une vitesse très lente ne se perd pas dans les arrondis.
    phase: f64,
    prog: Option<Program>,
    active: Vec<bool>,
    paint: Vec<Option<V>>,
    /// Chaleur ou lissage, selon l'effet.
    mem: Vec<V>,
}

fn build_lut(p: &[Stop]) -> (Vec<V>, bool) {
    let mut s = p.to_vec();
    s.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let f = |c: Rgb| c.map(|v| v as f32 / 255.0);
    let (Some(first), Some(last)) = (s.first(), s.last()) else { return (vec![[0.0; 3]; 256], true) };
    let lut = (0..256)
        .map(|i| {
            let x = i as f32 / 255.0;
            if x <= first.pos {
                return f(first.color);
            }
            for w in s.windows(2) {
                if x <= w[1].pos {
                    let d = w[1].pos - w[0].pos;
                    return mix(f(w[0].color), f(w[1].color), if d > 0.0 { (x - w[0].pos) / d } else { 1.0 });
                }
            }
            f(last.color)
        })
        .collect();
    (lut, first.color == last.color)
}

impl LayerRt {
    fn pal(&self, p: f32) -> V {
        self.lut[(p.clamp(0.0, 1.0) * 255.0) as usize]
    }
    /// Lecture en boucle ; une palette non bouclée est jouée en aller-retour pour éviter la couture.
    fn cyc(&self, p: f32) -> V {
        let p = p.rem_euclid(1.0);
        self.pal(if self.cyclic { p } else { 1.0 - (2.0 * p - 1.0).abs() })
    }
}

struct ScriptEnv<'a>(&'a LayerRt, &'a Inputs);
impl Env for ScriptEnv<'_> {
    fn palette(&self, p: f32) -> V {
        self.0.cyc(p)
    }
    fn screen(&self, x: f32, y: f32) -> V {
        self.1.screen_at(x, y / PLANE_H)
    }
    fn band(&self, p: f32) -> f32 {
        self.1.band(p)
    }
}

#[derive(Default)]
pub struct Renderer {
    pub leds: Vec<Led>,
    layers: Vec<Layer>,
    rt: Vec<LayerRt>,
    out: Vec<V>,
    from: Vec<V>,
    fade: f32,
    fade_len: f32,
    scratch: Scratch,
    /// index matériel clavier -> centre de la touche
    keypos: Vec<Option<(f32, f32)>>,
}

impl Renderer {
    pub fn set(&mut self, leds: Vec<Led>, profile: &Profile, fade_s: f32) {
        let same = leds.len() == self.out.len();
        if same && fade_s > 0.0 {
            self.from = self.out.clone();
            self.fade = 0.0;
            self.fade_len = fade_s;
        } else {
            self.fade_len = 0.0;
        }
        self.keypos = vec![None; KB_COLS * 6];
        for l in &leds {
            // avec deux claviers, les ondes partent du premier
            if let Some(p) = l.key.and_then(|k| self.keypos.get_mut(k as usize)) {
                p.get_or_insert((l.x, l.y));
            }
        }
        let old = std::mem::take(&mut self.rt);
        let mut zones: Vec<&str> = leds.iter().map(|l| &*l.zid).collect();
        zones.dedup();
        let layers = profile.compose(&zones);
        let mut old = old.into_iter();
        self.rt = layers
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let (lut, cyclic) = build_lut(&l.palette);
                // une retouche en direct ne doit pas faire sauter l'animation
                let keep = old.next().filter(|_| same && self.layers.get(i).is_some_and(|o| o.effect == l.effect && o.mode == l.mode));
                let (phase, mem) = keep.map_or((0.0, vec![]), |o| (o.phase, o.mem));
                LayerRt {
                    lut,
                    cyclic,
                    phase,
                    prog: (l.effect == Effect::Script).then(|| expr::compile(&l.script).ok()).flatten(),
                    active: leds.iter().map(|d| l.zones.is_empty() || l.zones.iter().any(|z| **z == *d.zid)).collect(),
                    paint: if l.effect == Effect::Paint {
                        leds.iter().map(|d| l.paint.get(&d.id).map(|c| c.map(|v| v as f32 / 255.0))).collect()
                    } else {
                        vec![]
                    },
                    mem: if mem.len() == leds.len() { mem } else { vec![[0.0; 3]; leds.len()] },
                }
            })
            .collect();
        self.layers = layers;
        self.out.resize(leds.len(), [0.0; 3]);
        self.leds = leds;
    }

    pub fn needs(&self) -> Needs {
        let mut n = Needs::default();
        for (l, rt) in self.layers.iter().zip(&self.rt) {
            let s = l.signal;
            let keys = l.effect.uses_keys() || l.mode == LedMode::Press || s == Signal::Typing;
            let sc = |w: &str| rt.prog.as_ref().is_some_and(|p| p.uses(w));
            n.keys |= keys || sc("key");
            n.audio |= s.is_audio() || matches!(l.effect, Effect::Spectrum | Effect::Pulse)
                || ["vol", "bass", "mid", "treble", "band"].iter().any(|w| sc(w));
            n.screen |= l.effect == Effect::Ambient || sc("screen");
            n.gpu |= s.is_gpu() || sc("gpu") || sc("temp");
            n.system |= s.is_system() || sc("cpu") || sc("ram") || sc("gpu") || sc("temp");
            n.animated |= !(l.effect.is_static() || l.effect.uses_keys() || l.effect == Effect::Gauge)
                || l.mode == LedMode::Breathe
                || s.is_audio();
        }
        n
    }

    pub fn fading(&self) -> bool {
        self.fade_len > 0.0
    }

    pub fn render(&mut self, dt: f32, inp: &Inputs) -> &[V] {
        self.out.iter_mut().for_each(|c| *c = [0.0; 3]);
        for k in 0..self.layers.len() {
            self.layer(k, dt, inp);
        }
        if self.fade_len > 0.0 {
            self.fade += dt / self.fade_len;
            if self.fade >= 1.0 {
                self.fade_len = 0.0;
            } else {
                let t = smooth(0.0, 1.0, self.fade);
                for (o, f) in self.out.iter_mut().zip(&self.from) {
                    *o = mix(*f, *o, t);
                }
            }
        }
        &self.out
    }

    fn layer(&mut self, k: usize, dt: f32, inp: &Inputs) {
        let l = &self.layers[k];
        let sig = inp.signal(l.signal);
        let (mut speed, mut scale, mut opacity, mut shift) = (l.speed, l.scale, l.opacity, 0.0);
        if l.signal != Signal::None && l.effect != Effect::Gauge {
            match l.target {
                Target::Opacity => opacity *= if l.amount >= 0.0 { 1.0 - l.amount * (1.0 - sig) } else { 1.0 + l.amount * sig }.clamp(0.0, 1.0),
                Target::Speed => speed *= 1.0 + l.amount * sig * 4.0,
                Target::Scale => scale = (scale * (1.0 + l.amount * sig)).max(0.02),
                Target::Shift => shift = l.amount * sig,
            }
        }
        // période longue mais finie : garde la précision des f32 après des jours de fonctionnement
        self.rt[k].phase = (self.rt[k].phase + (dt * speed) as f64).rem_euclid(4096.0);
        let ph = self.rt[k].phase as f32;
        let (sin, cos) = l.angle.to_radians().sin_cos();
        let life = lerp(0.15, KEY_LIFE, l.p1 * l.p1);

        if l.effect == Effect::Heatmap {
            let decay = (-dt / lerp(1.0, 60.0, l.p1 * l.p1)).exp();
            for (m, d) in self.rt[k].mem.iter_mut().zip(&self.leds) {
                m[0] *= decay;
                if d.key.is_some() {
                    m[0] += inp.hits.iter().filter(|h| h.fresh && Some(h.hw) == d.key).count() as f32 * 0.12;
                }
                m[0] = m[0].min(1.0);
            }
        }
        if l.effect == Effect::Ambient {
            let a = 1.0 - (-dt / (0.02 + l.p2 * 0.6)).exp();
            for (m, d) in self.rt[k].mem.iter_mut().zip(&self.leds) {
                let (x, y) = if l.fit { (d.u, d.v) } else { (d.x, d.y / PLANE_H) };
                *m = mix(*m, inp.screen_at(x, y), a);
            }
        }

        let r = &self.rt[k];
        for (i, d) in self.leds.iter().enumerate() {
            if !r.active[i] {
                continue;
            }
            let (x, y) = if l.fit { (d.u, d.v * PLANE_H) } else { (d.x, d.y) };
            let yn = y / PLANE_H;
            let (dx, dy) = (x - l.cx, y - l.cy);
            let along = dx * cos + dy * sin;
            let dist = dx.hypot(dy);
            let id = i as u32;
            // avancée le long de l'effet, de 0 à 1, et écart à cette ligne
            let q = (x - 0.5) * cos + (y - PLANE_H / 2.0) * sin + 0.5;
            let across = (y - PLANE_H / 2.0) * cos - (x - 0.5) * sin;
            let flat = matches!(d.kind, Kind::Strip | Kind::Single);

            let (c, a): (V, f32) = match l.effect {
                Effect::Solid => (r.pal(shift), 1.0),
                Effect::Gradient => (r.pal(along * scale + 0.5 + shift), 1.0),
                Effect::Breathing => (r.pal((ph.floor() * 0.37).fract()), lerp(l.p1, 1.0, 0.5 - 0.5 * (ph * TAU).cos())),
                Effect::Wave => (r.cyc(along * scale - ph + shift), 1.0),
                Effect::Radial => {
                    let p = (dist * scale * 2.0 - ph).rem_euclid(1.0);
                    (r.cyc(p + shift), p.powf(l.p2 * 6.0))
                }
                Effect::Spiral => {
                    let arms = 1.0 + (l.p1 * 5.0).round();
                    (r.cyc(dy.atan2(dx) / TAU * arms + dist * l.p2 * 5.0 * scale - ph + shift), 1.0)
                }
                Effect::Plasma => {
                    let (a, b) = (x * scale * 9.0, y * scale * 9.0);
                    let s = (a + ph * 2.0).sin() + (b * 1.3 - ph * 1.7).sin() + ((a + b) * 0.7 + ph).sin()
                        + ((a - 4.0).hypot(b - 2.0) - ph * 2.3).sin();
                    (r.cyc(s * 0.125 + 0.5 + shift), 1.0)
                }
                Effect::Aurora => {
                    let (a, b) = (along * scale * 5.0, (dy * cos - dx * sin) * scale * 3.0);
                    let warp = noise(a * 0.7 + ph * 0.6, b + 40.0) * 2.0;
                    let n = noise(a + warp + ph, b - ph * 0.5) * 0.65 + noise(a * 2.3 - ph, b * 2.0 + 9.0) * 0.35;
                    (r.pal(smooth(0.15, 0.85, n) + shift), 1.0)
                }
                Effect::Fire => {
                    let n = noise(x * 14.0 * scale, y * 14.0 * scale + ph * 6.0) * 0.6 + noise(x * 30.0 * scale, y * 24.0 * scale + ph * 11.0) * 0.4;
                    let base = if flat { 0.5 } else { d.v };
                    (r.pal(base * 0.75 + (n - 0.5) * (0.5 + l.p2 * 1.4) + (l.p1 - 0.4) * 0.8 + shift), 1.0)
                }
                Effect::Twinkle => {
                    let t = ph * 2.0 + hash(id) * 97.0;
                    let slot = t.floor() as u32;
                    let h = hash(id.wrapping_mul(7919) ^ slot.wrapping_mul(104_729));
                    (r.pal(hash(slot ^ id << 9) + shift), if h < l.p1 { (t.fract() * TAU / 2.0).sin().powi(2) } else { 0.0 })
                }
                Effect::Rain => {
                    let col = (x * 28.0 * scale).floor() as i32 as u32;
                    let t = ph * (0.6 + hash(col) * 0.8) + hash(col ^ 0x5bd1);
                    let trail = 0.1 + l.p2 * 0.7;
                    let q = t.fract() * (1.0 + trail) - yn;
                    let on = hash(col.wrapping_mul(31) ^ (t.floor() as u32).wrapping_mul(131)) < 0.1 + l.p1 * 0.9;
                    let a = if on && (0.0..trail).contains(&q) { 1.0 - q / trail } else { 0.0 };
                    (r.pal(a + shift), a)
                }
                Effect::Comet => {
                    let len = 0.05 + l.p1 * 0.7;
                    let q = along * scale + 0.5;
                    let behind = if l.p2 >= 0.5 {
                        let f = ph.rem_euclid(1.0) * 2.0;
                        if f < 1.0 { f - q } else { q - (2.0 - f) }
                    } else {
                        ph.rem_euclid(1.0) * (1.0 + len) - q
                    };
                    let a = if (0.0..len).contains(&behind) { (1.0 - behind / len).powi(2) } else if behind < 0.0 { smooth(-0.04, 0.0, behind) } else { 0.0 };
                    (r.pal((behind / len).max(0.0) + shift), a)
                }
                Effect::Meteor => {
                    let len = 0.08 + l.p1 * 0.8;
                    let n = (scale * 2.0).round().clamp(1.0, 12.0) as u32;
                    // plusieurs couloirs sur un clavier, un seul sur une bande
                    let lane = if flat { 0 } else { ((across / PLANE_H + 0.5) * 6.0).floor() as i32 as u32 };
                    let (mut best, mut col) = (0.0f32, [0.0; 3]);
                    for m in 0..n {
                        let seed = m.wrapping_mul(7919) ^ lane.wrapping_mul(104_729);
                        let t = ph * (0.6 + hash(seed) * 0.8) + hash(seed ^ 0x5bd1) + m as f32 / n as f32;
                        let b = t.rem_euclid(1.0) * (1.0 + len) - q;
                        let a = if (0.0..len).contains(&b) {
                            // la traînée s'éteint LED par LED, irrégulièrement
                            let k = b / len;
                            let spark = hash(id.wrapping_mul(31) ^ ((ph * 14.0).floor() as i32 as u32).wrapping_mul(131));
                            (1.0 - k).powf(1.6) * (1.0 - l.p2 * smooth(0.05, 0.4, k) * spark)
                        } else if b < 0.0 { smooth(-0.03, 0.0, b) } else { 0.0 };
                        if a > best {
                            (best, col) = (a, r.pal((b / len).max(0.0) + shift));
                        }
                    }
                    (col, best)
                }
                Effect::Tide => {
                    // la mer monte puis se retire ; l'écume éclaire le front
                    let turns = scale / (0.25 + l.p1 * 1.5);
                    let level = lerp(1.0 - l.p2 * 0.9, 1.15, 0.5 - 0.5 * (ph * TAU).cos());
                    let foam = 0.55 * (-((level - 0.05 - q) / 0.05).powi(2)).exp();
                    (mix(r.cyc(q * turns - ph + shift), [1.0; 3], foam), smooth(0.0, 0.14, level - q))
                }
                Effect::Stack => {
                    let n = (scale * 10.0).round().clamp(3.0, 40.0) as i32;
                    let cell = ((q * n as f32).floor() as i32).clamp(0, n - 1);
                    let total = n * (n + 1) / 2;
                    let hold = n + 2;
                    // chaque bloc traverse la bande jusqu'à la pile
                    let mut s = (ph * 0.125).rem_euclid(1.0) * (total + hold) as f32;
                    let mut k = 0;
                    while k < n && s >= (n - k) as f32 {
                        s -= (n - k) as f32;
                        k += 1;
                    }
                    let on = cell >= n - k || (k < n && cell == s as i32);
                    let end = if k == n { 1.0 - smooth(hold as f32 * 0.4, hold as f32, s) } else { 1.0 };
                    (r.pal(cell as f32 / (n - 1) as f32 + shift), if on { end } else { 0.0 })
                }
                Effect::Water => {
                    let (a, b) = (x * 9.0 * scale, y * 9.0 * scale);
                    let n = noise(a + ph * 1.5, b + ph) * 0.5 + noise(a * 1.7 - ph, b * 1.7 + 30.0 + ph * 1.5) * 0.5;
                    let glint = (1.0 - (2.0 * n - 1.0).abs()).powf(6.0);
                    (r.pal(smooth(0.2, 0.8, noise(a * 0.5 - ph, b * 0.5 + 70.0)) * 0.6 + glint * l.p1 * 0.7 + shift), 1.0)
                }
                Effect::Spring => {
                    // oscillation amortie, dans un sens puis dans l'autre
                    let f = ph.fract();
                    let len = 1.0 - (-4.0 * f).exp() * (f * TAU * 3.0).cos();
                    let len = len.max(0.02) * 0.72 * (1.0 - smooth(0.88, 1.0, f));
                    let q = if (ph.floor() as i32) % 2 == 0 { q } else { 1.0 - q };
                    (r.pal(q / len.max(0.01) + shift), smooth(-0.02, 0.04, len - q))
                }
                Effect::Flow => {
                    let k = 0.5 + 0.5 * ((q * scale * 1.5 - ph) * TAU).cos();
                    (r.cyc(q * 0.5 * scale - ph * 0.25 + shift), lerp(l.p1, 1.0, k.powf(1.0 + l.p2 * 5.0)))
                }
                Effect::Storm => {
                    let slot = ph.floor() as i32 as u32;
                    let f = ph.fract();
                    // un éclair : deux ou trois décharges qui faiblissent
                    let hit = hash(slot.wrapping_mul(131)) < 0.1 + l.p1 * 0.9;
                    let near = 1.0 - 0.8 * smooth(0.1, 0.6, (x - hash(slot ^ 0x5bd1)).abs());
                    let flash = if hit { (-3.5 * f).exp() * (0.4 + 0.6 * hash(slot.wrapping_mul(7919) ^ (f * 18.0) as u32)) * near } else { 0.0 };
                    let cloud = l.p2 * (0.4 + 0.6 * noise(x * 5.0 + ph * 0.25, y * 5.0));
                    (r.pal(flash * 1.4 + shift), (flash * 1.8).max(cloud))
                }
                Effect::Cycle => (r.cyc(ph + shift), 1.0),
                Effect::Random => {
                    // chaque LED change à son propre moment
                    let t = ph + hash(id) * 97.0;
                    let slot = t.floor() as i32;
                    let tint = |s: i32| r.pal(hash(id.wrapping_mul(7919) ^ (s as u32).wrapping_mul(104_729)) + shift);
                    (mix(tint(slot - 1), tint(slot), smooth(0.0, 0.02 + l.p1 * 0.98, t - t.floor())), 1.0)
                }
                Effect::Scan => {
                    let at = 1.0 - (ph.rem_euclid(1.0) * 2.0 - 1.0).abs();
                    let beam = (-((q - at) / (0.03 + l.p1 * 0.25)).powi(2)).exp();
                    (r.pal(at + shift), beam.max(l.p2 * 0.5))
                }
                Effect::Cram => {
                    // des blocs partent des deux bouts et se rejoignent au milieu, par-dessus la couleur d'avant
                    let n = (scale * 6.0).round().clamp(2.0, 24.0);
                    let cell = ((1.0 - (2.0 * q - 1.0).abs()).clamp(0.0, 0.999) * n).floor();
                    let grown = (ph - ph.floor()) * (n + 2.0);
                    let tint = |s: f32| r.pal((s * 0.37).rem_euclid(1.0) + shift);
                    let k = smooth(0.0, 0.6, grown - cell);
                    // le bloc qui arrive brille un instant
                    let flash = if k > 0.0 { 0.7 * (-(grown - cell - 0.3).max(0.0) * 2.5).exp() } else { 0.0 };
                    (mix(mix(tint(ph.floor() - 1.0), tint(ph.floor()), k), [1.0; 3], flash * k), 1.0)
                }
                Effect::Neon => {
                    // un tube qui grésille par moments
                    let slot = (ph * 40.0).floor() as i32 as u32;
                    let spell = hash(((ph * 3.0).floor() as i32 as u32).wrapping_mul(131)) < l.p1 * 0.5;
                    let off = spell && hash(slot.wrapping_mul(7919)) < 0.45;
                    (r.cyc(q * 0.35 - ph + shift), if off { 0.18 } else { 0.92 + 0.08 * (ph * 25.0).sin() })
                }
                Effect::Prism => {
                    // un rayon blanc entre, l'arc-en-ciel ressort
                    let glow = 0.8 + 0.2 * ((q * 2.0 - ph * 2.0) * TAU).cos();
                    if flat {
                        let t = (q - 0.34) / 0.66;
                        (if t < 0.0 { [1.0; 3] } else { r.pal(t + shift) }, glow)
                    } else {
                        let s = across - 0.05 * (ph * TAU).sin();
                        if q < 0.34 {
                            ([1.0; 3], (-(s / (0.02 + l.p1 * 0.09)).powi(2)).exp() * glow)
                        } else {
                            let wide = 0.03 + l.p1 * 0.05 + (q - 0.34) * (0.25 + l.p2 * 0.9);
                            let t = s / wide;
                            // tout près du prisme, les couleurs se mêlent encore
                            let c = mix([1.0; 3], r.pal(t * 0.5 + 0.5 + shift), smooth(0.34, 0.5, q));
                            (c, smooth(1.25, 0.8, t.abs()) * glow)
                        }
                    }
                }
                Effect::Vortex => {
                    let arms = 1.0 + (l.p1 * 4.0).round();
                    let far = dist * scale;
                    let turn = dy.atan2(dx) / TAU * arms + l.p2 * 0.5 / (far + 0.08) - ph;
                    let k = 0.5 + 0.5 * (turn * TAU).cos();
                    (r.cyc(turn * 0.5 + ph * 0.25 + shift), lerp(0.12, 1.0, k * k))
                }
                Effect::Kaleido => {
                    // le même éclat de verre, répété en miroir autour du centre
                    let n = 3.0 + (l.p1 * 6.0).round();
                    let f = (((dy.atan2(dx) / TAU * n + ph * 0.5).rem_euclid(1.0)) * 2.0 - 1.0).abs();
                    let far = dist * scale;
                    let v = (far * 12.0 - ph * 5.0).sin() + (f * 6.0 + ph * 3.0).sin() + (far * 7.0 + f * 3.0 + ph * 2.0).sin();
                    (r.cyc(v / 4.0 + ph * 0.3 + shift), 0.78 + 0.22 * (v * 1.5).cos())
                }
                Effect::Galaxy => {
                    let far = dist * scale;
                    let turn = dy.atan2(dx) / TAU * 2.0 + far * 3.0 - ph;
                    let arm = (0.5 + 0.5 * (turn * TAU).cos()).powf(2.2) * (-far * 1.6).exp();
                    let core = (-(far / 0.07).powi(2)).exp();
                    let t = ph * 6.0 + hash(id) * 97.0;
                    let star = if hash(id.wrapping_mul(7919) ^ (t.floor() as i32 as u32).wrapping_mul(104_729)) < l.p1 * 0.25 { (t.fract() * TAU / 2.0).sin().powi(2) } else { 0.0 };
                    (mix(r.pal(far * 1.7 + shift), [1.0; 3], star.max(core * 0.6)), arm.max(core).max(star).max(l.p2 * 0.35))
                }
                Effect::Lava => {
                    let size = 0.0105 * scale.min(3.0);
                    let f: f32 = (0..5u32).map(|m| {
                        let h = |k: u32| hash(m.wrapping_mul(7919) ^ k.wrapping_mul(131));
                        let bx = 0.5 + 0.42 * ((ph * (0.35 + 0.3 * h(1)) + h(2)) * TAU).sin();
                        let by = PLANE_H * (0.5 + 0.48 * ((ph * (0.6 + 0.6 * h(3)) + h(4)) * TAU).sin());
                        size / ((x - bx).powi(2) + if flat { 0.0 } else { (y - by).powi(2) } + 0.002)
                    }).sum();
                    (mix(r.pal(shift), r.pal(0.35 + 0.65 * smooth(1.0, 4.0, f) + shift), smooth(0.65, 1.05, f)), 1.0)
                }
                Effect::Heartbeat => {
                    // deux coups rapprochés, qui partent du centre
                    let f = (ph - dist * scale * 0.18).rem_euclid(1.0);
                    let beat = (-((f - 0.12) / 0.055).powi(2)).exp() + 0.65 * (-((f - 0.34) / 0.07).powi(2)).exp();
                    (r.pal(beat + shift), lerp(l.p1, 1.0, beat.min(1.0)))
                }
                Effect::Helix => {
                    let turn = q * scale * 1.2 - ph;
                    let (s, co) = (turn * TAU).sin_cos();
                    if flat {
                        (r.pal(0.5 + 0.5 * s + shift), 0.25 + 0.75 * co * co)
                    } else {
                        let w = 0.03 + l.p1 * 0.08;
                        let at = 0.21 * s;
                        // chaque brin passe devant puis derrière l'autre
                        let strand = |p: f32, z: f32| (-((across - p) / w).powi(2)).exp() * (0.62 + 0.38 * z);
                        let (a, b) = (strand(at, co), strand(-at, -co));
                        let rung = if ((turn * 6.0).rem_euclid(1.0) - 0.5).abs() < 0.16 && across.abs() < at.abs() { 0.3 } else { 0.0 };
                        let c = if a.max(b) < rung { r.pal(0.5 + shift) } else { mix(r.pal(shift), r.pal(1.0 + shift), b / (a + b + 1e-4)) };
                        (c, a.max(b).max(rung))
                    }
                }
                Effect::Fireworks => {
                    let n = (scale * 4.0).round().clamp(1.0, 10.0) as u32;
                    let (mut best, mut col) = (0.0f32, [0.0; 3]);
                    for m in 0..n {
                        let t = ph + m as f32 / n as f32 + hash(m ^ 0x5bd1) * 0.4;
                        let seed = (t.floor() as i32 as u32).wrapping_mul(7919) ^ m.wrapping_mul(104_729);
                        if hash(seed ^ 0x33) > 0.3 + l.p1 * 0.7 {
                            continue;
                        }
                        let f = t.fract();
                        let gap = x - (0.1 + 0.8 * hash(seed));
                        let g = if flat { gap.abs() } else { gap.hypot(y - PLANE_H * (0.15 + 0.7 * hash(seed ^ 0x77))) };
                        // la gerbe s'ouvre vite, puis retombe en étincelles
                        let far = 0.24 * (1.0 - (-4.5 * f).exp());
                        let spark = 0.55 + 0.45 * hash(id.wrapping_mul(31) ^ ((ph * 16.0).floor() as i32 as u32).wrapping_mul(131));
                        let ring = (-((g - far) / (0.04 + 0.03 * f)).powi(2)).exp().max(if g < far { 0.45 } else { 0.0 }) * (1.0 - f * f) * spark;
                        let flash = (-(f / 0.07).powi(2) - (g / 0.07).powi(2)).exp();
                        let a = ring.max(flash);
                        if a > best {
                            (best, col) = (a, mix(r.pal(hash(seed ^ 0x99) + shift), [1.0; 3], flash));
                        }
                    }
                    (col, best)
                }
                Effect::Fireflies => {
                    let n = (scale * 9.0).round().clamp(2.0, 30.0) as u32;
                    let size = 0.028 + l.p1 * 0.06;
                    let (mut best, mut col) = (0.0f32, [0.0; 3]);
                    for m in 0..n {
                        let h = |k: u32| hash(m.wrapping_mul(7919) ^ k.wrapping_mul(131));
                        let way = |a: f32, b: f32| 0.5 + 0.3 * ((ph * (0.2 + 0.3 * a) + b) * TAU).sin() + 0.2 * ((ph * (0.5 + 0.4 * b) + a) * TAU).sin();
                        let (gx, gy) = (x - way(h(1), h(2)), if flat { 0.0 } else { y - PLANE_H * way(h(3), h(4)) });
                        let blink = 0.5 + 0.5 * ((ph * (0.8 + h(5)) + h(6)) * TAU).sin();
                        let a = (-(gx * gx + gy * gy) / (size * size)).exp() * blink * blink;
                        if a > best {
                            (best, col) = (a, r.pal(h(7) + shift));
                        }
                    }
                    (col, best)
                }
                Effect::Beacon => {
                    // trois éclats d'un côté, puis trois de l'autre
                    let f = ph.fract();
                    let left = q < 0.5;
                    let hit = if (f < 0.5) == left { ((f * 2.0).fract() * 1.5 * TAU).sin().powi(2) } else { 0.0 };
                    (r.pal(if left { 0.0 } else { 1.0 } + shift), hit.max(l.p1 * 0.6))
                }
                Effect::Strobe => (r.pal((ph.floor() * 0.37).fract()), (ph.rem_euclid(1.0) < l.p1) as u8 as f32),
                Effect::KeyFade | Effect::Ripple => {
                    let (mut best, mut col) = (0.0f32, [0.0; 3]);
                    for h in &inp.hits {
                        let Some((kx, ky)) = self.keypos.get(h.hw as usize).copied().flatten() else { continue };
                        let age = h.age / life;
                        if age >= 1.0 {
                            continue;
                        }
                        let g = (d.x - kx).hypot(d.y - ky);
                        let a = if l.effect == Effect::Ripple {
                            let w = 0.012 + l.p2 * 0.08;
                            let e = (g - h.age * l.speed.abs().max(0.02) * 1.5) / w;
                            (-e * e).exp()
                        } else {
                            let own = d.key == Some(h.hw);
                            if own { 1.0 } else if l.p2 > 0.02 { (-(g / (l.p2 * 0.16)).powi(2)).exp() } else { 0.0 }
                        } * (1.0 - age);
                        if a > best {
                            best = a;
                            col = r.pal(age + shift);
                        }
                    }
                    (col, best)
                }
                Effect::Heatmap => (r.pal(r.mem[i][0] + shift), smooth(0.0, 0.08, r.mem[i][0])),
                Effect::Spectrum => {
                    let gain = 0.4 + l.p1 * 1.6;
                    let lev = (inp.band(if flat { d.u } else { x }) * gain).min(1.0);
                    if flat {
                        (r.pal(lev + shift), lev.max(l.p2))
                    } else {
                        let h = 1.0 - d.v;
                        (r.pal(h + shift), smooth(-0.08, 0.08, lev - h).max(l.p2))
                    }
                }
                Effect::Pulse => {
                    let lev = (inp.vol * (0.4 + l.p1 * 1.6)).min(1.0);
                    let q = dist * 1.6 * scale;
                    (r.pal(q / lev.max(0.01) + shift), smooth(-0.1, 0.05, lev - q) * lev.sqrt())
                }
                Effect::Ambient => {
                    let m = r.mem[i];
                    let g = (m[0] + m[1] + m[2]) / 3.0;
                    (m.map(|v| (g + (v - g) * (1.0 + l.p1 * 2.0)).clamp(0.0, 1.0)), 1.0)
                }
                Effect::Gauge => {
                    let q = (d.u - 0.5) * cos + (d.v - 0.5) * sin + 0.5;
                    if d.kind == Kind::Single {
                        (r.pal(sig), 1.0)
                    } else {
                        (r.pal(q), smooth(-0.03, 0.03, sig - q).max(l.p2))
                    }
                }
                Effect::Paint => match (r.paint[i], l.mode) {
                    (None, _) => ([0.0; 3], 0.0),
                    (Some(c), LedMode::Fixed) => (c, 1.0),
                    (Some(c), LedMode::Breathe) => {
                        let k = lerp(0.06, 1.0, 0.5 - 0.5 * (ph * TAU).cos());
                        (c.map(|v| v * k), 1.0)
                    }
                    // laisse voir l'éclairage du dessous, puis s'efface en 0,8 s
                    (Some(c), LedMode::Press) => {
                        let a = inp.hits.iter().filter(|h| Some(h.hw) == d.key).map(|h| 1.0 - h.age / 0.8).fold(0.0, f32::max);
                        (c, a)
                    }
                },
                Effect::Script => match &r.prog {
                    Some(p) => {
                        let key = if d.key.is_none() { 0.0 } else {
                            inp.hits.iter().filter(|h| Some(h.hw) == d.key).map(|h| 1.0 - h.age / KEY_LIFE).fold(0.0, f32::max)
                        };
                        let v = [
                            x, y, ph, i as f32, self.leds.len() as f32, l.cx, l.cy, l.p1, l.p2, inp.vol,
                            inp.signal(Signal::Bass), inp.signal(Signal::Mid), inp.signal(Signal::Treble),
                            inp.cpu, inp.ram, inp.gpu, inp.temp, key, scale,
                        ];
                        const _: () = assert!(VARS.len() == 19);
                        p.run(&v, &ScriptEnv(r, inp), &mut self.scratch)
                    }
                    None => ([0.0; 3], 0.0),
                },
            };
            let a = (a * opacity).clamp(0.0, 1.0);
            self.out[i] = blend(l.blend, self.out[i], c, a);
        }
    }
}

fn blend(m: Blend, b: V, s: V, a: f32) -> V {
    let f = |b: f32, s: f32| match m {
        Blend::Normal => s,
        Blend::Add => (b + s).min(1.0),
        Blend::Screen => 1.0 - (1.0 - b) * (1.0 - s),
        Blend::Multiply => b * s,
        Blend::Lighten => b.max(s),
        Blend::Subtract => (b - s).max(0.0),
        Blend::Overlay => if b < 0.5 { 2.0 * b * s } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - s) },
        Blend::Mask => 0.0,
    };
    if m == Blend::Mask {
        let g = (s[0] * 0.299 + s[1] * 0.587 + s[2] * 0.114) * a;
        return b.map(|v| v * g);
    }
    std::array::from_fn(|i| lerp(b[i], f(b[i], s[i]), a))
}

/// Tour d'allumage : une lumière part du haut, fait le tour des LED et laisse le profil derrière elle.
#[derive(Default)]
pub struct Intro {
    t: f32,
    waited: f32,
}
impl Intro {
    const SPEED: f32 = 0.6; // tours par seconde
    const TAIL: f32 = 0.4;
    const LEAD: f32 = 0.05;
    /// Avance et recouvre l'image. `ready` : les appareils répondent ; sinon on patiente un peu, dans le noir.
    /// Vrai quand le tour est fini.
    pub fn play(&mut self, leds: &[Led], frame: &mut [V], dt: f32, ready: bool) -> bool {
        self.waited += dt;
        if ready || self.waited > 2.0 {
            self.t += dt;
        }
        let head = self.t * Self::SPEED - Self::LEAD;
        if head >= 1.0 + Self::TAIL {
            return true;
        }
        let edge = |f: fn(&Led) -> f32| leds.iter().map(f).fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let mid = |(a, b): (f32, f32)| (a + b) / 2.0;
        let (cx, cy) = (mid(edge(|l| l.x)), mid(edge(|l| l.y)));
        for (l, c) in leds.iter().zip(frame) {
            let at = ((l.x - cx).atan2(cy - l.y) / TAU).rem_euclid(1.0);
            let behind = head - at;
            *c = if behind < 0.0 {
                [smooth(-Self::LEAD, 0.0, behind); 3]
            } else {
                let trail = mix([1.0; 3], expr::hsv(at, 1.0, 1.0), smooth(0.0, 0.1, behind));
                mix(trail, *c, smooth(0.1, Self::TAIL, behind))
            };
        }
        false
    }
}

/// Applique étalonnage et luminosité, et convertit en octets.
pub fn finish(leds: &[Led], frame: &[V], cfg: &Config, master: f32, out: &mut Vec<Rgb>) {
    out.clear();
    // les LED d'une zone se suivent : une seule recherche par zone
    let (mut cur, mut zone) = (usize::MAX, None);
    out.extend(leds.iter().zip(frame).map(|(d, c)| {
        if d.zone != cur {
            (cur, zone) = (d.zone, cfg.zones.get(&*d.zid));
        }
        let Some(z) = zone else { return [0; 3] };
        std::array::from_fn(|i| {
            let v = c[i].clamp(0.0, 1.0);
            let v = if z.gamma == 1.0 { v } else { v.powf(z.gamma) };
            (v * z.gain[i] * z.brightness * master * 255.0 + 0.5) as u8
        })
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout;

    fn one(l: Layer) -> (Renderer, Config) {
        let c = Config::default();
        let mut r = Renderer::default();
        r.set(layout::build(&c), &Profile { name: "t".into(), layers: vec![l], ..Default::default() }, 0.0);
        (r, c)
    }
    fn busy() -> Inputs {
        Inputs {
            bands: [0.7; BANDS], vol: 0.6, cpu: 0.5, ram: 0.4, gpu: 0.3, temp: 0.5,
            screen: vec![[0.2, 0.5, 0.9]; SW * SH],
            hits: vec![Hit { hw: 66, age: 0.05, fresh: true }],
        }
    }
    #[test]
    fn tour_d_allumage() {
        let leds = crate::layout::build(&Config::default());
        let goal = [0.1, 0.2, 0.3];
        let mut i = Intro::default();
        let mut peak = vec![0.0f32; leds.len()];
        let mut first = vec![0; leds.len()];
        // tant que rien n'est branché, tout reste éteint et le tour ne commence pas
        let mut f = vec![goal; leds.len()];
        assert!(!i.play(&leds, &mut f, 0.5, false) && f.iter().flatten().all(|v| *v == 0.0));
        let mut n = 0;
        loop {
            n += 1;
            let mut f = vec![goal; leds.len()];
            let end = i.play(&leds, &mut f, 1.0 / 30.0, true);
            assert!(f.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
            for (k, c) in f.iter().enumerate() {
                peak[k] = peak[k].max(c[0].max(c[1]).max(c[2]));
                if first[k] == 0 && c[0] > 0.0 {
                    first[k] = n;
                }
            }
            if end {
                assert!(f.iter().all(|c| *c == goal), "le profil reste seul à la fin");
                break;
            }
        }
        assert!((60..90).contains(&n), "{n} images");
        assert!(peak.iter().all(|p| *p > 0.8), "chaque LED est touchée");
        let (a, b) = (first.iter().min().unwrap(), first.iter().max().unwrap());
        assert!(b - a > 40, "les LED s'allument l'une après l'autre");
        // sans aucun appareil qui répond, il part quand même
        let mut i = Intro::default();
        assert!((0..200).any(|_| i.play(&leds, &mut vec![goal; leds.len()], 1.0 / 30.0, false)));
        assert!(!Intro::default().play(&[], &mut [], 0.1, true));
    }
    /// Une vitesse négative inverse le mouvement, elle ne l'accélère pas.
    #[test]
    fn meme_allure_dans_les_deux_sens() {
        let leds = crate::layout::build(&Config::default());
        let pace = |e: Effect, speed: f32| {
            let mut r = Renderer::default();
            r.set(leds.clone(), &Profile { layers: vec![Layer { speed, ..Layer::new(e) }], ..Default::default() }, 0.0);
            let (mut old, mut sum) = (r.render(1.0 / 30.0, &Inputs::default()).to_vec(), 0.0f64);
            for _ in 0..1800 {
                let new = r.render(1.0 / 30.0, &Inputs::default()).to_vec();
                sum += old.iter().zip(&new).flat_map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs() as f64)).sum::<f64>();
                old = new;
            }
            sum / 1800.0 / leds.len() as f64
        };
        for e in Effect::ALL {
            let (a, b) = (pace(*e, 0.3), pace(*e, -0.3));
            assert!((a - b).abs() <= 0.35 * a.max(b) + 1e-4, "{e:?} : {a} contre {b}");
        }
    }
    #[test]
    fn tous_les_effets_sont_finis_et_visibles() {
        for &e in Effect::ALL {
            let mut l = Layer::new(e);
            if e == Effect::Paint {
                l.paint.insert("kb:0:0".into(), [255, 0, 0]);
            }
            let (mut r, _) = one(l);
            let inp = busy();
            let mut peak = 0.0f32;
            for _ in 0..200 {
                for c in r.render(0.05, &inp) {
                    for v in c {
                        assert!(v.is_finite() && (0.0..=1.0).contains(v), "{e:?} {c:?}");
                        peak = peak.max(*v);
                    }
                }
            }
            assert!(peak > 0.3, "{e:?} reste noir ({peak})");
        }
    }
    #[test]
    fn extremes_et_melanges() {
        for &e in Effect::ALL {
            for &b in Blend::ALL {
                for (p, sp, sc) in [(0.0, -5.0, 0.05), (1.0, 5.0, 10.0)] {
                    let (mut r, _) = one(Layer { blend: b, p1: p, p2: p, speed: sp, scale: sc, angle: -360.0, cx: p, signal: Signal::Bass, target: Target::Scale, amount: -2.0, fit: p > 0.5, ..Layer::new(e) });
                    for inp in [busy(), Inputs::default()] {
                        assert!(r.render(0.1, &inp).iter().flatten().all(|v| v.is_finite()), "{e:?} {b:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn besoins_minimaux() {
        let need = |l| one(l).0.needs();
        assert_eq!(need(Layer::new(Effect::Solid)), Needs::default());
        assert!(!need(Layer::new(Effect::KeyFade)).animated && need(Layer::new(Effect::KeyFade)).keys);
        let w = need(Layer::new(Effect::Wave));
        assert!(w.animated && !w.audio && !w.screen && !w.keys);
        assert!(need(Layer::new(Effect::Spectrum)).audio);
        assert_eq!(need(Layer::new(Effect::Script)), Needs { animated: true, ..Default::default() });
        let g = need(Layer::new(Effect::Gauge));
        assert!(g.system && !g.gpu && !g.animated);
    }
    #[test]
    fn zones_et_etalonnage() {
        let (mut r, mut c) = one(Layer { zones: vec!["cpu".into()], palette: stops(&[(0.0, 0xffffff)]), ..Layer::new(Effect::Solid) });
        c.zones.get_mut("cpu").unwrap().gain = [1.0, 0.5, 0.0];
        let f = r.render(0.0, &Inputs::default()).to_vec();
        let mut o = vec![];
        finish(&r.leds, &f, &c, 0.5, &mut o);
        for (d, c) in r.leds.iter().zip(&o) {
            assert_eq!(*c, if &*d.zid == "cpu" { [128, 64, 0] } else { [0; 3] });
        }
    }
    /// Couleur d'une LED avec un profil donné.
    fn led(p: &Profile, id: &str, inp: &Inputs, dt: f32) -> ([f32; 3], Needs) {
        let mut r = Renderer::default();
        r.set(layout::build(&Config::default()), p, 0.0);
        let i = r.leds.iter().position(|l| l.id == id).unwrap();
        (r.render(dt, inp)[i], r.needs())
    }
    fn solid(c: u32) -> Layer {
        Layer { palette: stops(&[(0.0, c)]), ..Layer::new(Effect::Solid) }
    }
    #[test]
    fn appareil_a_part() {
        let mut p = Profile { layers: vec![solid(0xff0000)], ..Default::default() };
        let own = Own { alone: true, effect: Some(solid(0x0000ff)), ..Default::default() };
        p.own.insert("kb".into(), own.clone());
        let at = |p: &Profile, id: &str| led(p, id, &Inputs::default(), 0.0).0;
        assert_eq!(at(&p, "kb:0:0"), [0.0, 0.0, 1.0], "le clavier joue son propre effet");
        assert_eq!(at(&p, "cpu:0"), [1.0, 0.0, 0.0], "les autres suivent le profil");
        // un calque réservé au clavier ne doit pas déborder ailleurs une fois le clavier à part
        p.layers = vec![Layer { zones: vec!["kb".into()], ..solid(0x00ff00) }];
        assert_eq!(at(&p, "cpu:0"), [0.0; 3]);
        // coupé : retour au profil, réglages gardés
        p.own.insert("kb".into(), Own { alone: false, ..own });
        assert_eq!(at(&p, "kb:0:0"), [0.0, 1.0, 0.0]);
    }
    #[test]
    fn touche_par_touche() {
        let mut p = Profile { layers: vec![solid(0xff0000)], ..Default::default() };
        let mut o = Own::default();
        for (id, color, mode) in [("kb:0:0", [0, 255, 0], LedMode::Fixed), ("kb:3:3", [0, 0, 255], LedMode::Press), ("kb:1:1", [255; 3], LedMode::Breathe)] {
            o.leds.insert(id.into(), OwnLed { color, mode });
        }
        p.own.insert("kb".into(), o);
        let idle = Inputs::default();
        let (c, n) = led(&p, "kb:0:0", &idle, 0.0);
        assert_eq!(c, [0.0, 1.0, 0.0]);
        assert!(n.keys && n.animated && !n.audio && !n.screen);
        assert_eq!(led(&p, "kb:0:1", &idle, 0.0).0, [1.0, 0.0, 0.0], "les autres touches suivent le profil");
        assert_eq!(led(&p, "kb:3:3", &idle, 0.0).0, [1.0, 0.0, 0.0], "au repos, l'éclairage du dessous reste visible");
        let hit = Inputs { hits: vec![Hit { hw: 66, age: 0.0, fresh: true }], ..Default::default() };
        assert_eq!(led(&p, "kb:3:3", &hit, 0.0).0, [0.0, 0.0, 1.0]);
        assert!(led(&p, "kb:1:1", &idle, 0.0).0[1] < 0.1);
        // une seule couleur fixe ne réveille rien
        p.own.get_mut("kb").unwrap().leds.retain(|_, l| l.mode == LedMode::Fixed);
        assert_eq!(led(&p, "kb:0:0", &idle, 0.0).1, Needs::default());
    }
    #[test]
    fn personnalisation_enregistree_puis_relue() {
        let mut c = Config::default();
        let mut o = Own { alone: true, effect: Some(Layer { scale: 0.0, palette: vec![], ..solid(0) }), ..Default::default() };
        o.leds.insert("kb:0:0".into(), OwnLed { color: [1, 2, 3], mode: LedMode::Press });
        c.profiles[0].own.insert("kb".into(), o);
        c.profiles[0].own.insert("cpu".into(), Own::default());
        c.normalize();
        assert!(!c.profiles[0].own.contains_key("cpu"), "rien à retenir");
        assert!(!c.profiles[0].own["kb"].effect.as_ref().unwrap().palette.is_empty());
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back == c);
    }
    #[test]
    fn fondu_continu() {
        let (mut r, c) = one(Layer { palette: stops(&[(0.0, 0xffffff)]), ..Layer::new(Effect::Solid) });
        r.render(0.0, &Inputs::default());
        r.set(layout::build(&c), &Profile { name: "n".into(), layers: vec![], ..Default::default() }, 1.0);
        let v = r.render(0.5, &Inputs::default())[0][0];
        assert!((v - 0.5).abs() < 0.01);
        assert_eq!(r.render(0.6, &Inputs::default())[0][0], 0.0);
        assert!(!r.fading());
    }
    #[test]
    fn config_hostile_bornee() {
        let mut c: Config = serde_json::from_str(r#"{"fps":0,"brightness":9,"profiles":[{"name":"a","layers":[{"effect":"Wave","palette":[],"scale":0}]}],"zones":{"dled1":{"leds":99999},"zzz":{}}}"#).unwrap();
        c.normalize();
        assert_eq!((c.fps, c.brightness, c.zones["dled1"].leds, c.zones.len()), (5, 1.0, MAX_STRIP, ZONES.len()));
        assert_eq!(c.active, "a");
    }
}
