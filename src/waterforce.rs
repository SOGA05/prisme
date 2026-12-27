//! Watercoolings AORUS WATERFORCE X et X II, en USB : une seule couleur pour les anneaux des ventilateurs.
//!
//! La pompe et les ventilateurs suivent la température que GIGABYTE Control Center envoie, et gardent la dernière reçue.
//! Prisme n'y touche pas : il n'envoie que deux commandes d'éclairage, et ne ferme jamais ce logiciel quand un WATERFORCE est branché.
//! `B6` enregistre dans la mémoire flash : jamais envoyée non plus.
//! Protocole : github.com/aynmen/aorus-waterforce-linux et github.com/Rootsap/waterforce-openrgb (MIT), OpenRGB (GPL-2.0 ou ultérieure).
use crate::devices::Driver;
use crate::hid::{enumerate, Hid, HidInfo};
use crate::model::Rgb;
use std::time::{Duration, Instant};

/// X240, X280 et X360 ; puis X II.
pub const USB: [(u16, u16); 2] = [(0x1044, 0x7a4d), (0x0414, 0x7a5e)];
const REPORT: u8 = 0x99;
const SIZE: u16 = 6144;
/// Couleur fixe, pleine luminosité, comme le logiciel d'origine.
const FIXED: [u8; 7] = [REPORT, 0xc9, 0x01, 100, 0x0a, 0x02, 0x01];
/// Dix couleurs par seconde : le logiciel d'origine en envoie environ quatre.
const PACE: Duration = Duration::from_millis(100);

pub fn is_control(i: &HidInfo) -> bool {
    USB.contains(&(i.vid, i.pid)) && i.output_len == SIZE
}
pub fn present() -> bool {
    enumerate(|v, p| USB.contains(&(v, p))).iter().any(is_control)
}

/// Le vrai appareil, ou un faux pour les tests.
pub trait Link: Send {
    fn put(&self, report: &[u8]) -> bool;
}
impl Link for Hid {
    fn put(&self, report: &[u8]) -> bool {
        // complété par des zéros jusqu'à la taille du rapport
        self.write(report, 500)
    }
}

pub struct Waterforce {
    link: Box<dyn Link>,
    sent: Option<Instant>,
}
impl Waterforce {
    pub fn with(link: Box<dyn Link>) -> Self {
        Waterforce { link, sent: None }
    }
}
impl Driver for Waterforce {
    type Frame = Rgb;
    fn open() -> Option<Self> {
        let i = enumerate(|v, p| USB.contains(&(v, p))).into_iter().find(is_control)?;
        Some(Self::with(Box::new(Hid::open(&i).ok()?)))
    }
    fn send(&mut self, c: &Rgb) -> bool {
        match self.sent {
            Some(t) => std::thread::sleep(PACE.saturating_sub(t.elapsed())),
            None => {
                if !self.link.put(&FIXED) {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        self.sent = Some(Instant::now());
        self.link.put(&[REPORT, 0xcd, c[0], c[1], c[2]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    type Log = Arc<Mutex<Vec<(Vec<u8>, Instant)>>>;
    struct Fake(Log, bool);
    impl Link for Fake {
        fn put(&self, r: &[u8]) -> bool {
            self.0.lock().unwrap().push((r.to_vec(), Instant::now()));
            self.1
        }
    }
    #[test]
    fn seulement_de_l_eclairage() {
        let log = Log::default();
        let mut w = Waterforce::with(Box::new(Fake(log.clone(), true)));
        for c in [[255, 0, 0], [0, 128, 9], [0, 0, 0]] {
            assert!(w.send(&c));
        }
        let l = log.lock().unwrap();
        let sent: Vec<_> = l.iter().map(|x| x.0.clone()).collect();
        assert_eq!(sent, [FIXED.to_vec(), vec![0x99, 0xcd, 255, 0, 0], vec![0x99, 0xcd, 0, 128, 9], vec![0x99, 0xcd, 0, 0, 0]]);
        // ni pompe (E5), ni ventilateurs (E6), ni température (E0), ni mémoire flash (B6)
        assert!(sent.iter().all(|r| matches!(r[1], 0xc9 | 0xcd)));
        assert!(l[1..].windows(2).all(|w| w[1].1 - w[0].1 >= Duration::from_millis(95)), "jamais plus de dix envois par seconde");
    }
    #[test]
    fn debranche() {
        assert!(!Waterforce::with(Box::new(Fake(Log::default(), false))).send(&[1, 2, 3]));
    }
    #[test]
    fn reconnait_le_bon_appareil() {
        let i = |vid, pid, output_len| HidInfo { path: String::new(), vid, pid, usage_page: 0, usage: 0, input_len: 256, output_len, feature_len: 0, product: String::new() };
        assert!(is_control(&i(0x1044, 0x7a4d, 6144)) && is_control(&i(0x0414, 0x7a5e, 6144)));
        assert!(!is_control(&i(0x1044, 0x7a4d, 65)) && !is_control(&i(0x1044, 0x7a51, 6144)));
    }
}
