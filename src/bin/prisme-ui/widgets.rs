//! Composants : interrupteur, onglets, icônes, réglettes, éditeur de palette.
use crate::theme::*;
use eframe::egui::*;
use prisme::lang::{tf, tr};
use prisme::model::*;

pub const FIELD_W: f32 = 172.0;

/// Carte : un groupe de réglages qui vont ensemble.
pub fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let r = Frame::new().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.with_layout(Layout::top_down(Align::LEFT), f).inner
    });
    let shape = lit(ui.ctx(), r.response.rect, ROUND, PANEL);
    ui.painter().set(under, shape);
    ui.add_space(GAP - ui.spacing().item_spacing.y);
    r.inner
}
pub fn group<R>(ui: &mut Ui, t: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    card(ui, |ui| {
        title(ui, t);
        f(ui)
    })
}
/// Fenêtre posée au milieu, qui monte en s'éclairant.
pub fn modal<R>(ctx: &Context, id: &str, width: f32, f: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
    let id = Id::unique(id);
    let k = ease(age(ctx, id), 0.0, 0.28);
    let area = Modal::default_area(id).fade_in(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 26.0 * (1.0 - k)));
    Modal::new(id).area(area).backdrop_color(Color32::from_black_alpha((160.0 * k) as u8)).frame(Frame::NONE).show(ctx, |ui| {
        ui.multiply_opacity(k);
        let under = ui.painter().add(Shape::Noop);
        let r = Frame::new().inner_margin(20).show(ui, |ui| {
            ui.set_width(width);
            f(ui)
        });
        let shadow = Shape::from(ctx.global_style().visuals.window_shadow.as_shape(r.response.rect, 18));
        ui.painter().set(under, Shape::Vec(vec![shadow, lit(ctx, r.response.rect, 18, PANEL)]));
        r.inner
    })
}
/// Bouton dont la surface s'éclaire en douceur. Dans un menu, celui d'egui convient mieux.
pub fn btn(ui: &mut Ui, t: impl Into<WidgetText>) -> Response {
    let t = t.into();
    if ui.layout().horizontal_justify() { ui.button(t) } else { button(ui, t, false) }
}
/// L'action principale d'une fenêtre, à la couleur de l'éclairage.
pub fn primary(ui: &mut Ui, t: &str) -> Response {
    button(ui, RichText::new(t).font(bold(14.0)).into(), true)
}
fn button(ui: &mut Ui, t: WidgetText, main: bool) -> Response {
    let pad = ui.spacing().button_padding;
    let name = t.text().to_string();
    let g = t.into_galley(ui, None, ui.available_width() - 2.0 * pad.x, TextStyle::Button);
    let size = vec2(g.size().x + 2.0 * pad.x, (g.size().y + 2.0 * pad.y).max(ui.spacing().interact_size.y));
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let on = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, on, &name));
    let h = anim(ui.ctx(), resp.id, resp.hovered() || resp.has_focus());
    let down = anim(ui.ctx(), resp.id.with("appui"), resp.is_pointer_button_down_on());
    let acc = accent(ui.ctx());
    let (bg, fg) = if main { (acc.lerp_to_gamma(Color32::WHITE, 0.22 * h), ink(acc)) } else { (RAISED.lerp_to_gamma(HOVER, h), TEXT.lerp_to_gamma(Color32::WHITE, h)) };
    let q = r.shrink(1.2 * down);
    let p = ui.painter();
    if main {
        p.add(Shadow { offset: [0, 2], blur: 14, spread: 0, color: acc.gamma_multiply(0.10 + 0.25 * h) }.as_shape(q, 8));
    }
    p.rect_filled(q, 8.0, bg);
    p.rect_stroke(q, 8.0, Stroke::new(1.0, Color32::from_white_alpha((10.0 + 26.0 * h) as u8)), StrokeKind::Inside);
    p.galley(q.center() - g.size() / 2.0, g, fg);
    focus_ring(ui, &resp, r, 8);
    resp
}
/// Contenu qui se déplie sous un interrupteur.
pub fn reveal(ui: &mut Ui, id: Id, open: bool, f: impl FnOnce(&mut Ui)) {
    let mut s = collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    s.set_open(open);
    s.show_body_unindented(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    });
}

/// Réglages repliés : une ligne cliquable, puis le contenu qui se déroule.
pub fn fold(ui: &mut Ui, t: &str, f: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(t);
    let t = tr(t);
    let mut s = collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let open = s.is_open();
    resp.widget_info(|| WidgetInfo::selected(accesskit::Role::Button, true, open, t));
    if resp.clicked() {
        s.toggle(ui);
    }
    let h = anim(ui.ctx(), resp.id, resp.hovered() || resp.has_focus());
    let k = s.openness(ui.ctx());
    let c = DIM.lerp_to_gamma(TEXT, h.max(k));
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, t, font(14.0), c);
    // le chevron bascule vers le haut
    let (o, w) = (r.right_center() - vec2(8.0, 0.0), 4.0);
    let y = lerp(2.0..=-2.0, k);
    ui.painter().add(Shape::line(vec![o + vec2(-w, -y), o + vec2(0.0, y), o + vec2(w, -y)], Stroke::new(1.5, c)));
    focus_ring(ui, &resp, r, 4);
    s.show_body_unindented(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    });
}

/// Ligne de hauteur fixe, contenu centré verticalement.
pub fn line<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(ui.available_width(), 30.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(30.0);
        f(ui)
    })
    .inner
}
/// Nom à gauche, commande alignée à droite.
pub fn row<R>(ui: &mut Ui, label: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    let label = tr(label);
    line(ui, |ui| {
        let r = ui.available_rect_before_wrap();
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, font(14.0), TEXT);
        ui.with_layout(Layout::right_to_left(Align::Center), f).inner
    })
}
pub fn title(ui: &mut Ui, t: &str) {
    let t = tr(t);
    ui.label(RichText::new(t).font(bold(15.0)));
}
pub fn hint(ui: &mut Ui, t: &str) {
    let t = tr(t);
    ui.label(RichText::new(t).color(DIM).size(13.0));
}

/// Rail avec son bouton blanc. `log` : échelle logarithmique.
pub fn rail<N: emath::Numeric>(ui: &mut Ui, label: &str, v: &mut N, r: std::ops::RangeInclusive<N>, log: bool, width: f32) -> bool {
    let (lo, hi) = (r.start().to_f64(), r.end().to_f64());
    let a = ui.scope(|ui| {
        ui.spacing_mut().slider_width = width;
        ui.visuals_mut().widgets.inactive.bg_fill = RAISED;
        ui.add(Slider::new(v, r).show_value(false).logarithmic(log))
    }).inner;
    named(&a, accesskit::Role::Slider, label);
    let x = v.to_f64();
    let t = if log { (x / lo).ln() / (hi / lo).ln() } else { (x - lo) / (hi - lo) };
    let c = pos2(lerp(a.rect.x_range().shrink(a.rect.height() / 2.5), t.clamp(0.0, 1.0) as f32), a.rect.center().y);
    let h = anim(ui.ctx(), a.id.with("bouton"), a.hovered() || a.dragged() || a.has_focus());
    let k = if ui.is_enabled() { 1.0 } else { 0.5 };
    ui.painter().circle_filled(c, 8.2 + h, Color32::from_gray((238.0 * k) as u8));
    ui.painter().circle_filled(c, 3.0 + h, accent(ui.ctx()).gamma_multiply(k));
    a.changed()
}
/// Valeur modifiable au clavier, avec une virgule ou un point.
fn number<N: emath::Numeric>(v: &mut N) -> DragValue<'_> {
    DragValue::new(v).custom_parser(|t| t.chars().filter(|c| !c.is_whitespace()).map(|c| match c { ',' => '.', '−' => '-', c => c }).collect::<String>().parse().ok())
}
/// Réglette : nom et valeur sur une ligne, rail sur toute la largeur dessous.
pub fn slider<N: emath::Numeric>(ui: &mut Ui, label: &str, v: &mut N, r: std::ops::RangeInclusive<N>, log: bool, field: impl FnOnce(DragValue<'_>) -> DragValue<'_>) -> bool {
    let (lo, hi) = (r.start().to_f64(), r.end().to_f64());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let speed = if log { 0.02 } else { (hi - lo) / 200.0 };
        let a = row(ui, label, |ui| {
            // la valeur reste modifiable au clavier, sans l'air d'un bouton
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.spacing_mut().button_padding = vec2(4.0, 3.0);
            ui.spacing_mut().interact_size.x = 24.0;
            let b = ui.add(field(number(v).speed(speed).range(r.clone())));
            named(&b, accesskit::Role::SpinButton, label);
            b.changed()
        });
        let w = ui.available_width();
        rail(ui, label, v, r, log, w) || a
    }).inner
}
pub fn slide(ui: &mut Ui, label: &str, v: &mut f32, r: std::ops::RangeInclusive<f32>, k: f32, suffix: &str) -> bool {
    let mut x = *v * k;
    let hit = slider(ui, label, &mut x, r, false, |d| d.suffix(suffix).max_decimals(if k == 100.0 { 0 } else { 2 }));
    if hit {
        *v = x / k;
    }
    hit
}
/// Vitesse d'un effet. Le rail est progressif : précis autour de zéro, rapide seulement aux bouts.
pub fn pace(ui: &mut Ui, v: &mut f32, lo: f32) {
    const MAX: f32 = 3.0;
    let at = |v: f32| (v.abs() / MAX).sqrt().copysign(v);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        row(ui, "Vitesse", |ui| {
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.spacing_mut().button_padding = vec2(4.0, 3.0);
            ui.spacing_mut().interact_size.x = 24.0;
            named(&ui.add(number(v).speed(0.005).range(lo..=MAX).max_decimals(2)), accesskit::Role::SpinButton, "Vitesse");
        });
        let mut t = at(*v);
        let w = ui.available_width();
        if rail(ui, "Vitesse", &mut t, at(lo)..=1.0, false, w) {
            *v = ((t * t.abs() * MAX * 100.0).round() / 100.0).max(lo);
        }
    });
}
pub fn say_warn(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(tr(t)).color(WARN).size(13.0));
}
pub fn pct(ui: &mut Ui, label: &str, v: &mut f32) -> bool {
    slide(ui, label, v, 0.0..=100.0, 100.0, " %")
}

/// Nom lu par les lecteurs d'écran, quand le texte est posé à côté du composant.
pub fn named(r: &Response, role: accesskit::Role, label: &str) {
    let label = tr(label);
    r.widget_info(|| WidgetInfo::labeled(role, true, label));
}
pub fn combo<T: PartialEq + Copy>(ui: &mut Ui, title: &str, v: &mut T, all: &[T], label: impl Fn(T) -> &'static str) -> bool {
    let old = *v;
    let r = ComboBox::from_id_salt(title).width(FIELD_W).selected_text(label(*v)).height(420.0).show_ui(ui, |ui| {
        for a in all {
            ui.selectable_value(v, *a, label(*a));
        }
    });
    named(&r.response, accesskit::Role::ComboBox, title);
    *v != old
}

fn focus_ring(ui: &Ui, resp: &Response, r: Rect, radius: u8) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), CornerRadius::same(radius + 2), Stroke::new(1.5, TEXT), StrokeKind::Outside);
    }
}

/// L'étiquette sert aux lecteurs d'écran et aux tests.
fn paint_switch(ui: &Ui, r: Rect, resp: &mut Response, on: &mut bool, label: &str) {
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let v = *on;
    resp.widget_info(|| WidgetInfo::selected(accesskit::Role::CheckBox, true, v, label));
    let t = anim(ui.ctx(), resp.id, v);
    let acc = accent(ui.ctx());
    let track = (if resp.hovered() { HOVER } else { RAISED }).lerp_to_gamma(acc, t);
    let p = ui.painter();
    p.rect_filled(r, 11.0, track);
    let x = lerp((r.left() + 11.0)..=(r.right() - 11.0), t);
    // le bouton s'étire sous le doigt
    let stretch = if resp.is_pointer_button_down_on() { 3.0 } else { 0.0 };
    p.rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(16.0 + stretch, 16.0)), 8.0, DIM.lerp_to_gamma(ink(acc), t));
    focus_ring(ui, resp, r, 10);
}
/// Interrupteur seul ; `label` s'affiche au survol.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let label = tr(label);
    let (r, mut resp) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    paint_switch(ui, r, &mut resp, on, label);
    resp.on_hover_text(label)
}
/// Ligne entière cliquable : texte à gauche, interrupteur à droite.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    toggle_with(ui, on, label, font(14.0))
}
pub fn toggle_with(ui: &mut Ui, on: &mut bool, label: &str, f: FontId) -> Response {
    let label = tr(label);
    let w = ui.available_width();
    let g = ui.painter().layout(label.to_owned(), f, TEXT, w - 48.0);
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, g.size().y.max(22.0) + 8.0), Sense::click());
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, TEXT);
    let s = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), vec2(40.0, 22.0));
    paint_switch(ui, s, &mut resp, on, label);
    resp
}

/// Bouton icône ; `label` s'affiche au survol.
pub fn icon_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> Response {
    let label = tr(label);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), sense);
    resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, enabled, label));
    let h = anim(ui.ctx(), resp.id, enabled && resp.hovered());
    let p = ui.painter();
    p.rect_filled(r, 8.0, HOVER.gamma_multiply(h));
    let down = if resp.is_pointer_button_down_on() { 0.88 } else { 1.0 };
    let c = if enabled { DIM.lerp_to_gamma(Color32::WHITE, h) } else { DIM.gamma_multiply(0.35) };
    p.text(r.center(), Align2::CENTER_CENTER, icon, icons(14.0 * down), c);
    focus_ring(ui, &resp, r, 6);
    if enabled { resp.on_hover_text(label) } else { resp }
}

/// Onglets dont le repère glisse d'un choix à l'autre ; la place suit la longueur des noms.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, id: &str, v: &mut T, all: &[(T, &str)], width: f32) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let text: Vec<_> = all.iter().map(|a| ui.painter().layout_no_wrap(tr(a.1).into(), bold(14.0), TEXT)).collect();
    let pad = (width - text.iter().map(|g| g.size().x).sum::<f32>()) / all.len() as f32;
    let mut x = r.left();
    let cells: Vec<Rect> = text.iter().map(|g| {
        let c = Rect::from_min_size(pos2(x, r.top()), vec2(g.size().x + pad, 32.0));
        x = c.right();
        c
    }).collect();
    let k = all.iter().position(|a| a.0 == *v).unwrap_or(0);
    let id = ui.scope_id().with(id);
    let (x, w) = (glide(ui.ctx(), id, cells[k].left() - r.left()), glide(ui.ctx(), id.with("largeur"), cells[k].width()));
    ui.painter().rect_filled(r, 8.0, LINE);
    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(x, 0.0), vec2(w, 32.0)).shrink(3.0), 6.0, HOVER);
    let mut hit = false;
    for (i, (t, label)) in all.iter().enumerate() {
        let label = tr(label);
        let c = cells[i];
        let resp = ui.interact(c, id.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(accesskit::Role::Tab, true, i == k, label));
        let on = anim(ui.ctx(), id.with((i, "on")), i == k || resp.hovered());
        ui.painter().text(c.center(), Align2::CENTER_CENTER, label, bold(14.0), DIM.lerp_to_gamma(TEXT, on));
        focus_ring(ui, &resp, c.shrink(3.0), 6);
        if resp.clicked() && *v != *t {
            *v = *t;
            hit = true;
        }
    }
    hit
}

/// Texte sur une ligne, terminé par « … » s'il est trop long.
pub fn one_line(p: &Painter, text: &str, f: FontId, c: Color32, width: f32) -> std::sync::Arc<Galley> {
    let mut j = text::LayoutJob::simple_singleline(text.into(), f, c);
    j.wrap = text::TextWrapping::truncate_at_width(width);
    p.layout_job(j)
}

// ---------------------------------------------------------------- Palettes

pub use prisme::screens::canvas::sample;
pub fn paint_gradient(p: &Painter, r: Rect, stops: &[Stop]) {
    let mut m = Mesh::default();
    const N: u32 = 48;
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let c = c32(sample(stops, t));
        let x = lerp(r.x_range(), t);
        m.colored_vertex(pos2(x, r.top()), c);
        m.colored_vertex(pos2(x, r.bottom()), c);
        if i < N {
            let b = i * 2;
            m.add_triangle(b, b + 1, b + 2);
            m.add_triangle(b + 1, b + 2, b + 3);
        }
    }
    p.add(m);
}
/// Arrondit les coins d'une image déjà peinte, en la bordant de la couleur du fond.
pub fn round_corners(p: &Painter, r: Rect, radius: u8, bg: Color32) {
    p.rect_stroke(r, CornerRadius::same(radius), Stroke::new(radius as f32 * 0.5, bg), StrokeKind::Outside);
}

pub fn palettes() -> Vec<(&'static str, Vec<Stop>)> {
    vec![
        ("Arc-en-ciel", rainbow()),
        ("Coucher de soleil", stops(&[(0.0, 0x2b0a5a), (0.4, 0xc4205c), (0.75, 0xff7a1a), (1.0, 0xffd84a)])),
        ("Océan", stops(&[(0.0, 0x001a4d), (0.5, 0x0077c8), (1.0, 0x5cf2e3)])),
        ("Forêt", stops(&[(0.0, 0x05301a), (0.6, 0x3fae3a), (1.0, 0xd7f25c)])),
        ("Lave", stops(&[(0.0, 0x000000), (0.4, 0xb01000), (0.75, 0xff6a00), (1.0, 0xffe88a)])),
        ("Glace", stops(&[(0.0, 0x0a2a6a), (0.6, 0x63c7ff), (1.0, 0xffffff)])),
        ("Néon", stops(&[(0.0, 0xff0a78), (0.5, 0x7a1cff), (1.0, 0x00e5ff)])),
        ("Cerisier", stops(&[(0.0, 0x5a0f35), (0.5, 0xff6fa5), (1.0, 0xffe3ec)])),
        ("Aurore", stops(&[(0.0, 0x001a2c), (0.4, 0x00c98d), (0.7, 0x00a7e0), (1.0, 0x9be870)])),
        ("Synthwave", stops(&[(0.0, 0x1a0b4b), (0.35, 0x8a1cff), (0.7, 0xff2d95), (1.0, 0xffb347)])),
        ("Barbe à papa", stops(&[(0.0, 0x7ad7ff), (0.5, 0xc9a4ff), (1.0, 0xff9ed2)])),
        ("Tropiques", stops(&[(0.0, 0x00b8a9), (0.5, 0xffd447), (1.0, 0xff4f6d)])),
        ("Menthe", stops(&[(0.0, 0x003b36), (0.5, 0x1ed6a4), (1.0, 0xd9ffee)])),
        ("Or", stops(&[(0.0, 0x3a1c00), (0.5, 0xd98a00), (1.0, 0xffe9a8)])),
        ("Améthyste", stops(&[(0.0, 0x1c0638), (0.5, 0x7b2cff), (1.0, 0xe3c2ff)])),
        ("Automne", stops(&[(0.0, 0x5a1206), (0.4, 0xc8441a), (0.75, 0xf0a030), (1.0, 0x8a9a2a)])),
        ("Galaxie", stops(&[(0.0, 0x05062a), (0.4, 0x3a2bd6), (0.75, 0xd04bff), (1.0, 0xffe1f5)])),
        ("Rubis et saphir", stops(&[(0.0, 0xff1437), (0.5, 0x3a0a5a), (1.0, 0x1450ff)])),
        ("Pastel", stops(&[(0.0, 0xffb3ba), (0.25, 0xffdfba), (0.5, 0xfdffba), (0.75, 0xbaffc9), (1.0, 0xbae1ff)])),
        ("Noir et blanc", stops(&[(0.0, 0x000000), (1.0, 0xffffff)])),
    ]
}
/// Palette inventée : trois à cinq couleurs dont les teintes s'accordent toujours.
pub fn surprise(seed: u32) -> Vec<Stop> {
    let r = |k: u32| prisme::expr::hash(seed ^ k.wrapping_mul(0x9e37));
    let n = 3 + (r(1) * 3.0) as usize;
    // teintes voisines, complémentaires ou en triangle
    let step = [0.07, 0.12, 0.45, 0.33][(r(2) * 4.0) as usize % 4];
    (0..n).map(|i| {
        let k = i as u32;
        let c = prisme::expr::hsv(r(3) + step * i as f32, 0.7 + 0.3 * r(10 + k), 0.55 + 0.45 * r(20 + k));
        Stop { pos: i as f32 / (n - 1) as f32, color: c.map(|v| (v * 255.0) as u8) }
    }).collect()
}

pub fn palette_editor(ui: &mut Ui, p: &mut Vec<Stop>, sel: &mut usize) -> bool {
    let mut ch = false;
    *sel = (*sel).min(p.len().saturating_sub(1));
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let bar = Rect::from_min_max(r.min + vec2(8.0, 2.0), r.max - vec2(8.0, 16.0));
    paint_gradient(ui.painter(), bar, p);
    round_corners(ui.painter(), bar, 8, PANEL);
    let at = |x: f32| ((x - bar.left()) / bar.width()).clamp(0.0, 1.0);
    let mut remove = None;
    for i in 0..p.len() {
        let c = pos2(lerp(bar.x_range(), p[i].pos), bar.bottom() + 7.0);
        let id = ui.scope_id().with(("couleur", i));
        let h = ui.interact(Rect::from_center_size(c, vec2(18.0, 22.0)), id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeHorizontal);
        h.widget_info(|| WidgetInfo::selected(accesskit::Role::Button, true, i == *sel, tf("Couleur {}", &[&(i + 1).to_string()])));
        if h.clicked() || h.drag_started() {
            *sel = i;
        }
        if let (true, Some(m)) = (h.dragged(), h.interact_pointer_pos()) {
            p[i].pos = at(m.x);
            ch = true;
        }
        if h.secondary_clicked() && p.len() > 1 {
            remove = Some(i);
        }
        let big = anim(ui.ctx(), id.with("grand"), i == *sel || h.hovered());
        let rad = 5.5 + 2.0 * big;
        ui.painter().circle(c, rad + 1.5, PANEL, Stroke::NONE);
        ui.painter().circle(c, rad, c32(p[i].color), Stroke::new(1.0 + big, DIM.lerp_to_gamma(Color32::WHITE, big)));
    }
    if let Some(i) = remove {
        p.remove(i);
        ch = true;
    }
    if let (true, Some(m)) = (resp.clicked(), resp.interact_pointer_pos()) {
        let pos = at(m.x);
        let color = sample(p, pos);
        p.push(Stop { pos, color });
        *sel = p.len() - 1;
        ch = true;
    }
    resp.on_hover_text(tr("Clic : ajouter une couleur. Glisser un repère : le déplacer. Clic droit : le supprimer."));
    line(ui, |ui| {
        ui.spacing_mut().interact_size.y = 26.0;
        if let Some(s) = p.get_mut(*sel) {
            ch |= ui.color_edit_button_srgb(&mut s.color).changed();
            // la saisie en cours est gardée à part : un code incomplet ne doit pas être effacé
            let id = ui.scope_id().with("hex");
            let shown = format!("{:02x}{:02x}{:02x}", s.color[0], s.color[1], s.color[2]);
            let mut hex: String = ui.data(|d| d.get_temp(id)).unwrap_or(shown.clone());
            let e = ui.add(TextEdit::singleline(&mut hex).desired_width(72.0).char_limit(7));
            e.widget_info(|| WidgetInfo::labeled(accesskit::Role::TextInput, true, tr("Code couleur")));
            if e.changed() {
                let h = hex.trim_start_matches('#');
                if let (6, Ok(v)) = (h.len(), u32::from_str_radix(h, 16)) {
                    s.color = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
                    ch = true;
                }
            }
            // lu avant : egui n'a qu'un verrou, le reprendre dans la fermeture bloquerait tout
            let typing = e.has_focus();
            ui.data_mut(|d| {
                if typing {
                    d.insert_temp(id, hex);
                } else {
                    d.remove::<String>(id);
                }
            });
        }
        ui.menu_button(tr("Palettes"), |ui| {
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| for (n, v) in palettes() {
                let n = tr(n);
                let (r, resp) = ui.allocate_exact_size(vec2(220.0, 28.0), Sense::click());
                resp.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, true, n));
                let h = anim(ui.ctx(), resp.id, resp.hovered() || resp.has_focus());
                ui.painter().rect_filled(r, 6.0, HOVER.gamma_multiply(h));
                let g = Rect::from_min_size(r.min + vec2(6.0, 5.0), vec2(82.0, 18.0));
                paint_gradient(ui.painter(), g, &v);
                ui.painter().text(r.min + vec2(100.0, 14.0), Align2::LEFT_CENTER, n, font(14.0), TEXT);
                if resp.clicked() {
                    *p = v;
                    ch = true;
                    ui.close();
                }
            });
        });
        if icon_button(ui, icon::SWAP, "Inverser", true).clicked() {
            p.iter_mut().for_each(|s| s.pos = 1.0 - s.pos);
            ch = true;
        }
        if icon_button(ui, icon::DICE, "Inventer une palette", true).clicked() {
            *p = surprise(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos()));
            *sel = 0;
            ch = true;
        }
    });
    ch
}
