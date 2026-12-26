//! Diagnostic : liste les contrôleurs RGB ; `prisme-probe test` envoie rouge, vert, bleu.
use prisme::hid::*;
fn main() {
    if std::env::args().nth(1).as_deref() == Some("e2e") {
        return e2e();
    }
    if std::env::args().nth(1).as_deref() == Some("bench") {
        return bench();
    }
    if std::env::args().nth(1).as_deref() == Some("openrgb") {
        return openrgb();
    }
    if std::env::args().nth(1).as_deref() == Some("test") {
        return test();
    }
    let all = enumerate(|v, _| matches!(v, 0x048d | 0x31e3 | 0x373b));
    for i in &all {
        println!(
            "{:04x}:{:04x} page={:04x} usage={:04x} in={} out={} feat={} {:?}",
            i.vid, i.pid, i.usage_page, i.usage, i.input_len, i.output_len, i.feature_len, i.product
        );
    }
    for i in all.iter().filter(|i| i.vid == 0x048d && i.feature_len >= 64) {
        match Hid::open(i) {
            Ok(h) => {
                println!("ITE 0x60 -> {}", h.set_feature(&[0xCC, 0x60]));
                if let Some(b) = h.get_feature(0xCC) {
                    println!("{:02x?}\n{}", b, String::from_utf8_lossy(&b[12..40]));
                }
            }
            Err(e) => println!("open: {e}"),
        }
    }
}

/// Liste les appareils d'OpenRGB ; `openrgb test` envoie une couleur par LED puis la relit dans OpenRGB.
fn openrgb() {
    use prisme::{devices::Driver, openrgb::*};
    let Some(mut o) = OpenRgb::open() else { return println!("OpenRGB ne répond pas sur 127.0.0.1:6742") };
    for (id, n, e) in take_found().unwrap_or_default() {
        println!("{id}  « {} »  {n} LED, matrice {}x{}, {} touches reconnues", e.zone, e.cols, e.cells.len() / e.cols.max(1) as usize, e.keys.iter().filter(|k| **k != prisme::model::NO_LED).count());
    }
    if std::env::args().nth(2).as_deref() != Some("test") {
        return;
    }
    let color = |i: usize| [(i * 37 + 40) as u8, (i * 11) as u8, (200 + i) as u8];
    let f: Frame = o.snapshot().iter().map(|(n, c)| ((*n).into(), (0..c.len()).map(|i| (i as u16, color(i))).collect())).collect();
    println!("envoi : {}", o.send(&f));
    std::thread::sleep(std::time::Duration::from_millis(500));
    let Some(o) = OpenRgb::open() else { return println!("ECHEC reconnexion") };
    for (n, c) in o.snapshot() {
        let ok = c.iter().enumerate().filter(|(i, c)| **c == color(*i)).count();
        println!("{} {n} : {ok}/{} couleurs relues", if ok == c.len() { "OK   " } else { "ECHEC" }, c.len());
    }
}

fn test() {
    use prisme::devices::*;
    use std::time::{Duration, Instant};
    let (mut w, mut m) = (Wooting::open(), Mobo::open());
    println!("Wooting: {}  Carte mère: {}", w.is_some(), m.is_some());
    for c in [[255u8, 0, 0], [0, 255, 0], [0, 0, 255]] {
        let (mut tw, mut tm, mut ok) = (vec![], vec![], true);
        for i in 0..30u8 {
            let d = c.map(|v| v.saturating_sub(i)); // chaque image diffère : tout est réellement envoyé
            let t = Instant::now();
            if let Some(w) = &mut w {
                ok &= w.send(&vec![d; 126]);
                tw.push(t.elapsed().as_micros());
            }
            let t = Instant::now();
            if let Some(m) = &mut m {
                ok &= m.send(&MoboFrame { strips: [vec![d; 30], vec![d; 30]], single: [Some(d); 3] });
                tm.push(t.elapsed().as_micros());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        tw.sort();
        tm.sort();
        println!("{c:?} ok={ok} clavier médiane/max {:?}/{:?} µs, carte mère {:?}/{:?} µs", tw.get(15), tw.last(), tm.get(15), tm.last());
    }
    if let Some(w) = &mut w {
        w.release();
    }
}

/// Fait défiler les profils dans le moteur en marche et mesure son coût réel.
fn bench() {
    use prisme::{ipc::*, model::*};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::*;
    let pid: u32 = std::env::args().nth(2).and_then(|p| p.parse().ok()).expect("bench <pid moteur>");
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.expect("processus");
    let cpu = || {
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        unsafe { GetProcessTimes(h, a, b, k, u).unwrap() };
        [t[2], t[3]].iter().map(|f| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64).sum::<u64>() as f64 / 1e4
    };
    let ipc = Ipc::open().unwrap();
    let (_, original) = ipc.get_config().unwrap();
    let mut f = vec![];
    for p in presets() {
        let mut c = original.clone();
        c.active = "bench".into();
        c.profiles = vec![Profile { name: "bench".into(), ..p.clone() }];
        c.rules.clear();
        ipc.put_config(&c, true);
        std::thread::sleep(Duration::from_millis(1500));
        let (t, c0) = (Instant::now(), cpu());
        std::thread::sleep(Duration::from_millis(3500));
        let load = (cpu() - c0) / t.elapsed().as_secs_f64() / 10.0;
        std::thread::sleep(Duration::from_millis(100));
        let s = ipc.get_status(&mut f).unwrap_or_default();
        let lit = f.iter().filter(|c| c.iter().any(|v| *v > 8)).count();
        println!("{:16} {:5.2} % d'un coeur  {:4.0} i/s  rendu {:4.0} us  kb={} cm={}  allumees {lit}/{}  sig {:.2?}", p.name, load, s.fps, s.render_us, s.kb, s.mobo, f.len(), s.signals);
    }
    ipc.put_config(&original, true);
}

/// Vérifie le moteur en marche de bout en bout (appuie brièvement sur Maj gauche).
fn e2e() {
    use prisme::{ipc::*, layout, model::*, win};
    use std::time::{Duration, Instant};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let ipc = Ipc::open().unwrap();
    let (_, original) = ipc.get_config().unwrap();
    let mut f = vec![];
    ipc.get_status(&mut f);
    let solid = |n: &str, c: u32| Profile { name: n.into(), layers: vec![Layer { palette: stops(&[(0.0, c)]), ..Layer::new(Effect::Solid) }], ..Default::default() };
    let base = Config { enabled: true, active: "a".into(), brightness: 1.0, rules: vec![], idle_minutes: 0, fade_ms: 0, ..original.clone() };
    let put = |c: &Config| { ipc.put_config(c, true); };
    let until = |what: &str, ok: &dyn Fn(&Status, &[Rgb]) -> bool| {
        let (t, mut f) = (Instant::now(), vec![]);
        while t.elapsed() < Duration::from_secs(3) {
            if ipc.get_status(&mut f).is_some_and(|s| ok(&s, &f)) {
                println!("OK    {what} ({} ms)", t.elapsed().as_millis());
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        println!("ECHEC {what}");
    };
    put(&Config { profiles: vec![solid("a", 0x0000ff)], ..base.clone() });
    until("couleur unie bleue", &|_, f| f.iter().all(|c| *c == [0, 0, 255]));

    let leds = layout::build(&base);
    if base.openrgb {
        std::thread::sleep(Duration::from_millis(400));
        use prisme::{devices::Driver, openrgb::*};
        let o = OpenRgb::open();
        let lit = |n: &str| leds.iter().any(|l| l.zid.strip_prefix(EXT).and_then(|z| z.rsplit_once(':')).is_some_and(|z| z.0 == n));
        let ok = o.as_ref().is_some_and(|o| o.snapshot().iter().filter(|d| lit(d.0)).all(|d| d.1.iter().all(|c| *c == [0, 0, 255])));
        println!("{} OpenRGB a bien reçu le bleu ({} appareils)", if ok { "OK   " } else { "ECHEC" }, o.map_or(0, |o| o.snapshot().len()));
    }
    let shift: Vec<bool> = leds.iter().map(|l| l.key == Some(84)).collect();
    put(&Config { profiles: vec![Profile { name: "a".into(), layers: vec![Layer { p2: 0.0, ..Layer::new(Effect::KeyFade) }], ..Default::default() }], ..base.clone() });
    until("noir sans frappe", &|_, f| f.iter().all(|c| *c == [0; 3]));
    std::thread::sleep(Duration::from_millis(150));
    let key = |up| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: 0x2a, dwFlags: if up { KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP } else { KEYEVENTF_SCANCODE }, ..Default::default() } },
    };
    unsafe { SendInput(&[key(false), key(true)], size_of::<INPUT>() as i32) };
    until("la touche Maj s'allume, elle seule", &|_, f| f.iter().zip(&shift).all(|(c, s)| if *s { c[0] > 100 } else { *c == [0; 3] }));
    until("puis s'éteint", &|_, f| f.iter().all(|c| *c == [0; 3]));

    let exe = win::exe_of(unsafe { GetForegroundWindow() });
    let two = vec![solid("a", 0x0000ff), solid("b", 0xff0000)];
    put(&Config { profiles: two.clone(), rules: vec![Rule { exe: exe.to_uppercase(), profile: "b".into() }], ..base.clone() });
    until(&format!("règle d'application ({exe})"), &|s, f| s.running == 1 && f.iter().all(|c| *c == [255, 0, 0]));
    put(&Config { profiles: two.clone(), enabled: false, ..base.clone() });
    until("extinction", &|s, f| s.off == 1 && f.iter().all(|c| *c == [0; 3]));
    put(&Config { profiles: two.clone(), ..base.clone() });
    until("rallumage", &|s, f| s.off == 0 && f.iter().all(|c| *c == [0, 0, 255]));
    let mut z = base.clone();
    z.zones.get_mut("kb").unwrap().enabled = false;
    put(&Config { profiles: two, ..z });
    until("clavier rendu à Wootility", &|s, _| s.kb == 0 && s.mobo == 1);
    put(&base);
    until("clavier repris", &|s, _| s.kb == 1);
    ipc.put_config(&original, true);
}
