//! Géométrie des LED : partagée par le moteur (rendu) et l'interface (aperçu).
use crate::model::*;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Led {
    /// Identifiant stable (« kb:3:5 », « dled1:12 »).
    pub id: String,
    /// Zone d'appartenance : identifiant, forme et rang dans `Config::zone_ids`.
    pub zid: Arc<str>,
    pub kind: Kind,
    pub zone: usize,
    /// Centre sur le plan.
    pub x: f32,
    pub y: f32,
    /// Position normalisée dans la zone.
    pub u: f32,
    pub v: f32,
    /// Taille sur le plan.
    pub w: f32,
    pub h: f32,
    /// Position matérielle : index 0..126 clavier, index de bande, index dans l'appareil OpenRGB, ou 0.
    pub hw: u16,
    /// Touche physique, pour les effets de frappe.
    pub key: Option<u16>,
    pub label: &'static str,
}

pub const KB_COLS: usize = 21;
const UW: f32 = 17.25;
const UH: f32 = 6.25;

/// (rangée, colonne, x, largeur, libellé), en unités de touche.
pub fn keys(iso: bool) -> Vec<(u8, u8, f32, f32, &'static str)> {
    let mut k = vec![(0, 0, 0.0, 1.0, "Esc")];
    let f = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
    for (i, l) in f.into_iter().enumerate() {
        let col = if i < 8 { i + 1 } else { i + 2 };
        k.push((0, col as u8, 1.25 + i as f32 + (i / 4) as f32 * 0.25, 1.0, l));
    }
    k.extend([(0, 14, 14.0, 1.0, "Mode"), (0, 15, 15.25, 1.0, "Impr"), (0, 16, 16.25, 1.0, "Pause")]);
    let mut row = |r: u8, first: u8, x: f32, labels: &[&'static str]| {
        for (i, l) in labels.iter().enumerate() {
            k.push((r, first + i as u8, x + i as f32, 1.0, l));
        }
    };
    if iso {
        row(1, 0, 0.0, &["²", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", ")", "="]);
        row(2, 1, 1.5, &["A", "Z", "E", "R", "T", "Y", "U", "I", "O", "P", "^", "$"]);
        row(3, 1, 1.75, &["Q", "S", "D", "F", "G", "H", "J", "K", "L", "M", "ù", "*"]);
        row(4, 1, 1.25, &["<", "W", "X", "C", "V", "B", "N", ",", ";", ":", "!"]);
        k.extend([(3, 14, 13.75, 1.25, "Entrée"), (4, 0, 0.0, 1.25, "Maj")]);
    } else {
        row(1, 0, 0.0, &["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "="]);
        row(2, 1, 1.5, &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]"]);
        row(3, 1, 1.75, &["A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'"]);
        row(4, 2, 2.25, &["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"]);
        k.extend([(2, 14, 13.5, 1.5, "\\"), (3, 14, 12.75, 2.25, "Enter"), (4, 0, 0.0, 2.25, "Shift")]);
    }
    k.extend([
        (1, 14, 13.0, 2.0, "Retour"), (1, 15, 15.25, 1.0, "Inser"), (1, 16, 16.25, 1.0, "Début"),
        (2, 0, 0.0, 1.5, "Tab"), (2, 15, 15.25, 1.0, "Suppr"), (2, 16, 16.25, 1.0, "Fin"),
        (3, 0, 0.0, 1.75, "Verr"),
        (4, 14, 12.25, 2.75, "Maj"), (4, 15, 15.25, 1.0, "↑"),
        (5, 0, 0.0, 1.25, "Ctrl"), (5, 1, 1.25, 1.25, "Win"), (5, 2, 2.5, 1.25, "Alt"),
        (5, 4, 3.75, 1.25, ""), (5, 5, 5.0, 1.25, ""), (5, 6, 6.25, 1.25, "Espace"), (5, 7, 7.5, 1.25, ""), (5, 8, 8.75, 1.25, ""),
        (5, 10, 10.0, 1.25, "AltGr"), (5, 11, 11.25, 1.25, "Win"), (5, 12, 12.5, 1.25, "Fn"),
        (5, 14, 14.25, 1.0, "←"), (5, 15, 15.25, 1.0, "↓"), (5, 16, 16.25, 1.0, "→"),
    ]);
    k
}

/// (index de la LED, rangée, x, largeur, touche physique, libellé), en unités de touche.
pub type Al80Key = (u16, u8, f32, f32, Option<u16>, &'static str);
/// YUNZII AL80, ANSI, 75 %.
/// Ordre des LED : `keyboard.json` de github.com/snackdriven/al80-lcd (MIT).
pub fn al80_keys(iso: bool) -> Vec<Al80Key> {
    let us = keys(false);
    let mut out = vec![];
    let mut row = |r: u8, x: f32, l: &[(f32, i32)]| {
        let mut x = x;
        for &(w, c) in l {
            // LED 76 à 78 : témoins sans touche, entre Ctrl et ←
            let led = out.len() as u16 + if r == 5 && x > 12.9 { 3 } else { 0 };
            let (key, label) = match c {
                -1 => (None, "Pg↑"),
                -2 => (None, "Pg↓"),
                -3 => (None, "Fn"),
                -4 => (None, "Ctrl"),
                21.. => (Some(2 * 21 + 15), "Suppr"),
                _ => {
                    let label = us.iter().find(|k| (k.0, k.1 as i32) == (r, c)).map_or("", |k| k.4);
                    // la même touche porte un autre numéro quand Windows est réglé sur un clavier ISO
                    let hw = if iso && (r, c) == (2, 14) { 3 * 21 + 12 } else { r as u16 * 21 + c as u16 };
                    (Some(hw), label)
                }
            };
            out.push((led, r, x, w, key, label));
            x += w;
            if r == 0 && matches!(c, 0 | 4 | 8 | 13) || (r == 5 && c == -4) {
                x += if r == 5 { 0.5 } else { 0.25 };
            }
        }
    };
    let one = |a: i32, b: i32| (a..=b).map(|c| (1.0, c));
    let with = |a: &[(f32, i32)], m: &mut dyn Iterator<Item = (f32, i32)>, b: &[(f32, i32)]| a.iter().copied().chain(m).chain(b.iter().copied()).collect::<Vec<_>>();
    row(0, 0.0, &with(&[(1.0, 0)], &mut one(1, 8).chain(one(10, 13)), &[(1.0, 21)]));
    row(1, 0.0, &with(&[], &mut one(0, 12), &[(2.0, 14), (1.0, -1)]));
    row(2, 0.0, &with(&[(1.5, 0)], &mut one(1, 12), &[(1.5, 14), (1.0, -2)]));
    row(3, 0.0, &with(&[(1.75, 0)], &mut one(1, 11), &[(2.25, 14)]));
    row(4, 0.0, &with(&[(2.25, 0)], &mut one(2, 11), &[(1.75, 14), (1.0, 15)]));
    row(5, 0.0, &[(1.25, 0), (1.25, 1), (1.25, 2), (6.25, 6), (1.25, -3), (1.25, -4), (1.0, 14), (1.0, 15), (1.0, 16)]);
    out
}

pub fn build(cfg: &Config) -> Vec<Led> {
    let mut out = vec![];
    let names = keys(cfg.iso);
    let label_of = |k: Option<u16>| k.and_then(|k| names.iter().find(|n| n.0 as u16 * KB_COLS as u16 + n.1 as u16 == k)).map_or("", |n| n.4);
    for (zi, id) in cfg.zone_ids().iter().enumerate() {
        let Some(z) = cfg.zones.get(id).filter(|z| z.enabled) else { continue };
        let kind = z.kind(id);
        let zid: Arc<str> = id.as_str().into();
        let flip = z.reverse && kind == Kind::Strip;
        let first = z.ext.as_ref().map_or(0, |e| e.first);
        let key_of = |i: u16| z.ext.as_ref().and_then(|e| e.keys.get(i as usize)).copied().filter(|k| *k != NO_LED);
        // (identifiant, position et taille dans la zone, index matériel, touche, libellé)
        let mut push = |led: String, [u, v, w, h]: [f32; 4], hw: u16, key: Option<u16>, label| {
            let (u, v) = if flip { (1.0 - u, 1.0 - v) } else { (u, v) };
            out.push(Led { id: format!("{id}:{led}"), zid: zid.clone(), kind, zone: zi, x: z.x + u * z.w, y: z.y + v * z.h, u, v, w: w * z.w, h: h * z.h, hw, key, label });
        };
        match kind {
            Kind::Keyboard if id == AL80 => {
                for (led, r, x, w, key, label) in al80_keys(cfg.iso) {
                    let y = if r == 0 { 0.0 } else { r as f32 + 0.25 };
                    push(led.to_string(), [(x + w / 2.0) / 16.0, (y + 0.5) / UH, w / 16.0, 1.0 / UH], led, key, label);
                }
            }
            Kind::Keyboard => {
                for (r, c, x, w, label) in keys(cfg.iso) {
                    let y = if r == 0 { 0.0 } else { r as f32 + 0.25 };
                    let hw = r as u16 * KB_COLS as u16 + c as u16;
                    push(format!("{r}:{c}"), [(x + w / 2.0) / UW, (y + 0.5) / UH, w / UW, 1.0 / UH], hw, Some(hw), label);
                }
            }
            Kind::Strip => {
                let s = 1.0 / z.leds as f32;
                for i in 0..z.leds as u16 {
                    let p = (i as f32 + 0.5) * s;
                    let at = if z.w >= z.h { [p, 0.5, s, 1.0] } else { [0.5, p, 1.0, s] };
                    push(i.to_string(), at, first.saturating_add(i), key_of(i), "");
                }
            }
            Kind::Matrix => {
                let e = z.ext.as_ref().unwrap();
                let (cols, rows) = (e.cols as usize, e.cells.len() / e.cols as usize);
                let (cw, ch) = (1.0 / cols as f32, 1.0 / rows.max(1) as f32);
                // une LED peut occuper plusieurs cases (barre d'espace) : on n'en garde qu'une
                let mut seen = vec![false; z.leds as usize];
                for (n, &i) in e.cells.iter().enumerate() {
                    if seen.get(i as usize) != Some(&false) {
                        continue;
                    }
                    seen[i as usize] = true;
                    let at = [((n % cols) as f32 + 0.5) * cw, ((n / cols) as f32 + 0.5) * ch, cw, ch];
                    push(i.to_string(), at, first.saturating_add(i), key_of(i), label_of(key_of(i)));
                }
            }
            Kind::Single => push("0".into(), [0.5, 0.5, 1.0, 1.0], first, None, ""),
        }
    }
    out
}

/// Touche physique d'après le nom que lui donne OpenRGB (« Key: Left Shift », noms US).
pub fn key_named(name: &str) -> Option<u16> {
    let n = name.strip_prefix("Key: ")?;
    match n {
        "\\ (ISO)" => return Some(4 * KB_COLS as u16 + 1),
        "#" => return Some(3 * KB_COLS as u16 + 12),
        _ => {}
    }
    let n = n.strip_suffix(" (ISO)").or(n.strip_suffix(" (ANSI)")).unwrap_or(n);
    let (r, c) = match n {
        "Escape" => (0, 0),
        "Print Screen" => (0, 15),
        "Pause/Break" => (0, 16),
        "Backspace" => (1, 14),
        "Insert" => (1, 15),
        "Home" => (1, 16),
        "Tab" => (2, 0),
        "Delete" => (2, 15),
        "End" => (2, 16),
        "Caps Lock" => (3, 0),
        "Enter" => (3, 14),
        "Left Shift" => (4, 0),
        "Right Shift" => (4, 14),
        "Up Arrow" => (4, 15),
        "Left Control" => (5, 0),
        "Left Windows" => (5, 1),
        "Left Alt" => (5, 2),
        "Space" => (5, 6),
        "Right Alt" => (5, 10),
        "Right Windows" => (5, 11),
        "Left Arrow" => (5, 14),
        "Down Arrow" => (5, 15),
        "Right Arrow" => (5, 16),
        _ => return keys(false).iter().find(|k| k.4 == n && k.0 < 5).map(|k| k.0 as u16 * KB_COLS as u16 + k.1 as u16),
    };
    Some(r * KB_COLS as u16 + c)
}

/// Code de balayage (jeu 1, `e0` = touche étendue) vers index matériel.
pub fn scancode_to_hw(code: u16, e0: bool, iso: bool) -> Option<u16> {
    let c = code;
    let (r, k) = match (e0, c) {
        (true, 0x37) => (0, 15),
        (true, 0x52) => (1, 15),
        (true, 0x47) => (1, 16),
        (true, 0x53) => (2, 15),
        (true, 0x4f) => (2, 16),
        (true, 0x48) => (4, 15),
        (true, 0x5b) => (5, 1),
        (true, 0x38) => (5, 10),
        (true, 0x5c) => (5, 11),
        (true, 0x4b) => (5, 14),
        (true, 0x50) => (5, 15),
        (true, 0x4d) => (5, 16),
        (true, _) => return None,
        (_, 0x01) => (0, 0),
        (_, 0x3b..=0x42) => (0, c - 0x3b + 1),
        (_, 0x43 | 0x44) => (0, c - 0x43 + 10),
        (_, 0x57 | 0x58) => (0, c - 0x57 + 12),
        (_, 0x45) => (0, 16),
        (_, 0x29) => (1, 0),
        (_, 0x02..=0x0d) => (1, c - 1),
        (_, 0x0e) => (1, 14),
        (_, 0x0f) => (2, 0),
        (_, 0x10..=0x1b) => (2, c - 0x0f),
        (_, 0x2b) => if iso { (3, 12) } else { (2, 14) },
        (_, 0x3a) => (3, 0),
        (_, 0x1e..=0x28) => (3, c - 0x1d),
        (_, 0x1c) => (3, 14),
        (_, 0x2a) => (4, 0),
        (_, 0x56) => (4, 1),
        (_, 0x2c..=0x35) => (4, c - 0x2a),
        (_, 0x36) => (4, 14),
        (_, 0x1d) => (5, 0),
        (_, 0x38) => (5, 2),
        (_, 0x39) => (5, 6),
        _ => return None,
    };
    Some(r * KB_COLS as u16 + k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn touches_uniques_sans_chevauchement() {
        for iso in [true, false] {
            let k = keys(iso);
            let ids: HashSet<_> = k.iter().map(|k| (k.0, k.1)).collect();
            assert_eq!(ids.len(), k.len());
            for a in &k {
                assert!(a.0 < 6 && a.1 < 17 && a.2 + a.3 <= UW, "{a:?}");
                for b in &k {
                    if a.0 == b.0 && a.1 != b.1 {
                        assert!(a.2 + a.3 <= b.2 + 1e-4 || b.2 + b.3 <= a.2 + 1e-4, "{a:?} {b:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn touches_al80() {
        for iso in [true, false] {
            let k = al80_keys(iso);
            let leds: Vec<u16> = k.iter().map(|k| k.0).collect();
            assert_eq!(leds, (0..76).chain(79..82).collect::<Vec<_>>(), "ordre du micrologiciel");
            // rangées pleines, sans chevauchement
            for r in 0..6 {
                let row: Vec<_> = k.iter().filter(|k| k.1 == r).collect();
                assert!(row.windows(2).all(|w| w[0].2 + w[0].3 <= w[1].2 + 1e-4), "rangée {r}");
                let end = row.last().map(|k| k.2 + k.3).unwrap();
                assert!((end - [15.0, 16.0, 16.0, 15.0, 15.0, 16.0][r as usize]).abs() < 1e-4, "rangée {r} : {end}");
            }
            let at = |code, e0| { let h = scancode_to_hw(code, e0, iso); k.iter().find(|k| k.4 == h && h.is_some()).map(|k| k.0) };
            // Échap, A (US), Entrée, ↑, espace, →, Suppr, barre oblique inversée
            let want = [(0x01, false, 0), (0x1e, false, 45), (0x1c, false, 56), (0x48, true, 69), (0x39, false, 73), (0x4d, true, 81), (0x53, true, 13), (0x2b, false, 42)];
            for (c, e0, led) in want {
                assert_eq!(at(c, e0), Some(led), "code {c:x}");
            }
            let mut keys: Vec<_> = k.iter().filter_map(|k| k.4).collect();
            keys.sort();
            let n = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), n, "touche en double");
        }
    }
    #[test]
    fn scancodes_vers_touches_existantes() {
        for iso in [true, false] {
            let hw: HashSet<u16> = keys(iso).iter().map(|k| k.0 as u16 * 21 + k.1 as u16).collect();
            let mut seen = HashSet::new();
            for e0 in [false, true] {
                for c in 0..0x80 {
                    if let Some(h) = scancode_to_hw(c, e0, iso) {
                        if !(c == 0x56 && !iso) {
                            assert!(hw.contains(&h), "{c:x} {e0} {h}");
                        }
                        assert!(seen.insert((h, iso)), "doublon {c:x} {e0}");
                    }
                }
            }
            // tout est couvert sauf Mode, Fn et les LED annexes de la barre d'espace
            assert_eq!(hw.iter().filter(|h| !seen.contains(&(**h, iso))).count(), 6);
        }
    }
    #[test]
    fn zones_openrgb() {
        let mut c = Config { openrgb: true, ..Default::default() };
        let ram = Ext { device: "RAM".into(), zone: "Barre".into(), first: 4, ..Default::default() };
        // 2 x 3 cases ; la LED 1 occupe deux cases, une case est vide
        let kb = Ext { device: "Clavier".into(), cols: 3, cells: vec![0, 1, 1, 2, NO_LED, 3], keys: vec![0, NO_LED, 63, 84], ..Default::default() };
        assert!(c.merge_ext(vec![("orgb:RAM:0".into(), 8, ram.clone()), ("orgb:K:0".into(), 4, kb)], |_| false));
        assert!(!c.merge_ext(vec![("orgb:RAM:0".into(), 8, ram)], |_| false), "rien de neuf");
        c.normalize();
        let l = build(&c);
        let r: Vec<_> = l.iter().filter(|l| &*l.zid == "orgb:RAM:0").map(|l| l.hw).collect();
        assert_eq!(r, (4..12).collect::<Vec<u16>>());
        let k: Vec<_> = l.iter().filter(|l| &*l.zid == "orgb:K:0").map(|l| (l.hw, l.key)).collect();
        assert_eq!(k, [(0, Some(0)), (1, None), (2, Some(63)), (3, Some(84))]);
        assert!(build(&Config { openrgb: false, ..c.clone() }).iter().all(|l| l.kind != Kind::Matrix));
        // chaque nouvelle zone reçoit une place libre
        for a in c.zones.values().filter(|a| a.enabled) {
            assert_eq!(c.zones.values().filter(|b| b.enabled && a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h).count(), 1, "{a:?}");
        }
    }
    #[test]
    fn noms_de_touches_openrgb() {
        assert_eq!(key_named("Key: Q"), scancode_to_hw(0x10, false, false));
        assert_eq!(key_named("Key: F12"), scancode_to_hw(0x58, false, false));
        assert_eq!(key_named("Key: Left Shift"), scancode_to_hw(0x2a, false, false));
        assert_eq!(key_named("Key: ["), scancode_to_hw(0x1a, false, false));
        assert_eq!(key_named("Key: \\ (ISO)"), scancode_to_hw(0x56, false, true));
        assert_eq!(key_named("Key: #"), scancode_to_hw(0x2b, false, true));
        assert_eq!(key_named("Key: Number Pad 1"), None);
        assert_eq!(key_named("Logo"), None);
    }
}
