//! Reconnaît les écrans branchés en lisant la liste des périphériques de Windows, sans en ouvrir aucun.
//! Les écrans du bureau Windows ne sont jamais proposés : Prisme n'y touche pas.
use super::keyboard;
use cryo_core::registre::{self, Protocole, Statut};
use std::collections::BTreeSet;
use windows::core::w;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Écran qui garde ses médias en mémoire.
    Tryx,
    /// Écran piloté image par image.
    Usb { vid: u16, pid: u16 },
    /// Écran intégré du clavier YUNZII AL80.
    Al80,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub what: &'static str,
    pub link: Link,
    pub size: (u32, u32),
    /// Essayé sur un vrai exemplaire, par Prisme ou par Cryo.
    pub tested: bool,
    /// Reconnu, mais personne ne sait encore le piloter sans risque.
    pub supported: bool,
}

const TRYX: (u16, u16) = (0x391A, 0x1011);

/// Tous les écrans que Prisme connaît parmi ceux qui sont branchés.
pub fn detect() -> Vec<Found> {
    known(&usb())
}

/// Identifiants (constructeur, modèle) des périphériques USB présents.
pub fn usb() -> BTreeSet<(u16, u16)> {
    let mut out = BTreeSet::new();
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(None, w!("USB"), None, DIGCF_PRESENT | DIGCF_ALLCLASSES) else { return out };
        for i in 0.. {
            let mut d = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInfo(set, i, &mut d).is_err() {
                break;
            }
            let mut b = [0u16; 400];
            if SetupDiGetDeviceInstanceIdW(set, &d, Some(&mut b), None).is_ok() {
                out.extend(ids(&wide(&b)));
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}
fn wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
/// « USB\VID_391A&PID_1011\… » → (0x391A, 0x1011)
fn ids(s: &str) -> Option<(u16, u16)> {
    let s = s.to_uppercase();
    let hex = |key: &str| s.find(key).and_then(|i| s.get(i + 4..i + 8)).and_then(|h| u16::from_str_radix(h, 16).ok());
    Some((hex("VID_")?, hex("PID_")?))
}

fn known(usb: &BTreeSet<(u16, u16)>) -> Vec<Found> {
    let mut v = vec![];
    for &(vid, pid) in usb {
        if (vid, pid) == TRYX {
            v.push(Found {
                id: "tryx".into(), name: "TRYX PANORAMA".into(), what: "Watercooling", link: Link::Tryx, size: tryx_size(), tested: true, supported: true,
            });
        } else if (vid, pid) == crate::al80::USB {
            v.push(Found {
                id: keyboard::ID.into(), name: "YUNZII AL80".into(), what: "Écran du clavier", link: Link::Al80, size: keyboard::SIZE, tested: false, supported: true,
            });
        } else if let Some(m) = registre::chercher(vid, pid) {
            // plusieurs modèles partagent souvent le même identifiant : seul le premier est cité
            let model = m.nom.split([',', '(']).next().unwrap_or(m.nom).trim();
            let what = match m.categorie() {
                registre::Categorie::Aio => "Watercooling",
                registre::Categorie::Ventilateur => "Ventilateur à écran",
                registre::Categorie::Ecran => "Petit écran USB",
            };
            let more = m.nom.contains(',');
            v.push(Found {
                id: format!("usb-{vid:04x}-{pid:04x}"),
                name: format!("{} {model}{}", m.marque, if more { " ou proche" } else { "" }),
                what, link: Link::Usb { vid, pid }, size: guess(m), tested: m.statut == Statut::Teste, supported: m.statut != Statut::Prevu,
            });
        }
    }
    v
}
pub const fn tryx_size() -> (u32, u32) {
    (2240, 1080)
}
/// Taille probable avant la connexion, pour l'aperçu.
fn guess(m: &registre::ModeleConnu) -> (u32, u32) {
    match m.protocole {
        Protocole::HidType2 => (320, 240),
        Protocole::Turing => (480, 320),
        _ => {
            let n: Vec<u32> = m.definition.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).filter(|x| *x >= 100).take(2).collect();
            if n.len() == 2 { (n[0], n[1]) } else { (480, 480) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reconnait_les_ecrans() {
        assert_eq!(ids("USB\\VID_391A&PID_1011\\248559356d6b7147"), Some((0x391a, 0x1011)));
        assert_eq!(ids("USB\\ROOT_HUB30\\4&2"), None);
        let v = known(&[(0x391A, 0x1011), (0x0416, 0x5302), (0x1E71, 0x300C), (0x046D, 0xC52B), (0x28E9, 0x30AF)].into());
        let ids: Vec<_> = v.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["usb-0416-5302", "usb-1e71-300c", "al80", "tryx"]);
        assert_eq!((v[0].name.as_str(), v[0].size, v[0].tested), ("Thermalright Frozen Warframe ou proche", (320, 240), true));
        // les Kraken demandent d'écrire dans la mémoire de l'écran : reconnus, jamais pilotés
        assert!(!v[1].supported && v[1].size == (640, 640));
    }
    #[test]
    fn lecture_du_vrai_pc() {
        // un écran du bureau Windows ne doit jamais apparaître
        for f in detect() {
            assert!(!f.id.is_empty() && f.size.0 > 0);
            assert!(!f.id.starts_with("win-"));
        }
    }
}
