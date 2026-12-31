//! Première visite guidée, et nouveautés après chaque mise à jour.
use crate::theme::*;
use crate::widgets::*;
use crate::{preview, App, Tab};
use eframe::egui::*;
use prisme::lang::{tf, tr};
use prisme::model::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Un sujet : titre, explication, effets à montrer.
type Item = (&'static str, &'static str, &'static [Effect]);
/// Ce qui a changé, version par version, la plus récente d'abord. Un test exige une entrée pour la version en cours.
pub const NEWS: &[(&str, &[Item])] = &[
    ("1.0.0", &[
        ("La première version complète", "Pas de nouveauté cette fois : tout le code a été relu, et ce qui clochait est corrigé.", &[]),
        ("Éteint veut dire éteint", "Si l'éclairage est coupé quand le PC démarre, les LED s'éteignent vraiment au lieu de garder leur couleur d'usine.", &[]),
        ("Tes réglages sont protégés", "Une coupure de courant ou un fichier abîmé ne fait plus perdre tes profils.", &[]),
        ("À l'aise sur un petit écran", "La fenêtre peut être bien plus petite, et tout y reste accessible.", &[]),
    ]),
    ("0.10.0", &[
        ("Un tour de lumière à l'allumage", "Quand le PC démarre, se réveille ou que tu rallumes l'éclairage, une lumière fait le tour de tes LED puis laisse place à ton profil.", &[]),
        ("Ta couleur de départ", "Dans Réglages, choisis la couleur fixe ou le profil qui s'affiche après le tour.", &[]),
    ]),
    ("0.9.0", &[
        ("Dix nouveaux effets", "Clique sur l'un d'eux pour l'essayer dans un nouveau profil.", &[
            Effect::Prism, Effect::Kaleido, Effect::Galaxy, Effect::Lava, Effect::Fireworks, Effect::Vortex, Effect::Helix, Effect::Heartbeat, Effect::Fireflies, Effect::Beacon,
        ]),
        ("Vingt palettes", "Douze de plus, et un bouton qui en invente une nouvelle à chaque clic.", &[]),
        ("Une interface éclairée par tes LED", "Les cartes et le menu prennent la lumière de ton éclairage, et tout bouge plus doucement.", &[]),
        ("Une visite guidée", "Elle se relance quand tu veux depuis Réglages.", &[]),
    ]),
];

fn number(v: &str) -> [u32; 3] {
    let mut n = v.split('.').map(|p| p.parse().unwrap_or(0));
    std::array::from_fn(|_| n.next().unwrap_or(0))
}
/// Versions que l'utilisateur n'a pas encore vues.
pub fn unseen(seen: &str) -> impl Iterator<Item = &'static (&'static str, &'static [Item])> {
    let seen = number(seen);
    NEWS.iter().filter(move |n| number(n.0) > seen)
}

/// Endroits de la fenêtre que la visite éclaire, relevés à chaque image.
#[derive(Clone, Copy)]
pub struct Spots {
    pub head: Rect,
    pub stage: Rect,
    pub below: Rect,
    pub side: Rect,
}
impl Default for Spots {
    fn default() -> Self {
        Spots { head: Rect::ZERO, stage: Rect::ZERO, below: Rect::ZERO, side: Rect::ZERO }
    }
}

struct Step {
    tab: Tab,
    spot: fn(&Spots) -> Rect,
    title: &'static str,
    text: &'static str,
}
const STEPS: &[Step] = &[
    Step { tab: Tab::Devices, spot: |s| s.side, title: "Choisis ce que tu éclaires", text: "Allume ici chaque appareil. S'il en manque un, active « Autres appareils (OpenRGB) » en bas de la liste." },
    Step { tab: Tab::Devices, spot: |s| s.stage, title: "Place-les comme chez toi", text: "Glisse chaque appareil à sa vraie place. Les effets passent alors de l'un à l'autre sans coupure." },
    Step { tab: Tab::Layer, spot: |s| s.below, title: "Choisis une ambiance", text: "Un clic sur un profil change tout l'éclairage. Un clic droit permet de le renommer, le copier ou le supprimer." },
    Step { tab: Tab::Layer, spot: |s| s.side, title: "Crée la tienne", text: "Ajoute des effets les uns sur les autres, puis règle leurs couleurs et leur vitesse. Ctrl+Z annule toujours." },
    Step { tab: Tab::Layer, spot: |s| s.head, title: "Garde la main", text: "La luminosité et l'interrupteur agissent sur tout. Ferme cette fenêtre quand tu veux : l'éclairage continue, et l'icône près de l'horloge la rouvre." },
];

/// Un rayon blanc traverse un prisme et ressort en couleurs. `t` : secondes depuis l'ouverture.
pub fn prism(p: &Painter, r: Rect, t: f32) {
    use emath::easing::cubic_out;
    let p = p.with_clip_rect(r);
    p.rect_filled(r, 0.0, STAGE);
    let part = |a: f32, b: f32| cubic_out(((t - a) / (b - a)).clamp(0.0, 1.0));
    let (enter, open) = (part(0.1, 0.6), part(0.5, 1.4));
    let c = pos2(r.left() + r.width() * 0.42, r.center().y + r.height() * 0.06);
    let h = r.height() * 0.62;
    let (top, left, right) = (c - vec2(0.0, h * 0.58), c + vec2(-h * 0.58, h * 0.42), c + vec2(h * 0.58, h * 0.42));
    let (inp, out) = (left.lerp(top, 0.52), right.lerp(top, 0.52));
    // faisceau : une bande dont les bords s'éteignent
    let beam = |m: &mut Mesh, a: Pos2, b: Pos2, wa: f32, wb: f32, ca: Color32, cb: Color32| {
        let n = (b - a).normalized().rot90();
        let i = m.vertices.len() as u32;
        for (q, w, col) in [(a, wa, ca), (b, wb, cb)] {
            m.colored_vertex(q - n * w, Color32::TRANSPARENT);
            m.colored_vertex(q, col);
            m.colored_vertex(q + n * w, Color32::TRANSPARENT);
        }
        for k in 0..2 {
            m.add_triangle(i + k, i + k + 1, i + k + 3);
            m.add_triangle(i + k + 1, i + k + 3, i + k + 4);
        }
    };
    let mut m = Mesh::default();
    let from = pos2(r.left() - 10.0, inp.y + r.height() * 0.2);
    let white = |k: f32| add([1.0; 3], k);
    for (w, k) in [(14.0, 0.16), (4.0, 0.75)] {
        beam(&mut m, from, from.lerp(inp, enter), w, w, white(k * 0.5), white(k * enter));
    }
    // l'éventail : du rouge en haut au violet en bas
    const N: usize = 64;
    let reach = r.right() + 20.0 - out.x;
    let colors = Layer::new(Effect::Prism).palette;
    let first = m.vertices.len() as u32;
    for i in 0..N {
        let k = i as f32 / (N - 1) as f32;
        let c = sample(&colors, k).map(|v| v as f32 / 255.0);
        let breathe = 0.82 + 0.18 * (t * 1.3 - k * 5.0).sin();
        let edge = (k.min(1.0 - k) * 7.0).min(1.0);
        let tan = lerp(-0.12..=0.62, k) * open + 0.12 * (1.0 - open);
        let near = out + vec2(0.0, lerp(-2.0..=2.0, k));
        m.colored_vertex(near, add(c, open * edge));
        m.colored_vertex(near + vec2(reach, reach * tan) * open, add(c, 0.72 * breathe * edge * open));
        if i > 0 {
            let b = first + 2 * i as u32;
            m.add_triangle(b - 2, b - 1, b);
            m.add_triangle(b - 1, b, b + 1);
        }
    }
    beam(&mut m, inp, out, 3.0, 4.0, white(0.5 * open), white(0.35 * open));
    p.add(m);
    // le verre
    let face = |a: Pos2, b: Pos2, c: Pos2, k: [u8; 3]| {
        let mut m = Mesh::default();
        for (q, a) in [(a, k[0]), (b, k[1]), (c, k[2])] {
            m.colored_vertex(q, Color32::from_white_alpha(a));
        }
        m.add_triangle(0, 1, 2);
        m
    };
    p.add(face(top, left, right, [44, 10, 20]));
    p.add(Shape::closed_line(vec![top, right, left], Stroke::new(1.5, Color32::from_white_alpha(150))));
    p.line_segment([top, left], Stroke::new(1.5, Color32::from_white_alpha((90.0 * enter) as u8)));
    p.add(corners(r, 12.0, PANEL));
}

/// Les quatre coins qu'un rectangle arrondi laisse vides.
fn corners(r: Rect, round: f32, c: Color32) -> Mesh {
    let mut m = Mesh::default();
    for (q, d) in [(r.left_top(), vec2(1.0, 1.0)), (r.right_top(), vec2(-1.0, 1.0)), (r.right_bottom(), vec2(-1.0, -1.0)), (r.left_bottom(), vec2(1.0, -1.0))] {
        let i = m.vertices.len() as u32;
        m.colored_vertex(q, c);
        for k in 0..=8 {
            let (s, co) = (k as f32 / 8.0 * std::f32::consts::FRAC_PI_2).sin_cos();
            m.colored_vertex(q + d * round * vec2(1.0 - co, 1.0 - s), c);
            if k > 0 {
                m.add_triangle(i, i + k, i + k + 1);
            }
        }
    }
    m
}

/// Où poser la bulle : à côté de la zone éclairée si possible, sinon dedans.
fn beside(full: Rect, hole: Rect, size: Vec2) -> Pos2 {
    const M: f32 = 18.0;
    let y = (hole.center().y - size.y / 2.0).clamp(full.top() + M, (full.bottom() - size.y - M).max(full.top() + M));
    let x = (hole.center().x - size.x / 2.0).clamp(full.left() + M, (full.right() - size.x - M).max(full.left() + M));
    if hole.left() - full.left() > size.x + 2.0 * M {
        pos2(hole.left() - size.x - M, y)
    } else if full.right() - hole.right() > size.x + 2.0 * M {
        pos2(hole.right() + M, y)
    } else if hole.top() - full.top() > size.y + 2.0 * M {
        pos2(x, hole.top() - size.y - M)
    } else if full.bottom() - hole.bottom() > size.y + 2.0 * M {
        pos2(full.right().min(hole.right()) - size.x - M, hole.bottom() + M)
    } else {
        hole.center() - size / 2.0
    }
}

impl App {
    pub fn start_tour(&mut self) {
        (self.tour, self.news) = (Some(0), false);
        (self.solo, self.pick) = (None, None);
    }
    fn end_tour(&mut self) {
        self.tour = None;
        self.mark_seen();
    }
    /// À retenir hors de l'historique : « Annuler » ne doit pas rouvrir la visite.
    fn mark_seen(&mut self) {
        if !self.cfg.welcomed || self.cfg.seen != VERSION {
            (self.cfg.welcomed, self.cfg.seen) = (true, VERSION.into());
        }
    }

    /// Visite et nouveautés passent après les fenêtres qui demandent une réponse. Vrai si l'une est affichée.
    pub fn welcome(&mut self, ctx: &Context, full: Rect) {
        let busy = !self.others.ask.is_empty() || self.report.is_some() || self.pick.is_some() || self.import.is_some();
        if !std::mem::replace(&mut self.greeted, true) {
            if !self.cfg.welcomed {
                self.start_tour();
            } else {
                self.news = unseen(&self.cfg.seen).next().is_some();
            }
        }
        if busy {
            return;
        }
        match self.tour {
            Some(0) => self.hello(ctx),
            Some(n) => self.guide(ctx, full, n),
            None if self.news => self.news_window(ctx),
            None => {}
        }
    }

    fn hello(&mut self, ctx: &Context) {
        let t = age(ctx, Id::unique("bienvenue-lumiere"));
        let (mut go, mut skip) = (false, false);
        let r = modal(ctx, "bienvenue", 520.0, |ui| {
            let (pic, _) = ui.allocate_exact_size(vec2(520.0, 230.0), Sense::hover());
            prism(ui.painter(), pic, t);
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Bienvenue dans Prisme")).font(bold(24.0)));
            ui.label(RichText::new(tr("Toutes tes lumières au même endroit, et presque rien dans le processeur. Une minute pour voir l'essentiel ?")).size(15.0).color(DIM));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = primary(ui, tr("Commencer la visite")).clicked();
                skip = btn(ui, tr("Plus tard")).clicked();
            });
        });
        if go {
            self.tour = Some(1);
        } else if skip || r.should_close() {
            self.end_tour();
        }
    }

    fn guide(&mut self, ctx: &Context, full: Rect, n: usize) {
        let s = &STEPS[n - 1];
        if self.tab != s.tab {
            self.tab = s.tab;
            self.solo = None;
        }
        let hole = (s.spot)(&self.spots).expand(6.0).intersect(full.shrink(3.0));
        // la lumière glisse d'un endroit à l'autre
        let slide = |k: &str, v: f32| glide(ctx, Id::unique(("visite", k)), v);
        let hole = Rect::from_min_max(pos2(slide("g", hole.left()), slide("h", hole.top())), pos2(slide("d", hole.right()), slide("b", hole.bottom())));
        let k = ease(age(ctx, Id::unique("visite")), 0.0, 0.3);
        let dim = Color32::from_black_alpha((178.0 * k) as u8);
        // autour, rien n'est cliquable ; dans la lumière, on peut essayer pour de vrai
        let around = [
            full.with_max_y(hole.top()), full.with_min_y(hole.bottom()),
            Rect::from_min_max(pos2(full.left(), hole.top()), hole.left_bottom()), Rect::from_min_max(hole.right_top(), pos2(full.right(), hole.bottom())),
        ];
        for (i, r) in around.into_iter().enumerate() {
            if r.is_positive() {
                Area::new(Id::unique(("ombre", i))).order(Order::Middle).fixed_pos(r.min).constrain(false).fade_in(false).show(ctx, |ui| {
                    ui.allocate_exact_size(r.size(), Sense::click_and_drag());
                });
            }
        }
        let p = ctx.layer_painter(LayerId::new(Order::Middle, Id::unique("visite-ombre"))).with_clip_rect(full);
        around.iter().filter(|r| r.is_positive()).for_each(|r| {
            p.rect_filled(*r, 0.0, dim);
        });
        p.add(corners(hole, 16.0, dim));
        p.rect_stroke(hole, 16.0, Stroke::new(2.0, accent(ctx).gamma_multiply(k)), StrokeKind::Outside);

        let id = Id::unique("visite-bulle");
        let size = ctx.data(|d| d.get_temp::<Vec2>(id)).unwrap_or(vec2(340.0, 190.0));
        let at = beside(full, hole, size);
        let (mut to, mut end) = (n, false);
        let r = Area::new(id).order(Order::Foreground).fixed_pos(at).fade_in(false).show(ctx, |ui| {
            ui.multiply_opacity(k);
            let f = Frame::new().fill(RAISED).corner_radius(16).inner_margin(18).shadow(ctx.global_style().visuals.window_shadow);
            f.show(ui, |ui| {
                ui.set_width(304.0);
                // le texte de chaque étape arrive en fondu
                let t = ease(age(ctx, id.with(n)), 0.0, 0.25);
                ui.scope(|ui| {
                    ui.multiply_opacity(t);
                    ui.label(RichText::new(tr(s.title)).font(bold(18.0)));
                    ui.label(RichText::new(tr(s.text)).size(14.5));
                    if n == 1 {
                        let found: Vec<_> = self.cfg.zones.iter().filter(|(id, z)| z.enabled && (z.ext.is_some() || self.found.has(id))).map(|(id, z)| z.name(id)).collect();
                        if !found.is_empty() {
                            let more = found.len().saturating_sub(3);
                            let list = found.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                            ui.label(RichText::new(if more > 0 { tf("Déjà allumés : {} et {} de plus.", &[&list, &more.to_string()]) } else { tf("Déjà allumés : {}.", &[&list]) }).size(13.0).color(GOOD));
                        }
                    }
                });
                ui.add_space(8.0);
                // où on en est
                let (bar, _) = ui.allocate_exact_size(vec2(304.0, 4.0), Sense::hover());
                let w = (304.0 - 6.0 * (STEPS.len() - 1) as f32) / STEPS.len() as f32;
                for i in 0..STEPS.len() {
                    let on = anim(ctx, id.with(("etape", i)), i < n);
                    ui.painter().rect_filled(Rect::from_min_size(bar.min + vec2(i as f32 * (w + 6.0), 0.0), vec2(w, 4.0)), 2.0, HOVER.lerp_to_gamma(accent(ctx), on));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary(ui, tr(if n == STEPS.len() { "C'est parti" } else { "Suivant" })).clicked() {
                        to = n + 1;
                    }
                    if n > 1 && btn(ui, tr("Précédent")).clicked() {
                        to = n - 1;
                    }
                    if n < STEPS.len() {
                        end = btn(ui, tr("Passer la visite")).clicked();
                    }
                });
            });
        });
        let real = r.response.rect.size();
        if real != size {
            ctx.data_mut(|d| d.insert_temp(id, real));
            ctx.request_repaint();
        }
        if !ctx.egui_wants_keyboard_input() {
            ctx.input(|i| {
                end |= i.key_pressed(Key::Escape);
                if i.key_pressed(Key::ArrowRight) {
                    to = n + 1;
                } else if i.key_pressed(Key::ArrowLeft) {
                    to = (n - 1).max(1);
                }
            });
        }
        if end || to > STEPS.len() {
            self.end_tour();
        } else {
            self.tour = Some(to);
        }
    }

    fn news_window(&mut self, ctx: &Context) {
        let mut list: Vec<_> = unseen(&self.cfg.seen).collect();
        if list.is_empty() {
            list.push(&NEWS[0]); // rouvert depuis Réglages
        }
        let t = age(ctx, Id::unique("nouveautes-lumiere"));
        let mut close = false;
        let mut pick = None;
        let high = ctx.content_rect().height();
        let r = modal(ctx, "nouveautes", 650.0, |ui| {
            let (pic, _) = ui.allocate_exact_size(vec2(650.0, 118.0), Sense::hover());
            prism(ui.painter(), pic, t);
            let g = ui.painter().layout_no_wrap(tf("Quoi de neuf dans Prisme {}", &[VERSION]), bold(22.0), TEXT);
            ui.add_space(6.0);
            let (at, resp) = ui.allocate_exact_size(vec2(650.0, g.size().y), Sense::hover());
            let name = g.text().to_string();
            resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Heading, true, &name));
            ui.painter().galley(at.min, g, TEXT);
            ScrollArea::vertical().max_height((high - 330.0).max(160.0)).show(ui, |ui| {
                ui.set_width(650.0);
                for (i, (v, items)) in list.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                        hint(ui, &tf("Version {}", &[v]));
                    }
                    for (title, text, effects) in *items {
                        ui.add_space(4.0);
                        ui.label(RichText::new(tr(title)).font(bold(15.5)));
                        ui.label(RichText::new(tr(text)).color(DIM));
                        for line in effects.chunks(5) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                for e in line {
                                    if self.tile(ui, vec2(122.0, 88.0), e.label(), &preview::demo(*e)) {
                                        pick = Some(*e);
                                    }
                                }
                            });
                        }
                    }
                }
            });
            ui.add_space(8.0);
            close = primary(ui, tr("Compris")).clicked();
        });
        if close || pick.is_some() || r.should_close() {
            self.news = false;
            self.mark_seen();
        }
        if let Some(e) = pick {
            self.add_profile(Profile { name: e.label().into(), layers: preview::demo(e), ..Default::default() });
            self.tab = Tab::Layer;
        }
    }
}
