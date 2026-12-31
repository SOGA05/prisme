//! Un fil par écran activé : connexion, dessin, envoi, reprise après un débranchement.
use super::canvas::{Canvas, Painter};
use super::media::{self, Media};
use super::tryx::{self, Device, Want};
use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Ce que tous les écrans partagent.
#[derive(Default)]
pub struct Hub {
    pub live: Mutex<Live>,
    pub lights: Mutex<Vec<Rgb>>,
    pub states: Mutex<States>,
    /// Lumières éteintes par le verrouillage, l'inactivité ou l'utilisateur.
    pub dark: AtomicBool,
}
/// Un écran : ses réglages, mis à jour en direct, et son fil.
pub struct Job {
    pub id: String,
    pub cfg: Mutex<Screen>,
    pub stop: AtomicBool,
    pub hub: Arc<Hub>,
    /// Média dont l'envoi a échoué : il n'est pas retenté tout seul.
    failed: Mutex<Option<String>>,
    pub(super) tried: Mutex<keyboard::Tried>,
}
impl Job {
    pub fn new(id: String, cfg: Screen, hub: Arc<Hub>) -> Arc<Job> {
        Arc::new(Job { id, cfg: Mutex::new(cfg), stop: AtomicBool::new(false), hub, failed: Mutex::new(None), tried: Mutex::default() })
    }
    pub(super) fn say(&self, s: State) {
        self.hub.states.lock().unwrap().insert(self.id.clone(), s);
    }
    fn update(&self, f: impl FnOnce(&mut State)) {
        f(self.hub.states.lock().unwrap().entry(self.id.clone()).or_default());
    }
    pub(super) fn cfg(&self) -> Screen {
        self.cfg.lock().unwrap().clone()
    }
    pub(super) fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
    /// Pause interrompue par l'arrêt ou par un nouveau réglage.
    pub(super) fn pause(&self, d: Duration, on_change: bool) {
        let (t, c) = (Instant::now(), self.cfg());
        while t.elapsed() < d && !self.stopped() && !(on_change && *self.cfg.lock().unwrap() != c) {
            std::thread::sleep(Duration::from_millis(100).min(d));
        }
    }
}

/// Garde un écran allumé, quoi qu'il arrive au câble.
pub fn run(j: &Job) {
    let mut short = 0;
    while !j.stopped() {
        let Some(f) = detect().into_iter().find(|f| f.id == j.id) else {
            j.say(State::new(Phase::Problem, "Écran débranché"));
            j.pause(Duration::from_secs(3), false);
            continue;
        };
        j.say(State::new(Phase::Busy, "Connexion…"));
        let t = Instant::now();
        let r = match f.link {
            _ if !f.supported => Err("Prisme ne sait pas encore piloter ce modèle.".into()),
            Link::Tryx => panel(j),
            Link::Usb { vid, pid } => usb(j, vid, pid),
            Link::Al80 => keyboard::open().and_then(|d| keyboard::serve(j, d)),
        };
        if let (Err(e), false) = (r, j.stopped()) {
            j.say(State::new(Phase::Problem, e));
            // un écran qui décroche en boucle est laissé au repos plus longtemps
            short = if t.elapsed() > Duration::from_secs(30) { 0 } else { short + 1 };
            j.pause(Duration::from_secs(if short > 3 { 60 } else { 5 }), true);
        }
    }
}

// ---------------------------------------------------------------- Écrans dessinés image par image

/// Un fichier peut arriver après coup : disque pas encore prêt à l'ouverture de session, ffmpeg installé entre-temps.
const AGAIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });

/// Dessine tant que l'écran répond. `size` donne la taille à dessiner, `show` envoie l'image.
fn paint(j: &Job, mut size: impl FnMut(&Screen) -> Result<(u32, u32), String>, mut show: impl FnMut(&Canvas, &Screen) -> Result<(), String>, resend: Duration) -> Result<(), String> {
    let (mut p, mut c) = (Painter::default(), Canvas::default());
    let mut media: Option<Media> = None;
    // média illisible : (fichier, raison, dernier essai)
    let mut broken: Option<(String, String, Instant)> = None;
    let mut before: Option<(Screen, Live, bool, Vec<Rgb>)> = None;
    let mut sent = Instant::now() - Duration::from_secs(99);
    let (mut count, mut count_at) = (0u32, Instant::now());
    while !j.stopped() {
        let t = Instant::now();
        let s = j.cfg();
        let (w, h) = size(&s)?;
        c.resize(w, h);
        let mut fresh = false;
        if s.back == Back::Media && !s.media.is_empty() {
            if !media.as_ref().is_some_and(|m| m.is(&s.media, w, h, s.fill)) && broken.as_ref().is_none_or(|b| b.0 != s.media || b.2.elapsed() > AGAIN) {
                media = None;
                match Media::open(&s.media, w, h, s.fill) {
                    Ok(m) => (media, broken, fresh) = (Some(m), None, true),
                    Err(e) => broken = Some((s.media.clone(), e, Instant::now())),
                }
            }
            match media.as_mut().map(|m| m.advance(t)) {
                Some(Ok(new)) => fresh |= new,
                Some(Err(e)) => (media, broken) = (None, Some((s.media.clone(), e, Instant::now()))),
                None => {}
            }
        } else {
            (media, broken) = (None, None);
        }
        let dark = s.follow && j.hub.dark.load(Relaxed);
        let live = j.hub.live.lock().unwrap().clone();
        let lights = if s.back == Back::Lights { j.hub.lights.lock().unwrap().clone() } else { vec![] };
        let state = (s, live, dark, lights);
        let changed = fresh || before.as_ref() != Some(&state);
        if changed || t - sent > resend {
            let (s, live, _, lights) = &state;
            if dark {
                c.px.fill(0);
            } else if changed {
                p.draw(&mut c, s, live, media.as_ref().map(|m| &m.canvas), lights);
            }
            show(&c, s)?;
            sent = t;
            count += 1;
        }
        if count_at.elapsed() >= Duration::from_secs(1) {
            let fps = count as f32 / count_at.elapsed().as_secs_f32();
            (count, count_at) = (0, Instant::now());
            j.update(|x| x.fps = fps);
        }
        let problem = broken.as_ref().map(|b| b.1.clone());
        j.update(|x| {
            (x.size, x.progress) = ((w, h), None);
            (x.phase, x.text) = problem.map_or((Phase::On, "Connecté".into()), |e| (Phase::Problem, e));
        });
        let quick = !dark && (state.0.moving() || media.as_ref().is_some_and(|m| m.moving()));
        let period = Duration::from_secs_f32(if quick { 1.0 / state.0.fps as f32 } else { 0.1 });
        before = Some(state);
        std::thread::sleep(period.saturating_sub(t.elapsed()).max(Duration::from_millis(1)));
    }
    c.px.fill(0);
    let _ = show(&c, &j.cfg());
    Ok(())
}

fn usb(j: &Job, vid: u16, pid: u16) -> Result<(), String> {
    use cryo_core::materiel;
    let d = materiel::detecter().into_iter().find(|d| (d.modele.vid, d.modele.pid) == (vid, pid)).ok_or("Écran détecté, mais Windows n'y donne pas accès.")?;
    let e = materiel::ouvrir(&d, false).map_err(|e| {
        let e = e.to_string();
        if e.contains("WinUSB") {
            "Cet écran a besoin du pilote WinUSB : installe le logiciel de la marque une fois, ou l'outil Zadig.".to_string()
        } else {
            format!("L'écran ne répond pas ({e}). Ferme le logiciel de la marque s'il est ouvert.")
        }
    })?;
    let e = std::cell::RefCell::new(e);
    let mut img = cryo_core::Image::unie(1, 1, [0; 3]);
    paint(
        j,
        |s| Ok(e.borrow().canevas(s.rotation)),
        |c, s| {
            (img.largeur, img.hauteur) = (c.w, c.h);
            img.rgb.clone_from(&c.px);
            e.borrow_mut().envoyer(&img, s.rotation).map_err(|e| format!("L'écran ne répond plus ({e})."))
        },
        // sans nouvelles images, ces écrans reviennent à leur logo
        Duration::from_millis(500),
    )
}

// ---------------------------------------------------------------- Écran à mémoire (TRYX PANORAMA)

/// Médias déjà convertis et rangés sur l'écran : évite de renvoyer deux fois le même fichier.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Library(BTreeMap<String, String>);
impl Library {
    fn path() -> std::path::PathBuf {
        local_dir().join("medias.json")
    }
    fn load() -> Library {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(local_dir());
        let _ = std::fs::write(Self::path(), serde_json::to_vec_pretty(&self.0).unwrap_or_default());
    }
    fn key(path: &str, fill: bool) -> Option<String> {
        let m = std::fs::metadata(path).ok()?;
        let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        Some(format!("{path}|{t}|{}|{fill}", m.len()))
    }
}

fn panel(j: &Job) -> Result<(), String> {
    let free = || match tryx::rival() {
        Some(n) => Err(format!("{n} utilise cet écran. Ferme-le pour que Prisme prenne la main.")),
        None => Ok(()),
    };
    free()?;
    let _owner = tryx::usb::Owner::take().ok_or("TRYX Control utilise cet écran. Ferme-le pour que Prisme prenne la main.")?;
    let d = Device::connect(tryx::usb::UsbPrint::open()?)?;
    serve(j, d, &free)
}

fn serve<T: tryx::Transport>(j: &Job, mut d: Device<T>, free: &dyn Fn() -> Result<(), String>) -> Result<(), String> {
    let mut state = State { size: detect::tryx_size(), ..State::new(Phase::On, format!("Connecté, micrologiciel {}", d.firmware.trim_start_matches('v'))) };
    state.stored = d.catalog()?;
    tryx::describe(&d.config()?, &mut state);
    j.say(state.clone());
    let mut lib = Library::load();
    let (mut seen, mut since) = (j.cfg(), Instant::now() - Duration::from_secs(1));
    // dernière demande traitée, réussie ou non : un échec n'est jamais répété en boucle
    let mut done: Option<Screen> = None;
    let mut absent: Option<Instant> = None;
    let mut shown: Vec<Info> = vec![];
    let (mut ping, mut metrics, mut looked, mut lease) = (Instant::now(), Instant::now(), Instant::now(), false);
    while !j.stopped() {
        let s = j.cfg();
        if s != seen {
            (seen, since) = (s.clone(), Instant::now());
        }
        // un fichier introuvable est attendu, sans rien renvoyer à l'écran d'ici là
        if absent.is_some_and(|t| t.elapsed() > AGAIN) {
            absent = Some(Instant::now());
            if std::path::Path::new(&s.media).is_file() {
                (absent, done) = (None, None);
            }
        }
        // attendre la fin du geste : chaque réglage est écrit dans la mémoire de l'écran
        if done.as_ref() != Some(&s) && since.elapsed() > Duration::from_millis(500) {
            done = Some(s.clone());
            let mut problem = apply(j, &mut d, &s, &mut lib, &mut state).err();
            if let Some(e) = problem.take_if(|e| !e.ends_with('.')) {
                return Err(e);
            }
            absent = (!s.media.is_empty() && !std::path::Path::new(&s.media).is_file()).then(Instant::now);
            let live = j.hub.live.lock().unwrap().clone();
            if !(shown.is_empty() && s.panel.infos.is_empty()) {
                shown = s.panel.infos.clone();
                if !accepted(d.set_overlay(tryx::overlay(&shown, s.color, &live)))? {
                    problem = Some(give_up(&mut d, &mut shown)?);
                }
            }
            (state.phase, state.text) = match &problem {
                Some(e) => (Phase::Problem, e.clone()),
                None => (Phase::On, format!("Connecté, micrologiciel {}", d.firmware.trim_start_matches('v'))),
            };
            state.progress = None;
            j.say(state.clone());
        }
        let live = j.hub.live.lock().unwrap().clone();
        let mut ok = true;
        if !shown.is_empty() && metrics.elapsed() >= Duration::from_secs(1) {
            metrics = Instant::now();
            ok = accepted(d.send_metrics(&shown, &live))?;
        }
        if ping.elapsed() >= Duration::from_secs(2) {
            ping = Instant::now();
            if looked.elapsed() > Duration::from_secs(10) {
                looked = Instant::now();
                free()?;
            }
            lease = !lease;
            ok &= accepted(if lease && !shown.is_empty() { d.renew_overlay(tryx::overlay(&shown, s.color, &live)) } else { d.ping() })?;
        }
        if !ok && !shown.is_empty() {
            (state.phase, state.text) = (Phase::Problem, give_up(&mut d, &mut shown)?);
            j.say(state.clone());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // les infos ne sont plus tenues à jour : les retirer
    if !shown.is_empty() {
        let _ = d.set_overlay(Default::default());
    }
    Ok(())
}

/// Distingue un refus, sans gravité, d'une liaison perdue.
fn accepted(r: Result<(), String>) -> Result<bool, String> {
    match r {
        Err(e) if e == tryx::REFUSED => Ok(false),
        r => r.map(|_| true),
    }
}
/// Retire les infos refusées au lieu de se reconnecter en boucle.
fn give_up<T: tryx::Transport>(d: &mut Device<T>, shown: &mut Vec<Info>) -> Result<String, String> {
    shown.clear();
    d.flush()?;
    accepted(d.set_overlay(Default::default()))?;
    Ok("L'écran a refusé d'afficher ces infos.".into())
}

/// Un message terminé par un point s'adresse à l'utilisateur ; les autres signalent une liaison perdue.
fn apply<T: tryx::Transport>(j: &Job, d: &mut Device<T>, s: &Screen, lib: &mut Library, state: &mut State) -> Result<(), String> {
    let mut want = Want { media: None, light: s.panel.light, power: s.panel.power };
    let mut trouble = None;
    if !s.media.is_empty() {
        match upload(j, d, s, lib, state) {
            Ok(n) => want.media = Some(n),
            Err(e) if e.ends_with('.') => trouble = Some(e),
            Err(e) => return Err(e),
        }
    } else if !s.panel.stored.is_empty() {
        if state.stored.iter().any(|m| m.name == s.panel.stored) {
            want.media = Some(s.panel.stored.clone());
        } else {
            trouble = Some("Ce média n'est plus sur l'écran. Choisis-en un autre.".into());
        }
    }
    let c = d.apply(&want)?;
    tryx::describe(&c, state);
    trouble.map_or(Ok(()), Err)
}

fn upload<T: tryx::Transport>(j: &Job, d: &mut Device<T>, s: &Screen, lib: &mut Library, state: &mut State) -> Result<String, String> {
    let Some(key) = Library::key(&s.media, s.fill) else { return Err("Ce fichier n'existe plus. Choisis-en un autre.".into()) };
    if let Some(n) = lib.0.get(&key).filter(|n| state.stored.iter().any(|m| m.name == **n)) {
        return Ok(n.clone());
    }
    if j.failed.lock().unwrap().as_ref() == Some(&key) {
        return Err("L'envoi de ce fichier a échoué. Désactive puis réactive l'écran pour réessayer.".into());
    }
    let kind = media::kind(&s.media).ok_or("Ce format n'est pas pris en charge.")?;
    let tell = |text: &str, progress| j.update(|x| (x.phase, x.text, x.progress) = (Phase::Busy, text.into(), progress));
    tell("Conversion…", None);
    let name = tryx::new_name(kind);
    let tmp = local_dir().join(format!("{name}.tmp"));
    std::fs::create_dir_all(local_dir()).map_err(|e| format!("Le dossier de Prisme ne s'ouvre pas : {e}."))?;
    // la liaison doit rester vivante pendant la conversion
    let (w, h) = detect::tryx_size();
    let (src, out, fill) = (s.media.clone(), tmp.clone(), s.fill);
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    let t = std::thread::spawn(move || media::convert(&src, &out, w, h, fill, &|| c.load(Relaxed)));
    let mut lost = None;
    while !t.is_finished() {
        let now = j.cfg();
        if j.stopped() || now.media != s.media || now.fill != s.fill {
            cancel.store(true, Relaxed);
        }
        std::thread::sleep(Duration::from_millis(300));
        if lost.is_none() && !t.is_finished() {
            if let Err(e) = d.ping() {
                cancel.store(true, Relaxed);
                lost = Some(e);
            }
        }
    }
    let r = t.join().unwrap_or_else(|_| Err("La conversion a échoué.".into()));
    let _clean = Clean(tmp.clone());
    if let Some(e) = lost {
        return Err(e);
    }
    r.map_err(|e| if e.ends_with('.') { e } else { format!("{e}.") })?;
    let mut f = std::fs::File::open(&tmp).map_err(|e| format!("Le fichier converti est illisible : {e}."))?;
    let size = f.metadata().map_or(0, |m| m.len());
    *j.failed.lock().unwrap() = Some(key.clone());
    d.send(&name, &mut f, size, &mut |p| tell("Envoi à l'écran…", Some(p)))?;
    let _ = media::thumbnail(&s.media, &local_dir().join(format!("{}.jpg", name.trim_end_matches(".h264_2240x1080"))), 560, 270, s.fill);
    *j.failed.lock().unwrap() = None;
    let title = std::path::Path::new(&s.media).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let _ = std::fs::write(local_dir().join(format!("{}.jpg.txt", name.trim_end_matches(".h264_2240x1080"))), title);
    state.stored = d.catalog()?;
    lib.0.insert(key, name.clone());
    lib.save();
    Ok(name)
}
struct Clean(std::path::PathBuf);
impl Drop for Clean {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::tryx::tests::{fake, PLAYING};

    fn job(cfg: Screen) -> Arc<Job> {
        let j = Job::new("test".into(), cfg, Arc::default());
        *j.hub.live.lock().unwrap() = Live { cpu: 0.2, time: "10:00".into(), ..Default::default() };
        j
    }
    fn until(j: &Job, what: &str, f: impl Fn(&State) -> bool) -> State {
        let t = Instant::now();
        loop {
            let s = j.hub.states.lock().unwrap().get("test").cloned().unwrap_or_default();
            if f(&s) {
                return s;
            }
            assert!(t.elapsed() < Duration::from_secs(30), "{what} : {s:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn ecran_a_memoire_de_bout_en_bout() {
        let j = job(Screen { on: true, ..Default::default() });
        let (d, f) = fake();
        let w = j.clone();
        let t = std::thread::spawn(move || serve(&w, d, &|| Ok(())));
        // brancher Prisme ne change rien à l'écran
        let s = until(&j, "connexion", |s| s.phase == Phase::On && !s.stored.is_empty());
        assert_eq!((s.playing.as_str(), s.light, s.power), (PLAYING, Some(100), Some(true)));
        std::thread::sleep(Duration::from_millis(1200));
        assert!(!f.lock().unwrap().log.iter().any(|b| [200, 201, 300, 400].contains(b)), "rien ne doit être écrit");
        // un geste continu ne donne qu'une écriture
        for l in (30..60).rev() {
            j.cfg.lock().unwrap().panel.light = Some(l);
            std::thread::sleep(Duration::from_millis(10));
        }
        until(&j, "luminosité", |s| s.light == Some(30));
        assert_eq!(f.lock().unwrap().log.iter().filter(|b| **b == 200).count(), 1);
        // infos affichées puis tenues à jour
        j.cfg.lock().unwrap().panel.infos = vec![Info::Cpu, Info::Time];
        let t0 = Instant::now();
        while f.lock().unwrap().log.iter().filter(|b| **b == 300).count() < 2 {
            assert!(t0.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(50));
        }
        // média disparu : expliqué, sans rien casser
        j.cfg.lock().unwrap().panel.stored = "parti.h264".into();
        until(&j, "média absent", |s| s.phase == Phase::Problem && s.text.contains("n'est plus sur l'écran"));
        // refus d'une info : la liaison continue
        f.lock().unwrap().refuse = Some(201);
        j.cfg.lock().unwrap().panel.stored = String::new();
        until(&j, "refus", |s| s.text.contains("refusé d'afficher"));
        f.lock().unwrap().refuse = None;
        // refus en cours de route
        j.cfg.lock().unwrap().panel.infos = vec![Info::Ram];
        until(&j, "infos revenues", |s| s.phase == Phase::On);
        f.lock().unwrap().refuse = Some(300);
        until(&j, "refus d'une mise à jour", |s| s.phase == Phase::Problem);
        j.stop.store(true, Relaxed);
        t.join().unwrap().unwrap();
    }

    #[test]
    fn un_envoi_rate_n_est_pas_repete() {
        if media::ffmpeg().is_none() {
            return;
        }
        let dir = media::tests::dir("envoi");
        let g = dir.join("a.gif");
        media::tests::make_gif(&g, &[[255, 0, 0], [0, 0, 255], [0, 255, 0]]);
        let j = job(Screen { on: true, media: g.to_str().unwrap().into(), ..Default::default() });
        let (mut d, f) = fake();
        f.lock().unwrap().cut = Some(401);
        let (mut lib, mut st) = (Library::default(), State::default());
        let s = j.cfg();
        assert!(!apply(&j, &mut d, &s, &mut lib, &mut st).unwrap_err().ends_with('.'), "liaison perdue");
        f.lock().unwrap().cut = None;
        f.lock().unwrap().log.clear();
        assert!(apply(&j, &mut d, &s, &mut lib, &mut st).unwrap_err().contains("a échoué"));
        assert!(!f.lock().unwrap().log.contains(&400));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dessin_en_continu() {
        let j = job(Screen { on: true, back: Back::Color, ..Default::default() });
        let (sent, w, n) = (Arc::new(Mutex::new(vec![])), j.clone(), Arc::new(Mutex::new(0)));
        let (s2, n2) = (sent.clone(), n.clone());
        let t = std::thread::spawn(move || paint(&w, |_| Ok((32, 24)), |c, _| {
            *n2.lock().unwrap() += 1;
            *s2.lock().unwrap() = c.px.clone();
            Ok(())
        }, Duration::from_millis(500)));
        until(&j, "connecté", |s| s.phase == Phase::On && s.size == (32, 24));
        std::thread::sleep(Duration::from_millis(1100));
        assert!((2..=6).contains(&*n.lock().unwrap()), "image fixe : seulement de quoi garder l'écran éveillé");
        assert!(sent.lock().unwrap().iter().any(|v| *v > 0));
        // les lumières s'éteignent : l'écran aussi
        j.hub.dark.store(true, Relaxed);
        std::thread::sleep(Duration::from_millis(400));
        assert!(sent.lock().unwrap().iter().all(|v| *v == 0));
        j.hub.dark.store(false, Relaxed);
        // fichier impossible : signalé, l'écran reste vivant
        j.cfg.lock().unwrap().back = Back::Media;
        j.cfg.lock().unwrap().media = "C:/rien.png".into();
        until(&j, "fichier absent", |s| s.phase == Phase::Problem && s.text.contains("n'existe plus"));
        // il arrive plus tard : l'écran l'affiche tout seul
        let dir = media::tests::dir("tardif");
        let g = dir.join("a.gif");
        j.cfg.lock().unwrap().media = g.to_str().unwrap().into();
        std::thread::sleep(Duration::from_millis(300));
        media::tests::make_gif(&g, &[[255, 0, 0]]);
        until(&j, "fichier revenu", |s| s.phase == Phase::On);
        std::fs::remove_dir_all(dir).unwrap();
        j.stop.store(true, Relaxed);
        t.join().unwrap().unwrap();
    }
}
