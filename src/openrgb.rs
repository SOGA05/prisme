//! Pont OpenRGB : pilote les appareils d'un serveur OpenRGB lancé sur ce PC (127.0.0.1 uniquement).
//! Protocole 3 : assez récent pour tous les serveurs, assez simple pour être relu en entier ici.
use crate::devices::Driver;
use crate::layout::key_named;
use crate::model::{Ext, Rgb, EXT, MAX_EXT_LEDS, NO_LED};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ADDR: ([u8; 4], u16) = ([127, 0, 0, 1], 6742);
const PROTOCOL: u32 = 3;
const MAX_PACKET: usize = 4 << 20;
/// Longueur maximale de ces prises dans OpenRGB : toute la bande s'allume, quelle que soit sa taille.
const ONE_COLOR: u32 = 30;

const COUNT: u32 = 0;
const DATA: u32 = 1;
const VERSION: u32 = 40;
const NAME: u32 = 50;
const LIST_CHANGED: u32 = 100;
const RESIZE_ZONE: u32 = 1000;
const UPDATE_LEDS: u32 = 1050;
const CUSTOM_MODE: u32 = 1100;

/// Couleurs par appareil : (nom, [(index de LED, couleur)]).
pub type Frame = Vec<(Arc<str>, Vec<(u16, Rgb)>)>;
/// (identifiant, nombre de LED, description)
pub type Zone = (String, u32, Ext);

/// Zones découvertes à la dernière connexion, à intégrer par le moteur.
static FOUND: Mutex<Option<Vec<Zone>>> = Mutex::new(None);
pub fn take_found() -> Option<Vec<Zone>> {
    FOUND.lock().unwrap().take()
}

/// Nombre de LED voulu pour chaque prise ARGB, gardé d'une connexion à l'autre : (identifiant de zone, LED, demandé).
/// « Demandé » : l'utilisateur vient de le changer dans Prisme. Sinon, il ne sert que si OpenRGB l'a oublié.
pub type Size = (String, u32, bool);
static SIZES: Mutex<Vec<Size>> = Mutex::new(vec![]);
/// Après un changement, à suivre d'une reconnexion : la place de toutes les LED de l'appareil peut changer.
pub fn want(v: Vec<Size>) {
    *SIZES.lock().unwrap() = v;
}

struct Device {
    index: u32,
    leds: usize,
    colors: Vec<Rgb>,
    /// Le mode « couleurs directes » n'est demandé qu'aux appareils réellement utilisés.
    ready: bool,
}

pub struct OpenRgb {
    s: TcpStream,
    devices: HashMap<String, Device>,
    buf: Vec<u8>,
}

fn packet(dev: u32, id: u32, data: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(16 + data.len());
    p.extend(b"ORGB");
    for v in [dev, id, data.len() as u32] {
        p.extend(v.to_le_bytes());
    }
    p.extend(data);
    p
}

/// Lecture bornée : une réponse tronquée ou absurde donne `None`, jamais une panique.
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn text(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        let b = self.take(n)?;
        let s = String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default());
        Some(s.chars().filter(|c| !c.is_control()).take(80).collect())
    }
}

struct ParsedZone {
    name: String,
    first: u16,
    count: u32,
    range: (u32, u32),
    cols: u16,
    cells: Vec<u16>,
}
struct Parsed {
    name: String,
    twin: &'static str,
    leds: usize,
    zones: Vec<ParsedZone>,
    keys: Vec<u16>,
    /// Couleurs actuelles selon OpenRGB.
    colors: Vec<Rgb>,
}

fn parse(data: &[u8], proto: u32) -> Option<Parsed> {
    let mut r = Reader(data);
    r.u32()?; // taille totale
    let board = r.u32()? == 0;
    let name = r.text()?;
    let vendor = if proto >= 1 { r.text()? } else { String::new() };
    let who = format!("{name} {vendor}").to_lowercase();
    let twin = if who.contains("wooting") { "kb" } else if board && who.contains("gigabyte") { "dled1" } else { "" };
    for _ in 0..4 {
        r.text()?; // description, version, numéro de série, emplacement
    }
    let modes = r.u16()?;
    r.u32()?;
    for _ in 0..modes {
        r.text()?;
        r.take(if proto >= 3 { 48 } else { 36 })?;
        let n = r.u16()? as usize;
        r.take(n * 4)?;
    }
    let mut zones = vec![];
    let mut first = 0u32;
    for _ in 0..r.u16()? {
        let zname = r.text()?;
        r.u32()?; // type
        let range = (r.u32()?, r.u32()?.min(MAX_EXT_LEDS));
        let range = if range.1 > range.0 { range } else { (0, 0) };
        let count = r.u32()?;
        let len = r.u16()? as usize;
        let mut m = Reader(r.take(len)?);
        let (mut cols, mut cells) = (0, vec![]);
        if len >= 8 {
            let (h, w) = (m.u32()? as usize, m.u32()? as usize);
            if (1..=256).contains(&w) && (1..=256).contains(&h) && m.0.len() / 4 >= w * h && w * h <= 8192 {
                cols = w as u16;
                cells = m.0.chunks_exact(4).take(w * h).map(|c| u32::from_le_bytes(c.try_into().unwrap()).min(NO_LED as u32) as u16).collect();
            }
        }
        zones.push(ParsedZone { name: zname, first: u16::try_from(first).ok()?, count, range, cols, cells });
        first = first.checked_add(count)?;
    }
    let mut keys = vec![];
    for _ in 0..r.u16()? {
        keys.push(key_named(&r.text()?).unwrap_or(NO_LED));
        r.u32()?;
    }
    let n = r.u16()? as usize;
    let colors = r.take(n * 4)?.chunks_exact(4).map(|c| [c[0], c[1], c[2]]).collect();
    Some(Parsed { name, colors, twin, leds: keys.len(), zones, keys })
}

fn describe(p: &Parsed, name: &str) -> Vec<Zone> {
    // une prise ARGB est annoncée vide tant que personne n'a dit combien de LED y sont branchées
    let zones = p.zones.iter().enumerate().filter(|(_, z)| z.count > 0 || z.range.1 > 0);
    zones
        .map(|(i, z)| {
            let count = z.count.min(MAX_EXT_LEDS);
            let mut keys: Vec<u16> = p.keys.iter().skip(z.first as usize).take(count as usize).copied().collect();
            if keys.iter().all(|k| *k == NO_LED) {
                keys.clear();
            }
            (format!("{EXT}{name}:{i}"), count, Ext {
                device: name.into(), zone: z.name.clone(), first: z.first, cols: z.cols, cells: z.cells.clone(), keys, twin: p.twin.into(),
                range: z.range, size: if z.range.1 > 0 { count } else { 0 },
            })
        })
        .collect()
}

impl OpenRgb {
    fn ask(&mut self, dev: u32, id: u32, data: &[u8]) -> Option<Vec<u8>> {
        self.s.write_all(&packet(dev, id, data)).ok()?;
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            let mut h = [0u8; 16];
            self.s.read_exact(&mut h).ok()?;
            let f = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
            let n = f(12) as usize;
            if &h[..4] != b"ORGB" || n > MAX_PACKET {
                return None;
            }
            let mut d = vec![0; n];
            self.s.read_exact(&mut d).ok()?;
            if f(8) == id && f(4) == dev {
                return Some(d);
            }
        }
        None
    }
    fn connect(addr: SocketAddr) -> Option<(OpenRgb, Vec<Zone>)> {
        let s = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).ok()?;
        s.set_nodelay(true).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        s.set_write_timeout(Some(Duration::from_secs(1))).ok()?;
        let mut o = OpenRgb { s, devices: HashMap::new(), buf: vec![] };
        let v = o.ask(0, VERSION, &PROTOCOL.to_le_bytes())?;
        let proto = Reader(&v).u32()?.min(PROTOCOL);
        o.s.write_all(&packet(0, NAME, b"Prisme\0")).ok()?;
        let n = Reader(&o.ask(0, COUNT, &[])?).u32()?.min(64);
        let mut found = vec![];
        let sizes = SIZES.lock().unwrap().clone();
        for index in 0..n {
            let req = proto.to_le_bytes();
            let d = o.ask(index, DATA, if proto > 0 { &req } else { &[] })?;
            // un appareil illisible n'empêche pas d'utiliser les autres
            let Some(mut p) = parse(&d, proto) else { continue };
            // deux barrettes identiques : « RAM », « RAM 2 »
            let base = if p.name.is_empty() { "Appareil" } else { &p.name };
            let name = (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| !o.devices.contains_key(n))?;
            let mut asked = false;
            for (i, z) in p.zones.iter().enumerate() {
                let id = format!("{EXT}{name}:{i}");
                let want = if z.range.1 > 0 {
                    sizes.iter().find(|s| s.0 == id && (s.2 || z.count == 0)).map(|s| s.1.clamp(z.range.0, z.range.1)).filter(|w| *w != z.count)
                } else {
                    // Prise d'une seule couleur (cartes MSI) : OpenRGB la cache tant qu'elle n'a pas de taille.
                    (z.count == 0).then_some(ONE_COLOR)
                };
                let Some(want) = want else { continue };
                let mut b = (i as u32).to_le_bytes().to_vec();
                b.extend(want.to_le_bytes());
                o.s.write_all(&packet(index, RESIZE_ZONE, &b)).ok()?;
                asked = true;
            }
            if asked {
                std::thread::sleep(Duration::from_millis(200));
                p = parse(&o.ask(index, DATA, if proto > 0 { &req } else { &[] })?, proto)?;
            }
            found.extend(describe(&p, &name));
            o.devices.insert(name, Device { index, leds: p.leds, colors: p.colors, ready: false });
        }
        o.s.set_nonblocking(true).ok()?;
        Some((o, found))
    }
    /// (nom, couleurs) de chaque appareil au moment de la connexion.
    pub fn snapshot(&self) -> Vec<(&str, &[Rgb])> {
        let mut v: Vec<_> = self.devices.iter().map(|(n, d)| (d.index, n.as_str(), d.colors.as_slice())).collect();
        v.sort();
        v.into_iter().map(|(_, n, c)| (n, c)).collect()
    }
    /// Vide les messages reçus. Faux si la liste d'appareils a changé ou si la connexion est perdue.
    fn drain(&mut self) -> bool {
        let mut b = [0u8; 4096];
        loop {
            match self.s.read(&mut b) {
                Ok(0) => return false,
                Ok(n) => self.buf.extend(&b[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return false,
            }
            while self.buf.len() >= 16 {
                let f = |i: usize| u32::from_le_bytes(self.buf[i..i + 4].try_into().unwrap());
                let (id, n) = (f(8), f(12) as usize);
                if &self.buf[..4] != b"ORGB" || n > MAX_PACKET || id == LIST_CHANGED {
                    return false;
                }
                if self.buf.len() < 16 + n {
                    break;
                }
                self.buf.drain(..16 + n);
            }
        }
        true
    }
    fn write(&mut self, p: &[u8]) -> bool {
        self.s.set_nonblocking(false).is_ok() && self.s.write_all(p).is_ok() && self.s.set_nonblocking(true).is_ok()
    }
}

fn leds_packet(index: u32, total: usize, leds: &[(u16, Rgb)]) -> Vec<u8> {
    let mut d = vec![0u8; 6 + total * 4];
    let size = d.len() as u32;
    d[..4].copy_from_slice(&size.to_le_bytes());
    d[4..6].copy_from_slice(&(total as u16).to_le_bytes());
    for (i, c) in leds {
        if let Some(p) = d.get_mut(6 + *i as usize * 4..6 + *i as usize * 4 + 3) {
            p.copy_from_slice(c);
        }
    }
    packet(index, UPDATE_LEDS, &d)
}

impl Driver for OpenRgb {
    type Frame = Frame;
    fn open() -> Option<Self> {
        let (o, found) = Self::connect(ADDR.into())?;
        *FOUND.lock().unwrap() = Some(found);
        Some(o)
    }
    fn send(&mut self, f: &Frame) -> bool {
        if !self.drain() {
            return false;
        }
        for (name, leds) in f {
            let Some(d) = self.devices.get_mut(&**name) else { continue };
            let mut p = vec![];
            if !std::mem::replace(&mut d.ready, true) {
                p = packet(d.index, CUSTOM_MODE, &[]);
            }
            p.extend(leds_packet(d.index, d.leds, leds));
            if !self.write(&p) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn text(d: &mut Vec<u8>, s: &str) {
        d.extend((s.len() as u16 + 1).to_le_bytes());
        d.extend(s.as_bytes());
        d.push(0);
    }
    /// Clavier de 3 LED (matrice 2x2) et logo d'une LED.
    fn device(name: &str) -> Vec<u8> {
        let mut d = vec![0; 8];
        for s in [name, "Marque", "desc", "1.0", "", "HID"] {
            text(&mut d, s);
        }
        d.extend(1u16.to_le_bytes());
        d.extend([0; 4]);
        text(&mut d, "Direct");
        d.extend([0; 48]);
        d.extend(1u16.to_le_bytes());
        d.extend([9; 4]);
        d.extend(2u16.to_le_bytes());
        text(&mut d, "Clavier");
        for v in [2u32, 3, 3, 3] {
            d.extend(v.to_le_bytes());
        }
        d.extend(24u16.to_le_bytes());
        for v in [2u32, 2, 0, 1, u32::MAX, 2] {
            d.extend(v.to_le_bytes());
        }
        text(&mut d, "Logo");
        for v in [0u32, 1, 1, 1] {
            d.extend(v.to_le_bytes());
        }
        d.extend(0u16.to_le_bytes());
        d.extend(4u16.to_le_bytes());
        for k in ["Key: Escape", "Key: Q", "Key: Media Mute", "Logo"] {
            text(&mut d, k);
            d.extend([0; 4]);
        }
        d.extend(4u16.to_le_bytes());
        d.extend([0; 16]);
        let n = d.len() as u32;
        d[..4].copy_from_slice(&n.to_le_bytes());
        d
    }
    #[test]
    fn lecture_d_un_appareil() {
        let z = describe(&parse(&device("K"), 3).unwrap(), "K");
        assert_eq!(z.len(), 2);
        assert_eq!((z[0].0.as_str(), z[0].1, z[0].2.cols), ("orgb:K:0", 3, 2));
        assert_eq!(z[0].2.cells, [0, 1, NO_LED, 2]);
        assert_eq!(z[0].2.keys, [0, 43, NO_LED]);
        assert_eq!((z[1].1, z[1].2.first, z[1].2.keys.len()), (1, 3, 0));
    }
    /// Une prise ARGB est annoncée vide : elle doit apparaître, puis prendre la taille demandée.
    #[test]
    fn prise_argb() {
        let board = |n: u32, one: u32| {
            let mut d = vec![0; 8];
            for s in ["Carte", "MSI", "", "", "", ""] {
                text(&mut d, s);
            }
            d.extend([0; 6]); // aucun mode
            d.extend(3u16.to_le_bytes());
            for (name, v) in [("JRAINBOW1", [1u32, 0, 240, n]), ("Fixe", [1, 8, 8, 8]), ("JRAINBOW2", [0, one, one, one])] {
                text(&mut d, name);
                v.iter().for_each(|v| d.extend(v.to_le_bytes()));
                d.extend(0u16.to_le_bytes());
            }
            let all = n + 8 + one;
            d.extend((all as u16).to_le_bytes());
            for _ in 0..all {
                text(&mut d, "LED");
                d.extend([0; 4]);
            }
            d.extend((all as u16).to_le_bytes());
            d.extend(vec![0; all as usize * 4]);
            d
        };
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let forget = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let lost = forget.clone();
        std::thread::spawn(move || {
            let mut size = [0; 3];
            for s in l.incoming() {
                let mut s = s.unwrap();
                if lost.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    size = [0; 3];
                }
                let mut h = [0u8; 16];
                while s.read_exact(&mut h).is_ok() {
                    let f = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
                    let mut d = vec![0; f(12) as usize];
                    s.read_exact(&mut d).unwrap();
                    let r = match f(8) {
                        VERSION => 3u32.to_le_bytes().to_vec(),
                        COUNT => 1u32.to_le_bytes().to_vec(),
                        DATA => board(size[0], (size[2] > 0) as u32),
                        RESIZE_ZONE => {
                            size[d[0] as usize] = u32::from_le_bytes(d[4..].try_into().unwrap());
                            continue;
                        }
                        _ => continue,
                    };
                    s.write_all(&packet(f(4), f(8), &r)).unwrap();
                }
            }
        });
        let (_, z) = OpenRgb::connect(addr).unwrap();
        assert_eq!((z[2].2.zone.as_str(), z[2].1, z[2].2.first), ("JRAINBOW2", 1, 8), "la prise cachée apparaît toute seule");
        assert_eq!((z[0].1, z[0].2.range, z[0].2.size, z[1].1, z[1].2.range, z[1].2.first), (0, (0, 240), 0, 8, (0, 0), 0));
        let mut c = crate::model::Config { openrgb: true, ..Default::default() };
        assert!(c.merge_ext(z, |_| false));
        c.normalize();
        assert!(!c.resized());
        c.zones.get_mut("orgb:Carte:0").unwrap().leds = 30;
        assert!(c.resized());
        want(c.sizes());
        let (_, z) = OpenRgb::connect(addr).unwrap();
        assert_eq!((z[0].1, z[1].2.first), (30, 30), "les LED suivantes sont décalées");
        assert!(c.merge_ext(z, |_| false) && !c.resized());
        want(c.sizes());
        // OpenRGB a perdu ses tailles : Prisme les redonne tout seul
        forget.store(true, std::sync::atomic::Ordering::Relaxed);
        let (_, z) = OpenRgb::connect(addr).unwrap();
        assert_eq!(z[0].1, 30, "taille perdue");
        assert!(!c.merge_ext(z, |_| false));
        // une taille changée dans OpenRGB lui-même est respectée
        want(vec![("orgb:Carte:0".into(), 12, false)]);
        assert_eq!(OpenRgb::connect(addr).unwrap().1[0].1, 30);
    }
    #[test]
    fn donnees_tronquees_ou_corrompues() {
        let d = device("K");
        for n in 0..d.len() {
            let _ = parse(&d[..n], 3);
        }
        for i in 0..d.len() {
            for v in [0, 0x7f, 0xff] {
                let mut c = d.clone();
                c[i] = v;
                if let Some(p) = parse(&c, 3) {
                    describe(&p, "K");
                }
            }
        }
    }
    #[test]
    fn dialogue_complet_avec_un_serveur() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            loop {
                let mut h = [0u8; 16];
                if s.read_exact(&mut h).is_err() {
                    return;
                }
                let f = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
                let (dev, id) = (f(4), f(8));
                let mut d = vec![0; f(12) as usize];
                s.read_exact(&mut d).unwrap();
                let r = match id {
                    VERSION => Some(6u32.to_le_bytes().to_vec()),
                    COUNT => Some(2u32.to_le_bytes().to_vec()),
                    DATA => Some(device("RAM")),
                    _ => None,
                };
                if let Some(r) = r {
                    s.write_all(&packet(dev, id, &r)).unwrap();
                } else {
                    tx.send((dev, id, d)).unwrap();
                }
                if id == UPDATE_LEDS {
                    s.write_all(&packet(0, LIST_CHANGED, &[])).unwrap();
                }
            }
        });
        let (mut o, found) = OpenRgb::connect(addr).unwrap();
        // deux appareils homonymes restent distincts
        assert_eq!(found.iter().map(|z| z.0.as_str()).collect::<Vec<_>>(), ["orgb:RAM:0", "orgb:RAM:1", "orgb:RAM 2:0", "orgb:RAM 2:1"]);
        assert!(o.send(&vec![("RAM 2".into(), vec![(1, [1, 2, 3]), (900, [9; 3])]), ("absent".into(), vec![])]));
        let get = || rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(get(), (0, NAME, b"Prisme\0".to_vec()));
        assert_eq!(get(), (1, CUSTOM_MODE, vec![]));
        let mut want = vec![22, 0, 0, 0, 4, 0];
        want.extend([0, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(get(), (1, UPDATE_LEDS, want));
        // la liste a changé : la connexion est abandonnée puis refaite par le fil d'envoi
        std::thread::sleep(Duration::from_millis(100));
        assert!(!o.send(&vec![]));
    }
}
