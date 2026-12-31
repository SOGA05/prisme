//! Moteur Prisme : processus discret de la zone de notification, sans interface.
#![windows_subsystem = "windows"]
use prisme::al80::{self, Al80};
use prisme::waterforce::Waterforce;
use prisme::devices::{detected, split, Detected, Mobo, Split, Wooting, Worker};
use prisme::inputs::{self, AudioData, Sensors, Source};
use prisme::ipc::{self, Ipc, Status};
use prisme::layout::{self, scancode_to_hw};
use prisme::openrgb::{self, OpenRgb};
use prisme::{rivals, server::Server};
use prisme::lang::{self, tr};
use prisme::model::*;
use prisme::render::*;
use prisme::win::{exe_of, self_cost};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

enum Cmd {
    Toggle,
    Step(i32),
    Select(String),
}
#[derive(Default)]
struct State {
    /// Position matérielle et instant : ni caractère ni historique, rien n'est écrit sur disque.
    hits: Vec<(u16, Instant)>,
    exe: String,
    locked: bool,
    resumed: bool,
    cmds: Vec<Cmd>,
}
struct Shared {
    st: Mutex<State>,
    wake: HANDLE,
    animating: AtomicBool,
    iso: AtomicBool,
}
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}
impl Shared {
    fn wake(&self) {
        unsafe {
            let _ = SetEvent(self.wake);
        }
    }
    fn with(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.st.lock().unwrap());
        self.wake();
    }
}

const WM_TRAY: u32 = WM_APP + 1;
const WM_KEYS: u32 = WM_APP + 2;
const WM_HOTKEYS: u32 = WM_APP + 3;
const TRAY_TIMER: usize = 1;

// ---------------------------------------------------------------- Moteur

struct Hwnd(HWND);
unsafe impl Send for Hwnd {}

fn engine(sh: Arc<Shared>, ipc: Arc<Ipc>, mut cfg: Config, hwnd: Hwnd) {
    let hwnd = { let h = hwnd; h.0 };
    let timer = unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.unwrap_or_default();
    let mut kb = Worker::<Wooting>::start("clavier");
    let mut mobo = Worker::<Mobo>::start("carte-mere");
    // ce fil n'existe que si l'AL80 est allumé
    let mut al: Option<Worker<Al80>> = None;
    // pareil pour le watercooling
    let mut aio: Option<Worker<Waterforce>> = None;
    // ce fil n'existe que si l'utilisateur active OpenRGB
    let mut orgb: Option<Worker<OpenRgb>> = None;
    let mut server = Server::default();
    let mut resize_at: Option<Instant> = None;
    openrgb::want(cfg.sizes());
    // au démarrage de Windows, les autres logiciels RGB arrivent un par un : plusieurs passages
    let born = Instant::now();
    let mut sweeps = vec![120, 45, 15, 2];
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let (mut cost, mut cost_at, mut load) = (self_cost(), Instant::now(), 0.0f32);
    let mut r = Renderer::default();
    let mut audio: Option<Source<AudioData>> = None;
    let mut screen: Option<Source<Vec<[f32; 3]>>> = None;
    let mut sensors = Sensors::default();
    let mut sensors_at = Instant::now() - Duration::from_secs(9);
    let mut inp = Inputs::default();
    let mut hits: Vec<(u16, Instant)> = vec![];
    let (mut running, mut dirty): (usize, Option<Instant>) = (usize::MAX, None);
    // même éteint, il faut une première image : sans elle, un appareil garderait sa couleur d'usine
    let mut redraw = true;
    let (mut keys_on, mut hot_on) = (false, false);
    let mut master = 0.0f32;
    // tour d'allumage : au démarrage, au réveil et quand on rallume ; il attend que les LED soient permises
    let mut intro = cfg.intro.then(Intro::default);
    let mut lit = cfg.enabled;
    let mut out: Vec<Rgb> = vec![];
    let mut last = Instant::now();
    let mut next = Instant::now();
    let (mut ema_us, mut frames, mut fps, mut fps_at) = (0.0f32, 0u32, 0.0f32, Instant::now());
    let mut wait = 0u32;
    let (mut fg, mut fg_at) = (HWND::default(), Instant::now() - Duration::from_secs(9));
    let mut published = Instant::now() - Duration::from_secs(9);
    // programme des écrans : lancé seulement si l'un d'eux est activé, il s'arrête de lui-même
    let (mut screens, mut screens_at) = (None::<std::process::Child>, Instant::now() - Duration::from_secs(9));

    loop {
        let reloaded;
        unsafe {
            if wait > 0 {
                let due = -(wait as i64 * 10);
                let _ = SetWaitableTimer(timer, &due, 0, None, None, false);
            }
            let hs = [ipc.quit, ipc.reload, sh.wake, timer, ipc.intro];
            let ev = WaitForMultipleObjects(&hs, false, if wait == 0 { 0 } else { 6000 });
            if ev == WAIT_OBJECT_0 {
                break;
            }
            reloaded = ev.0 == WAIT_OBJECT_0.0 + 1;
            if ev.0 == WAIT_OBJECT_0.0 + 4 {
                intro = Some(Intro::default());
            }
            if reloaded {
                if let Some((_, c)) = ipc.get_config() {
                    cfg = c;
                    if cfg.openrgb && cfg.resized() {
                        resize_at = Some(Instant::now());
                    }
                    running = usize::MAX;
                    dirty = Some(Instant::now());
                }
            }
        }
        let now = Instant::now();
        if cfg.screens.values().any(|s| s.on) && now - screens_at > Duration::from_secs(5) {
            screens_at = now;
            if screens.as_mut().is_none_or(|c| !matches!(c.try_wait(), Ok(None))) {
                screens = std::env::current_exe().ok().and_then(|p| std::process::Command::new(p.with_file_name("prisme-ecrans.exe")).spawn().ok());
            }
        }

        // Windows omet parfois l'événement de premier plan (fenêtre fermée) : relecture légère, seulement s'il y a des règles
        if !cfg.rules.is_empty() && now - fg_at > Duration::from_millis(400) {
            fg_at = now;
            let h = unsafe { GetForegroundWindow() };
            if h != fg && !h.is_invalid() {
                fg = h;
                let e = exe_of(h);
                sh.st.lock().unwrap().exe = e;
            }
        }

        // commandes et état venant du fil des fenêtres
        let (exe, locked, resumed, cmds) = {
            let mut s = sh.st.lock().unwrap();
            hits.append(&mut s.hits);
            (s.exe.clone(), s.locked, std::mem::take(&mut s.resumed), std::mem::take(&mut s.cmds))
        };
        if resumed {
            if cfg.begin() {
                ipc.put_config(&cfg, false);
                dirty = Some(now);
            }
            intro = cfg.intro.then(Intro::default);
            kb.reopen();
            mobo.reopen();
            if let Some(a) = &mut aio {
                a.reopen();
            }
            if let Some(o) = &mut orgb {
                o.reopen();
            }
        }
        if cfg.openrgb != orgb.is_some() {
            orgb = cfg.openrgb.then(|| Worker::start("openrgb"));
        }
        if cfg.others == Others::Close && sweeps.last().is_some_and(|s| born.elapsed().as_secs() >= *s) {
            sweeps.pop();
            let c = cfg.clone();
            std::thread::spawn(move || {
                let list: Vec<_> = rivals::running(&c).into_iter().filter(|r| r.safe(&c)).collect();
                rivals::close(&list);
            });
        }
        server.tick(&cfg, orgb.as_ref().is_some_and(|o| o.connected()), cfg.others != Others::Keep, reloaded);
        // laisser finir la saisie du nombre de LED avant de le transmettre
        if resize_at.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
            resize_at = None;
            openrgb::want(cfg.sizes());
            if let Some(o) = &mut orgb {
                o.reopen();
            }
        }
        if let Some(z) = orgb.as_ref().and_then(|_| openrgb::take_found()) {
            // OpenRGB voit aussi le matériel que Prisme pilote déjà : ne pas l'allumer deux fois
            let (k, m) = (kb.connected(), mobo.connected());
            let twin = |e: &Ext| match e.twin.as_str() { "kb" => k, "" => false, _ => m };
            if cfg.merge_ext(z, twin) {
                cfg.normalize();
                openrgb::want(cfg.sizes());
                ipc.put_config(&cfg, false);
                (running, dirty) = (usize::MAX, Some(now));
            }
        }
        if !cmds.is_empty() {
            for c in cmds {
                match c {
                    Cmd::Toggle => cfg.enabled = !cfg.enabled,
                    Cmd::Select(n) => cfg.active = n,
                    Cmd::Step(d) => {
                        let i = cfg.profiles.iter().position(|p| p.name == cfg.active).unwrap_or(0) as i32;
                        cfg.active = cfg.profiles[(i + d).rem_euclid(cfg.profiles.len() as i32) as usize].name.clone();
                    }
                }
            }
            cfg.normalize();
            ipc.put_config(&cfg, false);
            dirty = Some(now);
        }
        if dirty.is_some_and(|d| now - d > Duration::from_millis(900)) {
            dirty = if cfg.save().is_ok() { None } else { Some(now) };
        }

        // profil : règle d'application, sinon choix manuel
        let find = |n: &str| cfg.profiles.iter().position(|p| p.name == n);
        let want = cfg.rules.iter().find(|u| !u.exe.is_empty() && u.exe.eq_ignore_ascii_case(&exe)).and_then(|u| find(&u.profile))
            .or_else(|| find(&cfg.active)).unwrap_or(0);
        if want != running {
            // une retouche en direct s'applique sans fondu
            let fade = if running == usize::MAX { 0.0 } else { cfg.fade_ms as f32 / 1000.0 };
            r.set(layout::build(&cfg), &cfg.profiles[want], fade);
            (running, redraw) = (want, true);
            sh.iso.store(cfg.iso, Relaxed);
        }

        if cfg.enabled && !lit && cfg.intro {
            intro = Some(Intro::default());
        }
        lit = cfg.enabled;
        let idle = cfg.idle_minutes > 0 && unsafe {
            let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            GetLastInputInfo(&mut li).as_bool() && GetTickCount().wrapping_sub(li.dwTime) > cfg.idle_minutes * 60_000
        };
        let off = if !cfg.enabled { 1 } else if locked && cfg.off_on_lock { 2 } else if idle { 3 } else { 0 };
        let dark = off != 0 && master == 0.0;

        // n'allumer que les sources utiles
        let need = if dark { Needs::default() } else { r.needs() };
        if need.audio != audio.is_some() {
            audio = need.audio.then(inputs::audio);
            inp.bands = [0.0; BANDS];
            inp.vol = 0.0;
        }
        if need.screen != screen.is_some() {
            screen = need.screen.then(inputs::screen);
        }
        if need.keys != keys_on {
            keys_on = need.keys;
            unsafe { let _ = PostMessageW(Some(hwnd), WM_KEYS, WPARAM(keys_on as usize), LPARAM(0)); }
        }
        if cfg.hotkeys != hot_on {
            hot_on = cfg.hotkeys;
            unsafe { let _ = PostMessageW(Some(hwnd), WM_HOTKEYS, WPARAM(hot_on as usize), LPARAM(0)); }
        }
        if let Some(a) = &audio {
            let d = *a.data.lock().unwrap();
            inp.bands = d.bands;
            inp.vol = d.vol;
        }
        if let Some(s) = &screen {
            inp.screen.clone_from(&s.data.lock().unwrap());
        }
        if need.system && now - sensors_at > Duration::from_millis(950) {
            sensors_at = now;
            let v = sensors.read(need.gpu);
            inp.cpu += (v[0] - inp.cpu) * 0.6;
            (inp.ram, inp.gpu, inp.temp) = (v[1], v[2], v[3]);
        }
        let dt = (now - last).as_secs_f32();
        hits.retain(|h| (now - h.1).as_secs_f32() < KEY_LIFE);
        inp.hits.clear();
        inp.hits.extend(hits.iter().map(|h| Hit { hw: h.0, age: (now - h.1).as_secs_f32(), fresh: h.1 > last }));
        last = now;

        let goal = if off == 0 { 1.0 } else { 0.0f32 };
        let step = dt.min(0.1) / 0.35;
        master = if goal > master { (master + step).min(goal) } else { (master - step).max(goal) };

        if !dark || master > 0.0 || redraw {
            redraw = false;
            // après une longue pause, l'animation reprend sans bond
            let t = Instant::now();
            let mut f = r.render(dt.min(0.1), &inp).to_vec();
            if let (Some(i), 0) = (&mut intro, off) {
                let ready = cfg.lit().filter(|(id, z)| z.ext.is_none() && *id != AL80 && *id != AIO).all(|(id, _)| if id == "kb" { kb.connected() } else { mobo.connected() });
                // l'image part du noir : pas besoin de monter en douceur
                master = 1.0;
                if i.play(&r.leds, &mut f, dt.min(0.1), ready) {
                    intro = None;
                }
            }
            finish(&r.leds, &f, &cfg, master * master * cfg.brightness, &mut out);
            ema_us += (t.elapsed().as_secs_f32() * 1e6 - ema_us) * 0.05;
            frames += 1;
        }
        if al80::single() && al.as_ref().is_some_and(|a| a.connected()) {
            al80::flatten(&r.leds, &mut out);
        }
        let Split { kb: k, al80: y, aio: w, mobo: m, ext } = split(&r.leds, &out);
        match y {
            Some(y) => al.get_or_insert_with(|| Worker::start("al80")).frame(Some(y)),
            None => al = None,
        }
        match w {
            Some(w) => aio.get_or_insert_with(|| Worker::start("watercooling")).frame(Some(w)),
            None => aio = None,
        }
        kb.frame(k);
        mobo.frame(m);
        if let Some(o) = &mut orgb {
            o.frame(Some(ext));
        }

        let busy = master != goal || (off == 0 && (intro.is_some() || need.animated || r.fading() || (need.keys && !hits.is_empty())));
        sh.animating.store(busy, Relaxed);
        if now - fps_at >= Duration::from_secs(1) {
            fps = frames as f32 / (now - fps_at).as_secs_f32();
            (frames, fps_at) = (0, now);
        }
        let watching = ipc.ui_watching();
        if watching && now - cost_at >= Duration::from_secs(2) {
            let c = self_cost();
            load = ((c.0 - cost.0) / (now - cost_at).as_secs_f64() / cores) as f32;
            (cost, cost_at) = (c, now);
        }
        if watching || now - published > Duration::from_secs(1) {
            published = now;
            let g = |s| inp.signal(s);
            ipc.put_status(
                Status {
                    kb: kb.connected() as u32, mobo: mobo.connected() as u32, fps, render_us: ema_us,
                    kb_us: kb.send_us(), mobo_us: mobo.send_us(), orgb: orgb.as_ref().is_some_and(|o| o.connected()) as u32,
                    cpu: load, mem: cost.1, running: running as u32, off,
                    signals: [g(Signal::Volume), g(Signal::Bass), g(Signal::Mid), g(Signal::Treble), g(Signal::Cpu), g(Signal::Ram), g(Signal::Gpu), g(Signal::GpuTemp)],
                    server: server.phase() as u32,
                    al80: if !al.as_ref().is_some_and(|a| a.connected()) { 0 } else if al80::single() { 2 } else { 1 },
                    aio: aio.as_ref().is_some_and(|a| a.connected()) as u32,
                    tick: 0,
                },
                &out,
            );
        }

        let now = Instant::now();
        wait = if busy {
            let period = Duration::from_secs_f64(1.0 / cfg.fps as f64);
            next = if next + period > now { next + period } else { now + period };
            (next - now).as_micros().max(500) as u32
        } else {
            next = now;
            if dirty.is_some() || resize_at.is_some() || watching || need.system || cfg.idle_minutes > 0 || !cfg.rules.is_empty() { 1_000_000 } else { 2_500_000 }
        };
    }
    if dirty.is_some() {
        let _ = cfg.save();
    }
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        let _ = CloseHandle(timer);
    }
}

// ---------------------------------------------------------------- Fenêtre cachée

struct Ui {
    sh: Arc<Shared>,
    ipc: Arc<Ipc>,
    nid: NOTIFYICONDATAW,
    taskbar_msg: u32,
    down: [bool; 512],
    names: Vec<String>,
}
thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) });
fn ui<T>(f: impl FnOnce(&mut Ui) -> T) -> Option<T> {
    UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f)))
}

/// Pose l'icône près de l'horloge. Windows peut la refuser à l'ouverture de session, tant que la barre des tâches
/// n'est pas prête : il faut alors réessayer.
fn tray(h: HWND) {
    let Some(nid) = ui(|u| u.nid) else { return };
    unsafe {
        if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() {
            let _ = KillTimer(Some(h), TRAY_TIMER);
        } else {
            SetTimer(Some(h), TRAY_TIMER, 3000, None);
        }
    }
}

fn open_ui() {
    if let Ok(p) = std::env::current_exe() {
        let _ = std::process::Command::new(p.with_file_name("prisme-ui.exe")).spawn();
    }
}

/// Anneau arc-en-ciel dessiné à la volée.
fn make_icon() -> HICON {
    const N: i32 = 32;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let d = (dx.hypot(dy) - 10.5).abs();
            let a = (5.0 - d).clamp(0.0, 1.0);
            let c = prisme::expr::hsv(dy.atan2(dx) / std::f32::consts::TAU, 0.85, 1.0);
            let i = ((y * N + x) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (c[2 - k] * 255.0) as u8;
            }
            px[i + 3] = (a * 255.0) as u8;
        }
    }
    let mask = vec![0u8; (N * N / 8) as usize];
    unsafe { CreateIcon(None, N, N, 1, 32, mask.as_ptr(), px.as_ptr()).unwrap_or_default() }
}

fn raw_keyboard(hwnd: HWND, on: bool) {
    let d = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { hwnd } else { HWND::default() },
    };
    unsafe {
        let _ = RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32);
    }
}

fn on_key(l: LPARAM) {
    unsafe {
        let mut ri = RAWINPUT::default();
        let mut n = size_of::<RAWINPUT>() as u32;
        let r = GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some(&mut ri as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32);
        if r == u32::MAX || ri.header.dwType != RIM_TYPEKEYBOARD.0 {
            return;
        }
        let k = ri.data.keyboard;
        let fl = k.Flags as u32;
        if fl & RI_KEY_E1 != 0 {
            return;
        }
        let e0 = fl & RI_KEY_E0 != 0;
        let up = fl & RI_KEY_BREAK != 0;
        ui(|u| {
            let slot = &mut u.down[(k.MakeCode as usize & 0xff) | (e0 as usize) << 8];
            let repeat = std::mem::replace(slot, !up);
            if up || repeat {
                return;
            }
            if let Some(hw) = scancode_to_hw(k.MakeCode, e0, u.sh.iso.load(Relaxed)) {
                let mut s = u.sh.st.lock().unwrap();
                if s.hits.len() < 64 {
                    s.hits.push((hw, Instant::now()));
                }
                drop(s);
                if !u.sh.animating.load(Relaxed) {
                    u.sh.wake();
                }
            }
        });
    }
}

fn menu(hwnd: HWND) {
    let Some(Some((_, cfg))) = ui(|u| u.ipc.get_config()) else { return };
    lang::set(cfg.lang);
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let add = |id: usize, on: bool, s: &str| {
            let _ = AppendMenuW(m, if on { MF_CHECKED } else { MF_STRING }, id, &HSTRING::from(s.replace('&', "&&")));
        };
        let sep = || { let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()); };
        add(1, false, tr("Ouvrir Prisme"));
        add(2, cfg.enabled, tr("Éclairage allumé"));
        sep();
        for (i, p) in cfg.profiles.iter().enumerate() {
            add(100 + i, p.name == cfg.active, &p.name);
        }
        sep();
        add(3, false, tr("Quitter"));
        ui(|u| u.names = cfg.profiles.iter().map(|p| p.name.clone()).collect());
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None).0 as usize;
        // sans ce message, un second clic pourrait refermer aussitôt le menu suivant
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(m);
        match id {
            1 => open_ui(),
            2 => { ui(|u| u.sh.with(|s| s.cmds.push(Cmd::Toggle))); }
            3 => { ui(|u| SetEvent(u.ipc.quit)); }
            i if i >= 100 => {
                ui(|u| {
                    if let Some(n) = u.names.get(i - 100).cloned() {
                        u.sh.with(|s| s.cmds.push(Cmd::Select(n)));
                    }
                });
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let e = exe_of(unsafe { GetForegroundWindow() });
    if e.is_empty() {
        return;
    }
    ui(|u| u.sh.with(|s| s.exe = e));
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_INPUT => {
                on_key(l);
                return DefWindowProcW(h, msg, w, l);
            }
            WM_KEYS => {
                raw_keyboard(h, w.0 != 0);
                ui(|u| u.down = [false; 512]);
            }
            WM_HOTKEYS => {
                for (id, k) in [(1, VK_NEXT), (2, VK_PRIOR), (3, VK_END)] {
                    let _ = UnregisterHotKey(Some(h), id);
                    if w.0 != 0 {
                        let _ = RegisterHotKey(Some(h), id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, k.0 as u32);
                    }
                }
            }
            WM_HOTKEY => {
                let c = match w.0 { 1 => Cmd::Step(1), 2 => Cmd::Step(-1), _ => Cmd::Toggle };
                ui(|u| u.sh.with(|s| s.cmds.push(c)));
            }
            WM_TRAY => match l.0 as u32 {
                WM_LBUTTONUP => open_ui(),
                WM_RBUTTONUP => menu(h),
                _ => {}
            },
            WM_WTSSESSION_CHANGE => {
                let v = match w.0 as u32 { WTS_SESSION_LOCK => Some(true), WTS_SESSION_UNLOCK => Some(false), _ => None };
                if let Some(v) = v {
                    ui(|u| u.sh.with(|s| s.locked = v));
                }
            }
            WM_POWERBROADCAST => {
                if w.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                    ui(|u| u.sh.with(|s| s.resumed = true));
                }
                return LRESULT(1);
            }
            WM_ENDSESSION if w.0 != 0 => {
                // Windows va tuer le processus : enregistrer tout de suite
                if let Some(Some((_, c))) = ui(|u| u.ipc.get_config()) {
                    let _ = c.save();
                }
            }
            WM_CLOSE => PostQuitMessage(0),
            WM_TIMER if w.0 == TRAY_TIMER => tray(h),
            m if ui(|u| u.taskbar_msg == m).unwrap_or(false) => tray(h),
            _ => return DefWindowProcW(h, msg, w, l),
        }
        LRESULT(0)
    }
}

fn main() -> windows::core::Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--fermer" {
        rivals::close_as_admin(&std::env::args().nth(2).unwrap_or_default());
        return Ok(());
    }
    if arg == "--quit" {
        if ipc::engine_running() {
            unsafe { SetEvent(Ipc::open()?.quit)? };
        }
        return Ok(());
    }
    let Some(_one) = ipc::single_instance(ipc::ENGINE_MUTEX) else {
        if arg != "--tray" {
            open_ui();
        }
        return Ok(());
    };
    prisme::report::watch("prisme");
    unsafe {
        // menu net sur un écran agrandi
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let ipc = Arc::new(Ipc::open()?);
    let first = !Config::path().exists();
    lang::set(Lang::Auto);
    let mut cfg = Config::load();
    Config::keep_copy();
    if first {
        // premier lancement : n'afficher que ce qui est vraiment branché
        let d = detected();
        for (id, z) in cfg.zones.iter_mut() {
            z.enabled = d.has(id);
        }
        cfg.settle(AL80);
        cfg.settle(AIO);
        cfg.openrgb = d == Detected::default();
    }
    cfg.begin();
    unsafe {
        ResetEvent(ipc.quit)?;
        ipc.put_config(&cfg, false);
        let sh = Arc::new(Shared {
            st: Mutex::new(State::default()),
            wake: CreateEventW(None, false, false, PCWSTR::null())?,
            animating: false.into(),
            iso: cfg.iso.into(),
        });
        let inst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: w!("PrismeEngine"), ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("PrismeEngine"), w!("Prisme moteur"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(inst.into()), None)?;
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: make_icon(),
            ..Default::default()
        };
        for (d, s) in nid.szTip.iter_mut().zip("Prisme".encode_utf16()) {
            *d = s;
        }
        UI.with(|u| {
            *u.borrow_mut() = Some(Ui {
                sh: sh.clone(), ipc: ipc.clone(), nid,
                taskbar_msg: RegisterWindowMessageW(w!("TaskbarCreated")),
                down: [false; 512], names: vec![],
            })
        });
        tray(hwnd);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        sh.st.lock().unwrap().exe = exe_of(GetForegroundWindow());

        let h = Hwnd(hwnd);
        let (s2, i2) = (sh.clone(), ipc.clone());
        let th = std::thread::Builder::new().name("moteur".into()).stack_size(512 * 1024).spawn(move || engine(s2, i2, cfg, h)).expect("fil moteur");
        if arg != "--tray" {
            open_ui();
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
        let _ = SetEvent(ipc.quit);
        let _ = th.join();
        let _ = UnhookWinEvent(hook);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
    Ok(())
}
