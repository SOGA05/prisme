//! Pilotes : Wooting (protocole v3) et contrôleur Gigabyte/ITE 5702 (RGB Fusion 2 USB).
//! Rien n'est jamais écrit dans la mémoire flash des appareils.
use crate::hid::{enumerate, Hid};
use crate::al80;
use crate::layout::{Led, KB_COLS};
use crate::model::{Kind, Rgb, AIO, AL80};
use crate::{openrgb, waterforce};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub trait Driver: Sized {
    type Frame: Clone + PartialEq + Send + 'static;
    fn open() -> Option<Self>;
    fn send(&mut self, f: &Self::Frame) -> bool;
    /// Rend la main à l'éclairage d'origine quand c'est possible.
    fn release(&mut self) {}
}

// ---------------------------------------------------------------- Wooting

const KB_LEDS: usize = KB_COLS * 6;
pub struct Wooting(Hid);

impl Wooting {
    fn cmd(&self, id: u8) -> Option<Vec<u8>> {
        self.0.set_feature(&[1, 0xD1, 0xDA, id, 0, 0, 0, 0]).then(|| self.0.read(500)).flatten()
    }
}
impl Driver for Wooting {
    type Frame = Vec<Rgb>;
    fn open() -> Option<Self> {
        let i = enumerate(|v, p| v == 0x31e3 && matches!(p >> 4, 0x140 | 0x141))
            .into_iter()
            .find(|i| i.usage_page == 0xff55 && i.output_len >= 510)?;
        let w = Wooting(Hid::open(&i).ok()?);
        w.cmd(33)?;
        Some(w)
    }
    fn send(&mut self, f: &Vec<Rgb>) -> bool {
        self.0.write(&kb_packet(f), 500)
    }
    fn release(&mut self) {
        self.cmd(32);
    }
}
/// Rapport 4 = 510 octets d'après le descripteur HID du 80HE (le 5 en fait 1022).
/// Le clavier n'accuse pas réception : un mauvais numéro passe inaperçu côté USB.
fn kb_packet(f: &[Rgb]) -> [u8; 4 + KB_LEDS * 2] {
    let mut b = [0u8; 4 + KB_LEDS * 2];
    b[..4].copy_from_slice(&[4, 0xD1, 0xDA, 11]);
    for (d, c) in b[4..].chunks_exact_mut(2).zip(f) {
        d.copy_from_slice(&rgb565(*c).to_le_bytes());
    }
    b
}
fn rgb565(c: Rgb) -> u16 {
    ((c[0] as u16 & 0xF8) << 8) | ((c[1] as u16 & 0xFC) << 3) | (c[2] as u16 >> 3)
}

/// Appareils pilotables directement et branchés.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Detected {
    pub kb: bool,
    pub mobo: bool,
    pub al80: bool,
    pub aio: bool,
}
impl Detected {
    pub const ALL: Detected = Detected { kb: true, mobo: true, al80: true, aio: true };
    /// L'appareil de cette zone est-il là ?
    pub fn has(&self, zone: &str) -> bool {
        match zone {
            "kb" => self.kb,
            AL80 => self.al80,
            AIO => self.aio,
            _ => self.mobo,
        }
    }
}
pub fn detected() -> Detected {
    let all = enumerate(|v, p| (v == 0x31e3 && matches!(p >> 4, 0x140 | 0x141)) || (v, p) == (0x048d, 0x5702) || (v, p) == al80::USB || waterforce::USB.contains(&(v, p)));
    Detected { kb: all.iter().any(|i| i.vid == 0x31e3), mobo: all.iter().any(|i| i.vid == 0x048d), al80: all.iter().any(al80::is_control), aio: all.iter().any(waterforce::is_control) }
}

// ---------------------------------------------------------------- Gigabyte

/// Index matériel des zones simples : LED_C1, LED_C2, LED_CPU.
const SINGLE: [u8; 3] = [1, 4, 2];
const STRIP_CMD: [u8; 2] = [0x58, 0x59];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct MoboFrame {
    pub strips: [Vec<Rgb>; 2],
    pub single: [Option<Rgb>; 3],
}

impl MoboFrame {
    /// Ce qu'il faut envoyer après `last`. Une image identique est un rappel : tout redire, un autre logiciel a pu
    /// changer les couleurs, et c'est aussi ce qui révèle un contrôleur disparu.
    fn since(&self, last: &MoboFrame) -> ([bool; 2], [bool; 3]) {
        let again = self == last;
        (std::array::from_fn(|k| again || self.strips[k] != last.strips[k]), std::array::from_fn(|k| again || self.single[k] != last.single[k]))
    }
}

pub struct Mobo {
    h: Hid,
    /// Position de R, V, B dans un pixel, lue dans le contrôleur.
    order: [[usize; 3]; 2],
    sizes: Option<[usize; 2]>,
    last: MoboFrame,
}

impl Mobo {
    fn cc(&self, a: u8, b: u8) -> bool {
        self.h.set_feature(&[0xCC, a, b])
    }
}

fn order(cal: &[u8]) -> [usize; 3] {
    let o = [cal[2] as usize, cal[1] as usize, cal[0] as usize];
    let mut s = o;
    s.sort();
    if s == [0, 1, 2] { o } else { [1, 0, 2] }
}

fn strip_packets(cmd: u8, order: [usize; 3], leds: &[Rgb]) -> Vec<[u8; 64]> {
    leds.chunks(19)
        .enumerate()
        .map(|(n, c)| {
            let mut p = [0u8; 64];
            p[0] = 0xCC;
            p[1] = cmd;
            p[2..4].copy_from_slice(&((n * 57) as u16).to_le_bytes());
            p[4] = (c.len() * 3) as u8;
            for (d, c) in p[5..62].chunks_exact_mut(3).zip(c) {
                for k in 0..3 {
                    d[order[k]] = c[k];
                }
            }
            p
        })
        .collect()
}

fn static_packet(led: u8, c: Rgb) -> [u8; 64] {
    let mut p = [0u8; 64];
    p[0] = 0xCC;
    p[1] = 0x20 + led;
    p[2] = 1 << led;
    p[11] = 1; // effet fixe
    p[12] = 255;
    p[14..17].copy_from_slice(&[c[2], c[1], c[0]]);
    p
}

fn size_code(n: usize) -> u8 {
    match n {
        0..=32 => 0,
        33..=64 => 1,
        _ => 2,
    }
}

impl Driver for Mobo {
    type Frame = MoboFrame;
    fn open() -> Option<Self> {
        let i = enumerate(|v, p| v == 0x048d && p == 0x5702)
            .into_iter()
            .find(|i| i.usage_page == 0xff89 && i.usage == 0xcc && i.feature_len == 64)?;
        let h = Hid::open(&i).ok()?;
        h.set_feature(&[0xCC, 0x60]);
        let info = h.get_feature(0xCC)?;
        let m = Mobo { h, order: [order(&info[44..48]), order(&info[48..52])], sizes: None, last: MoboFrame::default() };
        if info[11] & 2 != 0 {
            m.cc(0x48, 0);
        }
        for r in 0x20..=0x27 {
            m.cc(r, 0);
        }
        (m.cc(0x28, 0xFF) && m.cc(0x31, 0) && m.cc(0x32, 3)).then_some(m)
    }
    fn send(&mut self, f: &MoboFrame) -> bool {
        let sizes = [f.strips[0].len(), f.strips[1].len()];
        if self.sizes != Some(sizes) {
            if !self.cc(0x34, size_code(sizes[1]) << 4 | size_code(sizes[0])) {
                return false;
            }
            self.sizes = Some(sizes);
        }
        let (strips, single) = f.since(&self.last);
        for k in 0..2 {
            if strips[k] && !strip_packets(STRIP_CMD[k], self.order[k], &f.strips[k]).iter().all(|p| self.h.set_feature(p)) {
                return false;
            }
        }
        let mut mask = 0u8;
        for k in 0..3 {
            if let (Some(c), true) = (f.single[k], single[k]) {
                if !self.h.set_feature(&static_packet(SINGLE[k], c)) {
                    return false;
                }
                mask |= 1 << SINGLE[k];
            }
        }
        if mask != 0 && !self.cc(0x28, mask) {
            return false;
        }
        self.last = f.clone();
        true
    }
}

// ---------------------------------------------------------------- Fils d'envoi

enum Msg<F> {
    None,
    Frame(F),
    Release,
    Quit,
}
struct Inner<F> {
    slot: Mutex<Msg<F>>,
    cv: Condvar,
    connected: AtomicBool,
    reopen: AtomicBool,
    send_us: AtomicU32,
}

/// Un appareil lent ne ralentit ni le rendu ni les autres : seule la dernière image compte.
pub struct Worker<D: Driver> {
    inner: Arc<Inner<D::Frame>>,
    th: Option<std::thread::JoinHandle<()>>,
    last: Option<D::Frame>,
    last_at: Instant,
}

impl<D: Driver + 'static> Worker<D> {
    pub fn start(name: &str) -> Self {
        let inner = Arc::new(Inner { slot: Mutex::new(Msg::None), cv: Condvar::new(), connected: false.into(), reopen: false.into(), send_us: 0.into() });
        let i = inner.clone();
        let th = std::thread::Builder::new().name(name.into()).stack_size(128 * 1024).spawn(move || Self::run(&i)).ok();
        Worker { inner, th, last: None, last_at: Instant::now() }
    }
    fn run(i: &Inner<D::Frame>) {
        let mut dev: Option<D> = None;
        let mut retry = Instant::now();
        loop {
            let msg = {
                let mut g = i.slot.lock().unwrap();
                while matches!(*g, Msg::None) {
                    g = i.cv.wait(g).unwrap();
                }
                std::mem::replace(&mut *g, Msg::None)
            };
            match msg {
                Msg::Frame(f) => {
                    if i.reopen.swap(false, Relaxed) {
                        dev = None;
                        retry = Instant::now();
                    }
                    if dev.is_none() && Instant::now() >= retry {
                        dev = D::open();
                        retry = Instant::now() + Duration::from_secs(3);
                    }
                    if let Some(d) = &mut dev {
                        let t = Instant::now();
                        if !d.send(&f) {
                            dev = None;
                        }
                        i.send_us.store(t.elapsed().as_micros() as u32, Relaxed);
                    }
                    i.connected.store(dev.is_some(), Relaxed);
                }
                Msg::Release | Msg::Quit => {
                    if let Some(mut d) = dev.take() {
                        d.release();
                    }
                    i.connected.store(false, Relaxed);
                    if matches!(msg, Msg::Quit) {
                        return;
                    }
                }
                Msg::None => {}
            }
        }
    }
    fn post(&self, m: Msg<D::Frame>) {
        *self.inner.slot.lock().unwrap() = m;
        self.inner.cv.notify_one();
    }
    /// Les images identiques ne sont renvoyées que toutes les 5 s (reprise après veille, autre logiciel...).
    pub fn frame(&mut self, f: Option<D::Frame>) {
        if self.last == f && (f.is_none() || self.last_at.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.last_at = Instant::now();
        self.last = f.clone();
        self.post(f.map_or(Msg::Release, Msg::Frame));
    }
    /// Au réveil du PC, les appareils ont perdu leur état : tout rouvrir et tout renvoyer.
    pub fn reopen(&mut self) {
        self.inner.reopen.store(true, Relaxed);
        self.last = None;
    }
    pub fn connected(&self) -> bool {
        self.inner.connected.load(Relaxed)
    }
    pub fn send_us(&self) -> u32 {
        self.inner.send_us.load(Relaxed)
    }
}
impl<D: Driver> Drop for Worker<D> {
    fn drop(&mut self) {
        *self.inner.slot.lock().unwrap() = Msg::Quit;
        self.inner.cv.notify_one();
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

/// Images à envoyer. `None` = appareil entièrement désactivé.
#[derive(Default)]
pub struct Split {
    pub kb: Option<Vec<Rgb>>,
    pub al80: Option<Vec<Rgb>>,
    pub aio: Option<Rgb>,
    pub mobo: Option<MoboFrame>,
    pub ext: openrgb::Frame,
}

/// Répartit les couleurs calculées entre les appareils.
pub fn split(leds: &[Led], c: &[Rgb]) -> Split {
    let mut s = Split::default();
    for (l, c) in leds.iter().zip(c) {
        if &*l.zid == AL80 {
            s.al80.get_or_insert_with(|| vec![[0; 3]; al80::LEDS])[l.hw as usize] = *c;
            continue;
        }
        if &*l.zid == AIO {
            s.aio = Some(*c);
            continue;
        }
        if l.kind == Kind::Keyboard {
            s.kb.get_or_insert_with(|| vec![[0; 3]; KB_LEDS])[l.hw as usize] = *c;
            continue;
        }
        if let Some((name, _)) = l.zid.strip_prefix(crate::model::EXT).and_then(|n| n.rsplit_once(':')) {
            match s.ext.iter_mut().rev().find(|d| *d.0 == *name) {
                Some(d) => d.1.push((l.hw, *c)),
                None => s.ext.push((name.into(), vec![(l.hw, *c)])),
            }
            continue;
        }
        let m = s.mobo.get_or_insert_with(MoboFrame::default);
        match &*l.zid {
            "dled1" => m.strips[0].push(*c),
            "dled2" => m.strips[1].push(*c),
            "ledc1" => m.single[0] = Some(*c),
            "ledc2" => m.single[1] = Some(*c),
            _ => m.single[2] = Some(*c),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paquets_de_bande() {
        let p = strip_packets(0x59, order(&[2, 0, 1, 0]), &[[1, 2, 3]; 20]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0][..8], [0xCC, 0x59, 0, 0, 57, 2, 1, 3]); // GRB
        assert_eq!(p[1][..8], [0xCC, 0x59, 57, 0, 3, 2, 1, 3]);
        assert!(p[1][8..].iter().all(|b| *b == 0));
    }
    #[test]
    fn une_image_repetee_est_renvoyee_en_entier() {
        let a = MoboFrame { strips: [vec![[1; 3]; 4], vec![]], single: [Some([9; 3]), None, None] };
        let b = MoboFrame { single: [Some([8; 3]), None, None], ..a.clone() };
        assert_eq!(b.since(&a), ([false, false], [true, false, false]), "seulement ce qui change");
        assert_eq!(a.since(&a), ([true; 2], [true; 3]), "rappel : une couleur fixe est rétablie");
    }
    #[test]
    fn paquet_fixe() {
        let p = static_packet(4, [1, 2, 3]);
        assert_eq!(p[..18], [0xCC, 0x24, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 1, 255, 0, 3, 2, 1, 0]);
    }
    #[test]
    fn paquet_clavier() {
        let b = kb_packet(&[[255, 0, 0], [0, 0, 255]]);
        assert_eq!(b[..9], [4, 0xD1, 0xDA, 11, 0x00, 0xF8, 0x1F, 0x00, 0]);
        assert_eq!(b.len(), 256);
    }
    #[test]
    fn couleur_565() {
        assert_eq!(rgb565([255, 0, 0]), 0xF800);
        assert_eq!(rgb565([0, 255, 0]), 0x07E0);
        assert_eq!(rgb565([0, 0, 255]), 0x001F);
    }
}
