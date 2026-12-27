//! Clavier YUNZII AL80, branché en USB.
//!
//! Micrologiciel d'origine : commandes VIA, une seule couleur pour tout le clavier.
//! Micrologiciel Vial de la communauté : commandes VialRGB, touche par touche.
//! Prisme n'envoie que des réglages temporaires : jamais d'enregistrement (0x09), de remise à zéro ni de mise à jour.
//! Protocole : quantum/via.c et quantum/vialrgb.c (QMK, vial-qmk), github.com/snackdriven/al80-lcd (MIT).
use crate::devices::Driver;
use crate::hid::{enumerate, Hid, HidInfo};
use crate::layout::Led;
use crate::model::{Rgb, AL80};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub const USB: (u16, u16) = (0x28e9, 0x30af);
pub const LEDS: usize = 82;

const SET: u8 = 7;
const GET: u8 = 8;
/// Réglages d'éclairage de VIA : (canal, numéro).
const VIA: u8 = 3;
const BRIGHTNESS: u8 = 1;
const EFFECT: u8 = 2;
const COLOR: u8 = 4;
const SOLID: u8 = 1;
/// Commandes VialRGB.
const MODE: u8 = 0x41;
const SUPPORTED: u8 = 0x42; // en lecture
const FAST: u8 = 0x42; // en écriture
const COUNT: u8 = 0x43;
const DIRECT: u16 = 1;

/// Micrologiciel d'origine : l'aperçu doit montrer la seule couleur que le clavier affiche.
static SINGLE: AtomicBool = AtomicBool::new(false);
pub fn single() -> bool {
    SINGLE.load(Relaxed)
}

pub fn is_control(i: &HidInfo) -> bool {
    (i.vid, i.pid) == USB && (i.usage_page, i.usage) == (0xff60, 0x61)
}

/// Tour de parole : l'éclairage et l'écran du clavier passent par la même liaison, depuis deux programmes.
/// Pendant l'envoi d'une image, l'éclairage attend.
pub struct Turn(HANDLE);
impl Turn {
    pub fn take() -> Option<Turn> {
        unsafe {
            let h = CreateMutexW(None, false, w!("Local\\Prisme.AL80")).ok()?;
            // au pire, passer quand même plutôt que de figer l'éclairage
            let r = WaitForSingleObject(h, 6000);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return Some(Turn(h));
            }
            let _ = CloseHandle(h);
            None
        }
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Échange de rapports bruts : le vrai clavier, ou un faux pour les tests.
pub trait Link: Send {
    /// Octets utiles d'un rapport.
    fn size(&self) -> usize;
    /// Envoie une commande et attend sa réponse. `None` : le clavier ne répond plus.
    fn ask(&self, cmd: &[u8]) -> Option<Vec<u8>>;
}
impl Link for Hid {
    fn size(&self) -> usize {
        (self.info.output_len as usize).saturating_sub(1)
    }
    fn ask(&self, cmd: &[u8]) -> Option<Vec<u8>> {
        let _turn = Turn::take();
        let mut b = vec![0];
        b.extend(cmd);
        if !self.write(&b, 200) {
            return None;
        }
        // Windows garde jusqu'à 32 réponses destinées à un autre programme, comme celles de l'écran du clavier
        for _ in 0..80 {
            let r = self.read(200)?;
            if r.len() > 9 && (r[1] == cmd[0] || r[1] == 0xff) && r[2] == cmd[1] {
                return Some(r[1..].to_vec());
            }
        }
        None
    }
}

enum Mode {
    /// Éclairage d'avant : effet, luminosité, teinte, saturation.
    Single([u8; 4]),
    /// Éclairage d'avant : numéro d'effet sur deux octets, vitesse, teinte, saturation, valeur.
    PerKey([u8; 6]),
}
pub struct Al80 {
    link: Box<dyn Link>,
    mode: Mode,
    last: Vec<[u8; 3]>,
}

/// Teinte, saturation et valeur sur 0..255, comme QMK.
fn hsv(c: Rgb) -> [u8; 3] {
    let [r, g, b] = c.map(|v| v as f32);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    if d == 0.0 {
        return [0, 0, hi as u8];
    }
    let h = if hi == r { (g - b) / d } else if hi == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    [((h / 6.0).rem_euclid(1.0) * 255.0).round() as u8, (d / hi * 255.0).round() as u8, hi as u8]
}

/// Une seule couleur possible : celle du centre du clavier, là où passent les effets.
/// Une moyenne de toutes les touches donnerait du gris avec un arc-en-ciel.
pub fn flatten(leds: &[Led], out: &mut [Rgb]) {
    let ours = |l: &Led| &*l.zid == AL80;
    let (mut sum, mut n) = ([0u32; 3], 0);
    for (_, c) in leds.iter().zip(out.iter()).filter(|(l, _)| ours(l) && (l.u - 0.5).abs() < 0.1 && (l.v - 0.5).abs() < 0.25) {
        (0..3).for_each(|k| sum[k] += c[k] as u32);
        n += 1;
    }
    if n > 0 {
        let c = sum.map(|v| (v / n) as u8);
        leds.iter().zip(out).filter(|(l, _)| ours(l)).for_each(|(_, o)| *o = c);
    }
}

impl Al80 {
    pub fn with(link: Box<dyn Link>) -> Option<Self> {
        let ok = |r: &Vec<u8>| r[0] != 0xff;
        // touche par touche seulement si le clavier annonce ce mode et exactement nos LED
        let count = link.ask(&[GET, COUNT]).filter(ok).map(|r| u16::from_le_bytes([r[2], r[3]]) as usize);
        let direct = count == Some(LEDS)
            && link.ask(&[GET, SUPPORTED, 0, 0]).filter(ok).is_some_and(|r| r[2..].chunks_exact(2).any(|c| u16::from_le_bytes([c[0], c[1]]) == DIRECT));
        let mode = if direct {
            Mode::PerKey(link.ask(&[GET, MODE]).filter(ok)?[2..8].try_into().ok()?)
        } else {
            let get = |id: u8| link.ask(&[GET, VIA, id]).filter(ok);
            let (e, b, c) = (get(EFFECT)?, get(BRIGHTNESS)?, get(COLOR)?);
            Mode::Single([e[3], b[3], c[3], c[4]])
        };
        SINGLE.store(!direct, Relaxed);
        Some(Al80 { link, mode, last: vec![] })
    }
    fn set(&self, cmd: &[u8]) -> bool {
        let mut b = vec![SET];
        b.extend(cmd);
        self.link.ask(&b).is_some()
    }
}
impl Driver for Al80 {
    type Frame = Vec<Rgb>;
    fn open() -> Option<Self> {
        let i = enumerate(|v, p| (v, p) == USB).into_iter().find(is_control)?;
        Self::with(Box::new(Hid::open(&i).ok()?))
    }
    fn send(&mut self, f: &Vec<Rgb>) -> bool {
        let new: Vec<[u8; 3]> = f.iter().map(|c| hsv(*c)).collect();
        // une image identique est un rappel (réveil, autre logiciel) : tout renvoyer
        let all = self.last == new || self.last.len() != new.len();
        let ok = match self.mode {
            Mode::Single(_) => {
                // toutes les touches ont la même couleur, voir `flatten`
                let [h, s, v] = new[LEDS / 2];
                let old = if all { None } else { Some(self.last[LEDS / 2]) };
                (!all || self.set(&[VIA, EFFECT, SOLID]))
                    // dans le noir, la teinte ne compte pas
                    && (v == 0 || old.is_some_and(|o| o[..2] == [h, s]) || self.set(&[VIA, COLOR, h, s]))
                    && (old.is_some_and(|o| o[2] == v) || self.set(&[VIA, BRIGHTNESS, v]))
            }
            Mode::PerKey(_) => {
                let per = (self.link.size().saturating_sub(5) / 3).clamp(1, 19);
                let sent = new.chunks(per).enumerate().filter(|(k, c)| all || self.last[k * per..k * per + c.len()] != **c).all(|(k, c)| {
                    let mut p = vec![FAST, (k * per) as u8, 0, c.len() as u8];
                    p.extend(c.iter().flatten());
                    self.set(&p)
                });
                // les couleurs d'abord : pas d'éclat de l'image précédente en entrant dans le mode
                sent && (!all || self.set(&[MODE, DIRECT as u8, 0, 128, 0, 255, 255]))
            }
        };
        self.last = new;
        ok
    }
    fn release(&mut self) {
        match self.mode {
            Mode::Single([e, b, h, s]) => {
                let _ = self.set(&[VIA, COLOR, h, s]) && self.set(&[VIA, BRIGHTNESS, b]) && self.set(&[VIA, EFFECT, e]);
            }
            Mode::PerKey(m) => {
                let mut p = vec![MODE];
                p.extend(m);
                self.set(&p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Config;
    use std::sync::{Arc, Mutex};

    /// Faux clavier : les deux micrologiciels, écrits d'après leur code source.
    #[derive(Default)]
    struct State {
        vial: bool,
        via: [u8; 5],
        color: [u8; 2],
        mode: [u8; 6],
        leds: Vec<[u8; 3]>,
        log: Vec<Vec<u8>>,
    }
    struct Fake(Arc<Mutex<State>>, usize);
    impl Link for Fake {
        fn size(&self) -> usize {
            self.1
        }
        fn ask(&self, cmd: &[u8]) -> Option<Vec<u8>> {
            assert!(cmd.len() <= self.1, "rapport trop long");
            assert!(matches!(cmd[0], SET | GET), "commande interdite : {cmd:02x?}");
            let mut s = self.0.lock().unwrap();
            let mut r = cmd.to_vec();
            r.resize(self.1, 0);
            if cmd[0] == SET {
                s.log.push(cmd.to_vec());
            }
            match (cmd[0], cmd[1], s.vial) {
                (SET, VIA, false) if cmd[2] == COLOR => s.color = [cmd[3], cmd[4]],
                (SET, VIA, false) => s.via[cmd[2] as usize] = cmd[3],
                (GET, VIA, false) if cmd[2] == COLOR => r[3..5].copy_from_slice(&s.color),
                (GET, VIA, false) => r[3] = s.via[cmd[2] as usize],
                (GET, COUNT, true) => r[2] = LEDS as u8,
                (GET, SUPPORTED, true) => {
                    r[2..].fill(0xff);
                    r[2..8].copy_from_slice(&[1, 0, 2, 0, 6, 0]);
                }
                (GET, MODE, true) => r[2..8].copy_from_slice(&s.mode),
                (SET, MODE, true) => s.mode = cmd[2..8].try_into().unwrap(),
                (SET, FAST, true) => {
                    let first = cmd[2] as usize;
                    for (k, c) in cmd[5..5 + cmd[4] as usize * 3].chunks_exact(3).enumerate() {
                        s.leds[first + k] = c.try_into().unwrap();
                    }
                }
                _ => r[0] = 0xff,
            }
            Some(r)
        }
    }
    fn fake(vial: bool, size: usize) -> (Al80, Arc<Mutex<State>>) {
        let s = Arc::new(Mutex::new(State { vial, via: [0, 180, 7, 90, 0], color: [33, 44], mode: [13, 0, 90, 1, 2, 3], leds: vec![[0; 3]; LEDS], ..Default::default() }));
        (Al80::with(Box::new(Fake(s.clone(), size))).unwrap(), s)
    }

    #[test]
    fn une_couleur_puis_retour_a_l_eclairage_d_avant() {
        let (mut k, s) = fake(false, 64);
        assert!(k.send(&vec![[0, 255, 0]; LEDS]));
        {
            let mut s = s.lock().unwrap();
            assert_eq!((s.via[2], s.color, s.via[1]), (SOLID, [85, 255], 255));
            s.log.clear();
        }
        assert!(k.send(&vec![[0, 128, 0]; LEDS]));
        assert_eq!(s.lock().unwrap().log, [[SET, VIA, BRIGHTNESS, 128]], "seul ce qui change est envoyé");
        s.lock().unwrap().log.clear();
        assert!(k.send(&vec![[0, 128, 0]; LEDS]));
        assert_eq!(s.lock().unwrap().log.len(), 3, "un rappel renvoie tout");
        k.release();
        let s = s.lock().unwrap();
        assert_eq!((s.via[2], s.via[1], s.color), (7, 180, [33, 44]));
    }
    #[test]
    fn touche_par_touche() {
        for (size, packets) in [(32, 10), (64, 5)] {
            let (mut k, s) = fake(true, size);
            let mut f = vec![[255, 0, 0]; LEDS];
            assert!(k.send(&f));
            {
                let mut s = s.lock().unwrap();
                assert_eq!(s.log.len(), packets + 1);
                assert!(s.leds.iter().all(|l| *l == [0, 255, 255]) && s.mode[0] == 1);
                s.log.clear();
            }
            f[81] = [0, 0, 255];
            assert!(k.send(&f));
            {
                let s = s.lock().unwrap();
                assert_eq!((s.log.len(), s.leds[81]), (1, [170, 255, 255]));
            }
            k.release();
            assert_eq!(s.lock().unwrap().mode, [13, 0, 90, 1, 2, 3]);
        }
    }
    #[test]
    fn couleurs_qmk() {
        // hsv_to_rgb de QMK, pour vérifier l'aller-retour
        let back = |[h, s, v]: [u8; 3]| {
            let (h, s, v) = (h as u32, s as u32, v as u32);
            if s == 0 {
                return [v as u8; 3];
            }
            let region = h * 6 / 255;
            let rem = (h * 2).wrapping_sub(region * 85) * 3;
            let p = (v * (255 - s)) >> 8;
            let q = (v * (255 - ((s * (rem & 255)) >> 8))) >> 8;
            let t = (v * (255 - ((s * (255 - (rem & 255))) >> 8))) >> 8;
            [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][(region % 6) as usize].map(|v| v as u8)
        };
        for c in [[255, 0, 0], [255, 128, 0], [200, 200, 0], [0, 255, 0], [0, 200, 255], [0, 0, 255], [160, 0, 255], [90, 90, 90], [255, 120, 120], [0, 0, 0]] {
            let b = back(hsv(c));
            assert!((0..3).all(|k| (b[k] as i32 - c[k] as i32).abs() <= 8), "{c:?} -> {:?} -> {b:?}", hsv(c));
        }
    }
    #[test]
    fn apercu_fidele_en_couleur_unique() {
        let mut c = Config::default();
        c.zones.get_mut(AL80).unwrap().enabled = true;
        let leds = crate::layout::build(&c);
        let mut out: Vec<Rgb> = leds.iter().map(|l| if &*l.zid == AL80 && l.u > 0.35 && l.u < 0.65 { [200, 0, 0] } else { [0, 9, 0] }).collect();
        flatten(&leds, &mut out);
        assert!(leds.iter().zip(&out).all(|(l, o)| *o == if &*l.zid == AL80 { [200, 0, 0] } else { [0, 9, 0] }));
    }
}
