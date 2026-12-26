//! Captures de l'interface dessinées en mémoire, sans fenêtre ni carte graphique.
//! `PRISME_CAPTURES=dossier cargo test --bin prisme-ui captures` écrit les PNG.
use super::*;
use eframe::egui::epaint::{textures::TexturesDelta, ImageData, Primitive, Vertex};
use egui_kittest::TestRenderer;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub type Textures = Arc<Mutex<HashMap<TextureId, ColorImage>>>;
/// Garde les textures que l'interface envoie d'habitude à la carte graphique.
pub struct Keep(pub Textures);
impl TestRenderer for Keep {
    fn handle_delta(&mut self, d: &mut TexturesDelta) {
        let mut t = self.0.lock().unwrap();
        for (id, all) in d.set.drain() {
            for x in all {
                let ImageData::Color(img) = &x.image;
                let Some([px, py]) = x.pos else {
                    t.insert(id, (**img).clone());
                    continue;
                };
                let whole = t.get_mut(&id).unwrap();
                let ([w, h], stride) = (img.resolution(), whole.resolution()[0]);
                for y in 0..h {
                    whole.pixels_mut()[(py + y) * stride + px..][..w].copy_from_slice(&img.pixels()[y * w..][..w]);
                }
            }
        }
        for id in d.free.drain() {
            t.remove(&id);
        }
    }
}

fn texel(t: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = t.resolution();
    let (x, y) = ((u * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0), (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1, fx, fy) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1), x.fract(), y.fract());
    let g = |x: usize, y: usize| t.pixels()[y * w + x].to_array().map(|c| c as f32 / 255.0);
    let (a, b, c, d) = (g(x0, y0), g(x1, y0), g(x0, y1), g(x1, y1));
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}

pub fn draw(ctx: &Context, shapes: Vec<epaint::ClippedShape>, textures: &Textures, k: f32) -> image::RgbImage {
    let size = ctx.content_rect().size() * k;
    let (w, h) = (size.x as usize, size.y as usize);
    let mut out = vec![[0f32; 3]; w * h];
    let tex = textures.lock().unwrap();
    for p in ctx.tessellate(shapes, k) {
        let Primitive::Mesh(m) = &p.primitive else { continue };
        let Some(t) = tex.get(&m.texture_id) else { continue };
        let c = p.clip_rect;
        let clip = [(c.min.x * k).round().max(0.0), (c.min.y * k).round().max(0.0), (c.max.x * k).round().min(w as f32), (c.max.y * k).round().min(h as f32)];
        for tri in m.indices.as_chunks::<3>().0 {
            let [a, b, c]: [&Vertex; 3] = tri.map(|i| &m.vertices[i as usize]);
            let q = [a, b, c].map(|v| v.pos * k);
            let edge = |a: Pos2, b: Pos2, x: f32, y: f32| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
            let area = edge(q[0], q[1], q[2].x, q[2].y);
            if area == 0.0 {
                continue;
            }
            // bord partagé par deux triangles : dessiné une seule fois
            let own = |a: Pos2, b: Pos2| {
                let d = (b - a) * area.signum();
                d.y > 0.0 || (d.y == 0.0 && d.x < 0.0)
            };
            let owns = [own(q[1], q[2]), own(q[2], q[0]), own(q[0], q[1])];
            let lo = |i: usize, f: fn(&Pos2) -> f32| q.iter().map(f).fold(f32::MAX, f32::min).floor().max(clip[i]) as usize;
            let hi = |i: usize, f: fn(&Pos2) -> f32| q.iter().map(f).fold(f32::MIN, f32::max).ceil().min(clip[i]).max(0.0) as usize;
            for y in lo(1, |p| p.y)..hi(3, |p| p.y) {
                for x in lo(0, |p| p.x)..hi(2, |p| p.x) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let l = [edge(q[1], q[2], px, py) / area, edge(q[2], q[0], px, py) / area, edge(q[0], q[1], px, py) / area];
                    if l.iter().zip(owns).any(|(v, o)| *v < 0.0 || (*v == 0.0 && !o)) {
                        continue;
                    }
                    let mix = |f: &dyn Fn(&Vertex) -> f32| f(a) * l[0] + f(b) * l[1] + f(c) * l[2];
                    let s = texel(t, mix(&|v| v.uv.x), mix(&|v| v.uv.y));
                    let col: [f32; 4] = std::array::from_fn(|i| mix(&|v| v.color[i] as f32 / 255.0) * s[i]);
                    let d = &mut out[y * w + x];
                    *d = std::array::from_fn(|i| col[i] + d[i] * (1.0 - col[3]));
                }
            }
        }
    }
    image::RgbImage::from_fn(w as u32, h as u32, |x, y| image::Rgb(out[y as usize * w + x as usize].map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)))
}
