//! Mémoire partagée entre le moteur (toujours actif) et l'interface (ouverte à la demande).
use crate::model::{Config, Rgb};
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;

const CFG_MAX: usize = 1 << 20;
const LED_MAX: usize = 4096;

#[repr(C)]
struct Shm {
    cfg_seq: u32,
    cfg_len: u32,
    ui_tick: u64,
    status: Status,
    nled: u32,
    frame: [Rgb; LED_MAX],
    cfg: [u8; CFG_MAX],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Status {
    pub tick: u64,
    pub kb: u32,
    pub mobo: u32,
    pub fps: f32,
    pub render_us: f32,
    pub kb_us: u32,
    pub mobo_us: u32,
    /// Connecté au serveur OpenRGB.
    pub orgb: u32,
    /// Coût mesuré du moteur : part du processeur entier (0..1) et mémoire privée en octets.
    pub cpu: f32,
    pub mem: u32,
    /// Index du profil réellement affiché (peut différer du choix manuel via une règle).
    pub running: u32,
    /// 0 allumé, 1 éteint, 2 session verrouillée, 3 inactif
    pub off: u32,
    pub signals: [f32; 8],
    /// Où en est OpenRGB lancé par Prisme (voir [`crate::server::Phase`]).
    pub server: u32,
    /// YUNZII AL80 : 0 absent, 1 touche par touche, 2 une seule couleur pour tout le clavier.
    pub al80: u32,
    /// Watercooling AORUS connecté.
    pub aio: u32,
}

pub struct Ipc {
    map: HANDLE,
    lock: HANDLE,
    p: *mut Shm,
    pub reload: HANDLE,
    pub quit: HANDLE,
    /// La fenêtre demande à revoir le tour d'allumage.
    pub intro: HANDLE,
}
unsafe impl Send for Ipc {}
unsafe impl Sync for Ipc {}

struct Guard(HANDLE);
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
        }
    }
}

pub const ENGINE_MUTEX: &str = "Engine";
pub const UI_MUTEX: &str = "Ui";
pub const SCREENS_MUTEX: &str = "Ecrans";

/// Préfixe des objets partagés. `PRISME_ESPACE` ouvre une fenêtre de développement à part, sans moteur.
pub fn space() -> String {
    std::env::var("PRISME_ESPACE").ok().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())).unwrap_or_else(|| "Prisme".into())
}
fn mutex(name: &str) -> HSTRING {
    HSTRING::from(format!("Local\\{}{name}", space()))
}

/// Renvoie le verrou si ce processus est le seul de son espèce.
pub fn single_instance(name: &str) -> Option<HANDLE> {
    unsafe {
        let h = CreateMutexW(None, true, &mutex(name)).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return None;
        }
        Some(h)
    }
}
pub fn engine_running() -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &mutex(ENGINE_MUTEX)) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

impl Ipc {
    pub fn replay_intro(&self) {
        unsafe {
            let _ = SetEvent(self.intro);
        }
    }
    pub fn open() -> Result<Ipc> {
        Self::named(&space())
    }
    /// Canal isolé, pour les tests.
    pub fn named(n: &str) -> Result<Ipc> {
        unsafe {
            let name = |s: &str| HSTRING::from(format!("Local\\{n}2{s}"));
            let map = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size_of::<Shm>() as u32, &name("Shm"))?;
            let v = MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Shm>());
            if v.Value.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            Ok(Ipc {
                map,
                lock: CreateMutexW(None, false, &name("Lock"))?,
                p: v.Value as *mut Shm,
                reload: CreateEventW(None, false, false, &name("Reload"))?,
                quit: CreateEventW(None, true, false, &name("Quit"))?,
                intro: CreateEventW(None, false, false, &name("Intro"))?,
            })
        }
    }
    fn guard(&self) -> Option<Guard> {
        unsafe {
            // WAIT_ABANDONED : l'autre processus a planté ; les données restent bornées et revalidées
            let r = WaitForSingleObject(self.lock, 500);
            (r == WAIT_OBJECT_0 || r == WAIT_ABANDONED).then_some(Guard(self.lock))
        }
    }
    /// Publie la configuration ; renvoie le nouveau numéro de version.
    pub fn put_config(&self, c: &Config, notify: bool) -> Option<u32> {
        let j = serde_json::to_vec(c).ok()?;
        if j.len() > CFG_MAX {
            return None;
        }
        let _g = self.guard()?;
        unsafe {
            let dst = std::ptr::addr_of_mut!((*self.p).cfg) as *mut u8;
            std::ptr::copy_nonoverlapping(j.as_ptr(), dst, j.len());
            (*self.p).cfg_len = j.len() as u32;
            (*self.p).cfg_seq = (*self.p).cfg_seq.wrapping_add(1).max(1);
            if notify {
                let _ = SetEvent(self.reload);
            }
            Some((*self.p).cfg_seq)
        }
    }
    pub fn seq(&self) -> u32 {
        unsafe { std::ptr::addr_of!((*self.p).cfg_seq).read_volatile() }
    }
    pub fn get_config(&self) -> Option<(u32, Config)> {
        let (seq, bytes) = {
            let _g = self.guard()?;
            unsafe {
                let n = ((*self.p).cfg_len as usize).min(CFG_MAX);
                let src = std::ptr::addr_of!((*self.p).cfg) as *const u8;
                ((*self.p).cfg_seq, std::slice::from_raw_parts(src, n).to_vec())
            }
        };
        let mut c: Config = serde_json::from_slice(&bytes).ok()?;
        c.normalize();
        Some((seq, c))
    }
    /// Publie l'état ; l'image n'est copiée que si l'interface regarde.
    pub fn put_status(&self, mut s: Status, frame: &[Rgb]) {
        let Some(_g) = self.guard() else { return };
        unsafe {
            s.tick = GetTickCount64();
            (*self.p).status = s;
            let n = frame.len().min(LED_MAX);
            (&mut (*self.p).frame)[..n].copy_from_slice(&frame[..n]);
            (*self.p).nled = n as u32;
        }
    }
    pub fn get_status(&self, frame: &mut Vec<Rgb>) -> Option<Status> {
        let _g = self.guard()?;
        unsafe {
            (*self.p).ui_tick = GetTickCount64();
            let n = ((*self.p).nled as usize).min(LED_MAX);
            frame.clear();
            frame.extend_from_slice(&(&(*self.p).frame)[..n]);
            let s = (*self.p).status;
            (GetTickCount64().saturating_sub(s.tick) < 3000).then_some(s)
        }
    }
    /// Raison de l'extinction (voir [`Status::off`]), sans se faire passer pour l'interface.
    pub fn off(&self) -> u32 {
        unsafe { std::ptr::addr_of!((*self.p).status.off).read_volatile() }
    }
    pub fn ui_watching(&self) -> bool {
        unsafe {
            let t = std::ptr::addr_of!((*self.p).ui_tick).read_volatile();
            t != 0 && GetTickCount64().saturating_sub(t) < 1500
        }
    }
}
impl Drop for Ipc {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.p as _ });
            for h in [self.map, self.lock, self.reload, self.quit, self.intro] {
                let _ = CloseHandle(h);
            }
        }
    }
}

/// État des écrans, publié par `prisme-ecrans.exe` et lu par l'interface.
pub struct Board {
    map: HANDLE,
    lock: HANDLE,
    p: *mut BoardShm,
}
const BOARD_MAX: usize = 256 * 1024;
#[repr(C)]
struct BoardShm {
    tick: u64,
    len: u32,
    data: [u8; BOARD_MAX],
}
unsafe impl Send for Board {}
unsafe impl Sync for Board {}
impl Board {
    pub fn named(n: &str) -> Result<Board> {
        unsafe {
            let name = |s: &str| HSTRING::from(format!("Local\\{n}2Ecrans{s}"));
            let map = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size_of::<BoardShm>() as u32, &name("Shm"))?;
            let v = MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<BoardShm>());
            if v.Value.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            Ok(Board { map, lock: CreateMutexW(None, false, &name("Lock"))?, p: v.Value as _ })
        }
    }
    fn guard(&self) -> Option<Guard> {
        unsafe {
            let r = WaitForSingleObject(self.lock, 200);
            (r == WAIT_OBJECT_0 || r == WAIT_ABANDONED).then_some(Guard(self.lock))
        }
    }
    pub fn put(&self, s: &crate::screens::States) {
        let Ok(j) = serde_json::to_vec(s) else { return };
        let (true, Some(_g)) = (j.len() <= BOARD_MAX, self.guard()) else { return };
        unsafe {
            std::ptr::copy_nonoverlapping(j.as_ptr(), std::ptr::addr_of_mut!((*self.p).data) as *mut u8, j.len());
            (*self.p).len = j.len() as u32;
            (*self.p).tick = GetTickCount64();
        }
    }
    /// Rien si le programme des écrans ne tourne pas.
    pub fn get(&self) -> Option<crate::screens::States> {
        let b = {
            let _g = self.guard()?;
            unsafe {
                let t = (*self.p).tick;
                if t == 0 || GetTickCount64().saturating_sub(t) > 3000 {
                    return None;
                }
                let n = ((*self.p).len as usize).min(BOARD_MAX);
                std::slice::from_raw_parts(std::ptr::addr_of!((*self.p).data) as *const u8, n).to_vec()
            }
        };
        serde_json::from_slice(&b).ok()
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.p as _ });
            let _ = CloseHandle(self.map);
            let _ = CloseHandle(self.lock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn etat_des_ecrans() {
        use crate::screens::{Phase, State, States};
        let (a, b) = (Board::named("Test2").unwrap(), Board::named("Test2").unwrap());
        assert!(b.get().is_none());
        let s: States = [("tryx".to_string(), State { progress: Some(0.5), ..State::new(Phase::Busy, "é") })].into();
        a.put(&s);
        assert_eq!(b.get().unwrap(), s);
    }
    #[test]
    fn aller_retour() {
        let (a, b) = (Ipc::named("Test1").unwrap(), Ipc::named("Test1").unwrap());
        let c = Config { brightness: 0.42, ..Default::default() };
        let s = a.put_config(&c, true).unwrap();
        assert_eq!(b.get_config().unwrap(), (s, c));
        assert_eq!(unsafe { WaitForSingleObject(b.reload, 0) }, WAIT_OBJECT_0);
        assert!(!a.ui_watching());
        let mut f = vec![];
        a.put_status(Status { kb: 1, ..Default::default() }, &[[1, 2, 3]; 5000]);
        assert_eq!(b.get_status(&mut f).unwrap().kb, 1);
        assert_eq!(f.len(), LED_MAX);
        assert!(a.ui_watching());
    }
}
