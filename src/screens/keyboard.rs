//! Écran intégré du clavier YUNZII AL80, 96 × 160, branché en USB.
//!
//! Chaque image envoyée est rangée dans la mémoire de l'écran, qui s'use sans doute : Prisme n'envoie
//! que ce qui change, et jamais en continu. L'horloge, elle, ne demande aucune écriture d'image.
//! Seules les commandes d'affichage 0x40 à 0x42 existent ici : aucune mise à jour du clavier n'est possible.
//! Protocole : github.com/snackdriven/al80-lcd (MIT).
use super::canvas::{Canvas, Painter};
use super::drive::Job;
use super::*;
use crate::al80::{self, Link as _, Turn};
use crate::hid::{enumerate, Hid};
use std::time::{Duration, Instant};

pub const ID: &str = "al80";
pub const SIZE: (u32, u32) = (96, 160);
/// Délai entre deux envois d'une même composition, dont seules les mesures ont changé.
pub const EVERY: Duration = Duration::from_secs(300);
/// Délai avant de renvoyer une image après une reconnexion.
const AGAIN: Duration = Duration::from_secs(60);
/// L'écran en accepte 160, mais chaque image prend plus d'une seconde à envoyer.
pub const MAX_FRAMES: usize = 48;
pub const FPS: u32 = 8;

const ANNOUNCE: u8 = 0x40;
const DATA: u8 = 0x41;
const FINISH: u8 = 0x42;
const TIME: u8 = 0x09;
const DATE: u8 = 0x0a;
const HOME: u8 = 0x0b;
const ADD_PICTURE: u8 = 0x0c;
const DELETE_PICTURE: u8 = 0x0e;
const SHOW_GIF: u8 = 0x0f;
const EVENT: u8 = 0x10;
const FRAME_LEN: u8 = 0x11;
const GIF_COUNT: u8 = 0x12;
const GIF_FPS: u8 = 0x13;
/// Page GIF : ni l'animation de démarrage (0), ni la page d'accueil (2).
const GIF_PAGE: u8 = 1;
const BLOCK: usize = 56;
const BANK: usize = 1024;

const READY: u8 = 0x55;
const LOST: &str = "L'écran du clavier ne répond plus";

/// Liaison avec le clavier : le vrai, ou un faux pour les tests.
pub trait Wire {
    /// Envoie un rapport et rend l'octet d'accusé de réception.
    fn put(&self, r: &[u8; 64]) -> Option<u8>;
    fn alive(&self) -> bool;
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
impl Wire for Hid {
    fn put(&self, r: &[u8; 64]) -> Option<u8> {
        let mut b = vec![0];
        b.extend(r);
        if !self.write(&b, 500) {
            return None;
        }
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(500) {
            // l'éclairage passe par la même liaison : ignorer ses réponses
            if let Some(e) = self.read(100).filter(|e| e.len() > 7 && e[1..4] == r[..3]) {
                return Some(e[7]);
            }
        }
        None
    }
    fn alive(&self) -> bool {
        self.ask(&[8, 3, 2]).is_some()
    }
}

fn crc(b: &[u8]) -> [u8; 2] {
    let mut c = 0xffffu16;
    for v in b {
        c ^= *v as u16;
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xa001 } else { c >> 1 };
        }
    }
    c.to_be_bytes()
}
fn report(op: u8, offset: usize, len: usize, data: &[u8]) -> [u8; 64] {
    let mut r = [0; 64];
    let [lo, hi] = (offset as u16).to_le_bytes();
    r[..4].copy_from_slice(&[op, lo, hi, len as u8]);
    r[7..7 + data.len()].copy_from_slice(data);
    let sum = r.iter().map(|v| *v as u16).sum::<u16>().to_le_bytes();
    r[4..6].copy_from_slice(&sum);
    r
}
/// Commande de l'écran, avec la longueur annoncée de ses données.
fn command(kind: u8, len: usize, data: &[u8]) -> Vec<u8> {
    let [hi, lo] = (len as u16).to_be_bytes();
    let c = crc(&[kind, hi, lo]);
    [&[0xa5, 0x5a, kind, hi, lo, c[0], c[1]], data].concat()
}
/// Couleurs sur 16 bits, octet fort d'abord, ligne par ligne.
pub fn pixels(c: &Canvas) -> Vec<u8> {
    c.px.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| (((*r as u16) >> 3 << 11) | ((*g as u16) >> 2 << 5) | (*b as u16 >> 3)).to_be_bytes()).collect()
}

pub struct Lcd<W: Wire> {
    w: W,
    /// L'image affichée est la nôtre : la remplacer au lieu de remplir la mémoire de l'écran.
    ours: bool,
}
type Done = Result<(), String>;

pub fn open() -> Result<Lcd<Hid>, String> {
    let i = enumerate(|v, p| (v, p) == al80::USB).into_iter().find(al80::is_control).ok_or("Écran détecté, mais Windows n'y donne pas accès.")?;
    if i.output_len < 65 || i.input_len < 65 {
        return Err("Le micrologiciel de ce clavier ne donne pas accès à son écran.".into());
    }
    let h = Hid::open(&i).map_err(|_| "Un autre logiciel utilise cet écran. Ferme-le pour laisser la place à Prisme.")?;
    while h.read(1).is_some() {}
    Ok(Lcd::with(h))
}

impl<W: Wire> Lcd<W> {
    pub fn with(w: W) -> Self {
        Lcd { w, ours: false }
    }
    fn put(&self, r: [u8; 64], pause: u64) -> Done {
        // chaque bloc porte sa position : le répéter ne décale rien
        for _ in 0..4 {
            match self.w.put(&r) {
                Some(READY) => {
                    if pause > 0 {
                        self.w.wait(pause);
                    }
                    return Ok(());
                }
                // occupé
                Some(_) => self.w.wait(5),
                None => {}
            }
        }
        Err(LOST.into())
    }
    fn say(&self, op: u8, kind: u8, len: usize, data: &[u8], pause: u64) -> Done {
        let c = command(kind, len, data);
        self.put(report(op, 0, c.len(), &c), pause)
    }
    fn end(&self) -> Done {
        self.put(report(FINISH, 0, BLOCK, &[]), 30)
    }
    fn simple(&self, kind: u8) -> Done {
        let _turn = Turn::take();
        self.say(ANNOUNCE, kind, 0, &[], 30)?;
        self.end()
    }
    pub fn home(&self) -> Done {
        self.simple(HOME)
    }
    /// Met à l'heure l'horloge du clavier : [heure, minute, seconde], [année, jour de la semaine, mois, jour].
    pub fn clock(&self, time: [u8; 3], date: [u8; 4]) -> Done {
        let _turn = Turn::take();
        for (kind, data) in [(TIME, &time[..]), (DATE, &date[..])] {
            self.say(ANNOUNCE, kind, data.len(), &[], 60)?;
            self.put(report(DATA, 0, data.len(), data), 60)?;
            self.end()?;
        }
        Ok(())
    }
    /// Retire notre image. Seule celle affichée peut l'être.
    pub fn remove(&mut self) -> Done {
        if std::mem::take(&mut self.ours) {
            self.simple(DELETE_PICTURE)?;
            self.w.wait(60);
        }
        Ok(())
    }
    pub fn picture(&mut self, px: &[u8], tell: &dyn Fn(f32)) -> Done {
        self.remove()?;
        let _turn = Turn::take();
        // sans ces deux pauses, l'écran reçoit l'image mais ne l'affiche pas
        self.say(ANNOUNCE, EVENT, 1, &[1], 300)?;
        self.say(DATA, ADD_PICTURE, px.len(), &[], 30)?;
        for (n, b) in px.chunks(BLOCK).enumerate() {
            self.put(report(DATA, n * BLOCK, b.len(), b), 0)?;
            if n % 50 == 0 {
                tell((n * BLOCK) as f32 / px.len() as f32);
            }
        }
        self.end()?;
        self.ours = true;
        Ok(())
    }
    /// Range une animation, qui joue ensuite toute seule. Faux si `stop` l'a interrompue.
    pub fn animation(&mut self, frames: &[Vec<u8>], fps: u8, tell: &dyn Fn(f32), stop: &dyn Fn() -> bool) -> Result<bool, String> {
        self.remove()?;
        self.say(ANNOUNCE, GIF_COUNT, 2, &[GIF_PAGE, 0], 30)?;
        self.say(DATA, GIF_FPS, 2, &[GIF_PAGE, 0], 30)?;
        let mut sent = 0;
        for (n, f) in frames.iter().enumerate() {
            if stop() {
                break;
            }
            // l'éclairage du clavier peut passer entre deux images
            let _turn = Turn::take();
            // l'écran prépare sa mémoire à la première image, puis toutes les seize
            self.say(DATA, EVENT, 3, &[2, GIF_PAGE, n as u8], if n % 16 == 0 { 3000 } else { 30 })?;
            self.say(DATA, FRAME_LEN, f.len(), &[], 0)?;
            for bank in f.chunks(BANK) {
                for (k, b) in bank.chunks(BLOCK).enumerate() {
                    self.put(report(DATA, k * BLOCK, b.len(), b), 0)?;
                }
                self.w.wait(30);
            }
            sent = n + 1;
            tell(sent as f32 / frames.len() as f32);
        }
        let _turn = Turn::take();
        self.say(DATA, GIF_COUNT, 2, &[GIF_PAGE, sent as u8], 30)?;
        self.say(DATA, GIF_FPS, 2, &[GIF_PAGE, fps], 30)?;
        self.end()?;
        Ok(sent == frames.len())
    }
}

// ---------------------------------------------------------------- Pilotage

/// Mises en page en hauteur, sans l'heure : elle serait toujours en retard.
pub fn layouts() -> Vec<(&'static str, Vec<Widget>)> {
    let w = |info, look, y, size, c: u32| Widget { info, look, x: 0.5, y, size, color: [(c >> 16) as u8, (c >> 8) as u8, c as u8], ..Default::default() };
    vec![
        ("Mesures", vec![w(Info::Cpu, Look::Ring, 0.27, 0.68, 0x5ce1ff), w(Info::Gpu, Look::Ring, 0.73, 0.68, 0xff7ad9)]),
        ("Température", vec![w(Info::GpuTemp, Look::Ring, 0.5, 0.86, 0xffa14a)]),
        ("Vide", vec![]),
    ]
}
/// Réglages de départ : l'horloge du clavier, donc rien d'écrit dans sa mémoire.
pub fn first(name: &str) -> Screen {
    Screen { name: name.into(), widgets: layouts()[0].1.clone(), ..Default::default() }
}
/// Ce que Prisme dessine vraiment : ni l'heure ni les lumières, qui changent trop souvent.
pub fn drawn(s: &Screen, animated: bool) -> Screen {
    let mut s = s.clone();
    if !s.picture {
        s = Screen { back: Back::Color, palette: crate::model::stops(&[(0.0, 0)]), widgets: super::layouts()[0].1.clone(), ..Default::default() };
        s.widgets[0].size = 0.42;
        s.widgets[1].size = 0.13;
        return s;
    }
    if s.back == Back::Lights {
        s.back = Back::Gradient;
    }
    s.widgets.retain(|w| w.info != Info::Time && !(animated && w.info.is_level()));
    s
}

/// Dernier envoi : composition, moment, échecs de suite. Survit aux reconnexions.
#[derive(Default)]
pub struct Tried(Option<(String, Instant, u32)>);
impl Tried {
    fn note(&mut self, key: &str) {
        let n = self.0.as_ref().filter(|t| t.0 == key).map_or(0, |t| t.2);
        self.0 = Some((key.into(), Instant::now(), n + 1));
    }
    fn success(&mut self) {
        if let Some(t) = &mut self.0 {
            t.2 = 0;
        }
    }
    fn failures(&self, key: &str) -> u32 {
        self.0.as_ref().filter(|t| t.0 == key).map_or(0, |t| t.2)
    }
    /// Une nouvelle composition part tout de suite ; la même attend.
    fn may(&self, key: &str, wait: Duration) -> bool {
        self.0.as_ref().is_none_or(|t| t.0 != key || t.1.elapsed() >= wait)
    }
}

/// Animation déjà rangée dans l'écran : la revoir ne demande aucun envoi.
fn memo() -> std::path::PathBuf {
    local_dir().join("al80.txt")
}
fn key(s: &Screen) -> String {
    let file = std::fs::metadata(&s.media).ok().filter(|_| s.back == Back::Media).map(|m| (m.len(), m.modified().ok()));
    format!("{} {file:?}", serde_json::to_string(&(s.back, &s.palette, s.angle, &s.media, s.fill, s.brightness, &s.widgets)).unwrap_or_default())
}
fn now() -> ([u8; 3], [u8; 4]) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let day = if t.wDayOfWeek == 0 { 7 } else { t.wDayOfWeek as u8 };
    ([t.wHour as u8, t.wMinute as u8, t.wSecond as u8], [(t.wYear % 100) as u8, day, t.wMonth as u8, t.wDay as u8])
}

pub fn serve<W: Wire>(j: &Job, mut d: Lcd<W>) -> Done {
    let r = follow(j, &mut d);
    // rendre l'écran comme avant : sans notre image, sur l'horloge
    let _ = d.remove();
    let _ = d.home();
    r
}
fn follow<W: Wire>(j: &Job, d: &mut Lcd<W>) -> Done {
    let say = |phase, text: &str| j.say(State { size: SIZE, ..State::new(phase, text) });
    let tell = |p: f32| j.say(State { size: SIZE, progress: Some(p), ..State::new(Phase::Busy, "Envoi à l'écran…") });
    let (mut seen, mut since) = (j.cfg(), Instant::now());
    let (mut set, mut ping) = (None::<Instant>, Instant::now());
    // composition affichée, et ses pixels
    let mut shown: Option<(String, Vec<u8>)> = None;
    let mut home = false;
    let mut p = Painter::default();
    while !j.stopped() {
        std::thread::sleep(Duration::from_millis(100));
        let s = j.cfg();
        if s != seen {
            (seen, since) = (s.clone(), Instant::now());
        }
        if set.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
            let (t, day) = now();
            d.clock(t, day)?;
            set = Some(Instant::now());
        }
        if ping.elapsed() > Duration::from_secs(5) {
            ping = Instant::now();
            if !d.w.alive() {
                return Err(LOST.into());
            }
        }
        if !s.picture {
            if !home {
                d.remove()?;
                d.home()?;
                (home, shown) = (true, None);
            }
            say(Phase::On, "Connecté");
            continue;
        }
        // attendre la fin du geste : chaque envoi compte
        if since.elapsed() < Duration::from_millis(1500) {
            continue;
        }
        let k = key(&s);
        let same = shown.as_ref().is_some_and(|x| x.0 == k);
        if j.tried.lock().unwrap().failures(&k) >= 3 {
            say(Phase::Problem, "L'envoi de l'image a échoué. Désactive puis réactive l'écran pour réessayer.");
            continue;
        }
        let animated = s.back == Back::Media && !matches!(media::kind(&s.media), None | Some(media::Kind::Picture));
        if animated && same {
            say(Phase::On, "Connecté");
            continue;
        }
        if !j.tried.lock().unwrap().may(&k, if same { EVERY } else { AGAIN }) {
            if same {
                say(Phase::On, "Connecté");
            } else {
                say(Phase::Busy, "L'image sera renvoyée dans une minute.");
            }
            continue;
        }
        let live = j.hub.live.lock().unwrap().clone();
        let changed = || j.stopped() || j.cfg() != s;
        let mut c = Canvas::new(SIZE.0, SIZE.1);
        let mut frames = vec![];
        if s.back == Back::Media && !s.media.is_empty() {
            if animated {
                say(Phase::Busy, "Conversion…");
            }
            match media::frames(&s.media, SIZE.0, SIZE.1, s.fill, FPS, MAX_FRAMES, &changed) {
                Ok(f) => frames = f,
                Err(e) => {
                    if !changed() {
                        say(Phase::Problem, &e);
                        j.pause(Duration::from_secs(5), true);
                    }
                    continue;
                }
            }
        }
        let look = drawn(&s, frames.len() > 1);
        let mut out: Vec<Vec<u8>> = frames.iter().map(Some).chain(frames.is_empty().then_some(None)).map(|m| {
            p.draw(&mut c, &look, &live, m, &[]);
            pixels(&c)
        }).collect();
        if out.len() > 1 {
            let stored = std::fs::read_to_string(memo()).is_ok_and(|t| t == k);
            if !stored {
                j.tried.lock().unwrap().note(&k);
                let _ = std::fs::remove_file(memo());
                if !d.animation(&out, FPS as u8, &tell, &changed)? {
                    // interrompue par un nouveau réglage : pas un échec
                    j.tried.lock().unwrap().success();
                    (shown, home) = (None, false);
                    continue;
                }
                let _ = std::fs::create_dir_all(local_dir());
                let _ = std::fs::write(memo(), &k);
                j.tried.lock().unwrap().success();
            } else {
                d.remove()?;
            }
            d.simple(SHOW_GIF)?;
            shown = Some((k, vec![]));
        } else {
            let px = out.remove(0);
            // le même dessin n'est jamais renvoyé
            if shown.as_ref().is_none_or(|x| x.1 != px) {
                j.tried.lock().unwrap().note(&k);
                d.picture(&px, &tell)?;
                j.tried.lock().unwrap().success();
            }
            shown = Some((k, px));
        }
        home = false;
        say(Phase::On, "Connecté");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;
    use std::sync::{Arc, Mutex};

    /// Faux écran, écrit d'après les captures du logiciel d'origine.
    #[derive(Default)]
    struct State {
        pending: Option<(u8, Vec<u8>, usize, usize)>,
        pictures: Vec<Vec<u8>>,
        gif: Vec<Vec<u8>>,
        count: [u8; 2],
        clock: Vec<u8>,
        view: &'static str,
        sent: usize,
        busy: u32,
        cut: bool,
    }
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<State>>);
    impl Wire for Fake {
        fn alive(&self) -> bool {
            !self.0.lock().unwrap().cut
        }
        fn wait(&self, _: u64) {}
        fn put(&self, r: &[u8; 64]) -> Option<u8> {
            assert!((0x40..=0x42).contains(&r[0]), "commande interdite : {:02x}", r[0]);
            let mut s = self.0.lock().unwrap();
            if s.cut {
                return None;
            }
            // occupé de temps en temps : le bloc doit être répété
            s.busy += 1;
            if s.busy.is_multiple_of(97) {
                return Some(0x0f);
            }
            let sum = r.iter().map(|v| *v as u32).sum::<u32>() - r[4] as u32 - r[5] as u32;
            assert_eq!(sum as u16, u16::from_le_bytes([r[4], r[5]]));
            if r[0] == FINISH {
                return Some(READY);
            }
            let (at, d) = (u16::from_le_bytes([r[1], r[2]]) as usize, &r[7..7 + r[3] as usize]);
            if let Some((kind, mut buf, mut got, mut base)) = s.pending.take() {
                if kind == FRAME_LEN && at == 0 && got > 0 {
                    base += BANK;
                }
                buf[base + at..base + at + d.len()].copy_from_slice(d);
                got += d.len();
                if got < buf.len() {
                    s.pending = Some((kind, buf, got, base));
                } else {
                    match kind {
                        ADD_PICTURE => {
                            s.pictures.push(buf);
                            (s.view, s.sent) = ("image", s.sent + 1);
                        }
                        FRAME_LEN => s.gif.push(buf),
                        _ => s.clock.extend(buf),
                    }
                }
                return Some(READY);
            }
            assert_eq!(d[..2], [0xa5, 0x5a]);
            assert_eq!(crc(&d[2..5]), [d[5], d[6]]);
            let len = u16::from_be_bytes([d[3], d[4]]) as usize;
            match d[2] {
                ADD_PICTURE | FRAME_LEN | TIME | DATE => s.pending = Some((d[2], vec![0; len], 0, 0)),
                HOME => s.view = "horloge",
                SHOW_GIF => s.view = "gif",
                DELETE_PICTURE => {
                    assert_eq!(s.view, "image", "seule notre image affichée peut être retirée");
                    s.pictures.pop();
                }
                GIF_COUNT => {
                    assert_eq!(d[7], GIF_PAGE);
                    if d[8] == 0 {
                        s.gif.clear();
                    }
                    s.count[0] = d[8];
                }
                GIF_FPS => s.count[1] = d[8],
                EVENT => {}
                k => panic!("commande inconnue {k:02x}"),
            }
            Some(READY)
        }
    }
    fn start(cfg: Screen) -> (Arc<Job>, Fake, std::thread::JoinHandle<Done>) {
        let (j, f) = (Job::new("al80".into(), cfg, Arc::default()), Fake::default());
        let (w, d) = (j.clone(), Lcd::with(f.clone()));
        (j, f, std::thread::spawn(move || serve(&w, d)))
    }
    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn paquets_identiques_au_logiciel_d_origine() {
        // captures publiées dans al80-lcd
        let c = command(EVENT, 1, &[1]);
        assert_eq!(report(ANNOUNCE, 0, c.len(), &c)[..15], [0x40, 0, 0, 8, 0xcf, 2, 0, 0xa5, 0x5a, 0x10, 0, 1, 0xc5, 0xb1, 1]);
        let c = command(ADD_PICTURE, 30720, &[]);
        assert_eq!(report(DATA, 0, c.len(), &c)[..14], [0x41, 0, 0, 7, 0x21, 3, 0, 0xa5, 0x5a, 0x0c, 0x78, 0, 0xc3, 0x93]);
        assert_eq!(report(FINISH, 0, BLOCK, &[])[..5], [0x42, 0, 0, 0x38, 0x7a]);
    }
    #[test]
    fn horloge_puis_image() {
        let (j, f, t) = start(first("x"));
        until("horloge", || f.0.lock().unwrap().view == "horloge");
        {
            let s = f.0.lock().unwrap();
            assert!(s.clock.len() == 7 && s.clock[0] < 24 && (1..=7).contains(&s.clock[4]) && (1..=12).contains(&s.clock[5]));
            assert_eq!(s.sent, 0, "aucune image écrite par défaut");
        }
        // un geste continu ne donne qu'un envoi
        for k in 0..10 {
            let mut c = j.cfg.lock().unwrap();
            (c.picture, c.back, c.widgets) = (true, Back::Color, vec![]);
            c.palette = vec![Stop { pos: 0.0, color: [255, 0, k] }];
            drop(c);
            std::thread::sleep(Duration::from_millis(20));
        }
        until("image", || f.0.lock().unwrap().sent == 1);
        assert_eq!(f.0.lock().unwrap().pictures[0][..2], [0xf8, 1]);
        // une mesure qui bouge attend son tour
        j.cfg.lock().unwrap().widgets = layouts()[0].1.clone();
        until("mesures", || f.0.lock().unwrap().sent == 2);
        j.hub.live.lock().unwrap().cpu = 0.7;
        std::thread::sleep(Duration::from_millis(1800));
        {
            let s = f.0.lock().unwrap();
            assert_eq!((s.sent, s.pictures.len()), (2, 1), "l'ancienne image est remplacée, pas ajoutée");
        }
        j.stop.store(true, Relaxed);
        t.join().unwrap().unwrap();
        let s = f.0.lock().unwrap();
        assert_eq!((s.pictures.len(), s.view), (0, "horloge"));
    }
    #[test]
    fn animation_rangee_par_blocs() {
        let f = Fake::default();
        let mut d = Lcd::with(f.clone());
        let frames: Vec<Vec<u8>> = (0..18u32).map(|n| (0..30720u32).map(|i| (i / 7 + n * 31) as u8).collect()).collect();
        assert!(d.animation(&frames, 8, &|_| {}, &|| false).unwrap());
        {
            let s = f.0.lock().unwrap();
            assert!(s.gif == frames && s.count == [18, 8]);
        }
        // interrompue : ce qui est rangé reste lisible
        let n = std::cell::Cell::new(0);
        assert!(!d.animation(&frames, 8, &|_| {}, &|| { n.set(n.get() + 1); n.get() > 3 }).unwrap());
        let s = f.0.lock().unwrap();
        assert_eq!((s.gif.len(), s.count[0]), (3, 3));
    }
    #[test]
    fn cable_debranche_et_echecs() {
        let f = Fake::default();
        f.0.lock().unwrap().cut = true;
        assert_eq!(Lcd::with(f).home().unwrap_err(), LOST);
        let mut t = Tried::default();
        assert!(t.may("a", AGAIN));
        t.note("a");
        assert!(!t.may("a", AGAIN) && t.may("b", AGAIN) && t.may("a", Duration::ZERO));
        t.note("a");
        t.note("a");
        assert_eq!((t.failures("a"), t.failures("b")), (3, 0));
        t.success();
        assert_eq!(t.failures("a"), 0);
    }
}
