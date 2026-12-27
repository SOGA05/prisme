//! Résumé à joindre à un signalement : version, matériel et état, sans rien de personnel.
//! Rien n'est envoyé : l'utilisateur le lit, le copie et le colle où il veut.
use crate::devices::Detected;
use crate::ipc::Status;
use crate::model::{Config, AIO, AL80};
use crate::screens::{Found, States};
use crate::server::Phase;
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

fn crash_file() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Prisme").join("panne.txt")
}
/// Note la dernière panne d'un programme de Prisme dans un petit fichier local.
pub fn watch(program: &'static str) {
    std::panic::set_hook(Box::new(move |i| {
        let at = i.location().map(|l| format!("{}:{}", l.file().rsplit(['\\', '/']).next().unwrap_or(""), l.line())).unwrap_or_default();
        let what: String = i.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| i.payload().downcast_ref::<String>().cloned()).unwrap_or_default().chars().take(300).collect();
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let text = format!("{program} {}, le {:02}/{:02}/{} à {:02}:{:02}, {at} : {what}", env!("CARGO_PKG_VERSION"), t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute);
        let f = crash_file();
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, text);
    }));
}

fn registry(key: PCWSTR, name: PCWSTR) -> String {
    let mut b = [0u16; 256];
    let mut n = size_of_val(&b) as u32;
    let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok();
    if ok { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).trim().to_string() } else { String::new() }
}
/// Retire le nom de session de Windows et le dossier personnel.
fn scrub(mut t: String, home: &str, user: &str) -> String {
    if home.len() > 3 {
        t = t.replace(home, "…");
    }
    if user.chars().count() > 2 {
        t = t.replace(user, "…");
    }
    t
}

pub struct Facts<'a> {
    pub cfg: &'a Config,
    pub status: Option<Status>,
    pub found: Detected,
    pub screens: &'a [Found],
    pub states: &'a States,
    /// Autres logiciels RGB ouverts.
    pub others: Vec<&'static str>,
    pub usb: Vec<(u16, u16)>,
    pub ram: &'a [crate::ram::Stick],
}

pub fn text(f: &Facts) -> String {
    let bios = w!("HARDWARE\\DESCRIPTION\\System\\BIOS");
    let nt = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let mut v = vec![
        format!("Prisme {}, Windows {}", env!("CARGO_PKG_VERSION"), registry(nt, w!("CurrentBuildNumber"))),
        format!("Carte mère : {} {}", registry(bios, w!("BaseBoardManufacturer")), registry(bios, w!("BaseBoardProduct"))),
    ];
    let s = f.status.unwrap_or_default();
    v.push(match f.status {
        Some(s) => format!("Moteur : {:.0} images/s, {:.2} % du processeur, {:.1} Mo, éteint : {}", s.fps, s.cpu * 100.0, s.mem as f32 / 1048576.0, s.off),
        None => "Moteur : arrêté".into(),
    });
    let yes = |b: bool| if b { "oui" } else { "non" };
    for (name, here, zone, up) in [("Wooting 80HE", f.found.kb, "kb", s.kb), ("Gigabyte ITE 5702", f.found.mobo, "dled1", s.mobo), ("YUNZII AL80", f.found.al80, AL80, s.al80), ("AORUS WATERFORCE", f.found.aio, AIO, s.aio)] {
        let on = f.cfg.zones.get(zone).is_some_and(|z| z.enabled);
        if here || on {
            v.push(format!("{name} : branché {}, activé {}, connecté {up}", yes(here), yes(on)));
        }
    }
    v.push(format!("OpenRGB : activé {}, connecté {}, installé {}, état {:?}", yes(f.cfg.openrgb), yes(s.orgb > 0), yes(crate::server::installed()), Phase::from(s.server)));
    for z in f.cfg.zones.values() {
        if let Some(e) = &z.ext {
            v.push(format!("  {} / {} : {} LED, prise {:?}, activé {}", e.device, e.zone, z.leds, e.range, yes(z.enabled)));
        }
    }
    for x in f.screens {
        let on = f.cfg.screens.get(&x.id).is_some_and(|s| s.on);
        let state = f.states.get(&x.id).filter(|_| on).map(|s| format!(", {}", s.text)).unwrap_or_default();
        v.push(format!("Écran {} : activé {}{state}", x.name, yes(on)));
    }
    v.push(format!("Autres logiciels RGB ouverts : {}", if f.others.is_empty() { "aucun".into() } else { f.others.join(", ") }));
    v.push(format!("Mémoire : {}", f.ram.iter().map(|s| format!("{} {} DDR{}", s.maker, s.part, s.ddr)).collect::<Vec<_>>().join(", ")));
    v.push(format!("USB : {}", f.usb.iter().map(|(a, b)| format!("{a:04x}:{b:04x}")).collect::<Vec<_>>().join(" ")));
    if let Ok(t) = std::fs::read_to_string(crash_file()) {
        v.push(format!("Dernière panne : {}", t.trim()));
    }
    let env = |n| std::env::var(n).unwrap_or_default();
    scrub(v.join("\n"), &env("USERPROFILE"), &env("USERNAME"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utile_et_sans_nom() {
        let mut cfg = Config { openrgb: true, ..Default::default() };
        cfg.profiles[0].name = "Profil secret".into();
        cfg.active = "Profil secret".into();
        cfg.rules.push(crate::model::Rule { exe: "jeu-secret.exe".into(), profile: "x".into() });
        let t = text(&Facts { cfg: &cfg, status: None, found: Detected { al80: true, ..Default::default() }, screens: &[], states: &States::new(), others: vec!["MSI Center"], usb: vec![(0x28e9, 0x30af)], ram: &[] });
        for want in [env!("CARGO_PKG_VERSION"), "Moteur : arrêté", "YUNZII AL80 : branché oui, activé non", "MSI Center", "28e9:30af", "OpenRGB : activé oui"] {
            assert!(t.contains(want), "{want}\n{t}");
        }
        assert!(!t.contains("secret"));
        assert_eq!(scrub("C:\\Users\\Zoe\\x, Zoe".into(), "C:\\Users\\Zoe", "Zoe"), "…\\x, …");
    }
}
