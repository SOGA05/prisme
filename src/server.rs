//! OpenRGB géré par Prisme : installé à la demande, lancé sans fenêtre, arrêté avec le moteur.
//! Si l'utilisateur a déjà le sien ouvert, Prisme s'en sert et n'en lance pas un second.
use crate::devices::{detected, Detected};
use crate::rivals;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;

/// Version officielle, figée avec son empreinte : une archive modifiée est refusée.
const URL: &str = "https://github.com/CalcProgrammer1/OpenRGB/releases/download/release_1.1/OpenRGB_1.1_Windows_64_8e16de2.zip";
const SHA256: &str = "63291726c6fc84eb479ef2ee752e97e1187f6ce9c49fd27eee40ded588a8172a";
const SIZE: u64 = 22_019_605;
const VERSION: &str = "1.1";
pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

/// Où en est OpenRGB, transmis à l'interface dans [`crate::ipc::Status::server`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u32)]
pub enum Phase {
    #[default]
    Idle,
    /// Lancé par Prisme : il démarre ou cherche le matériel.
    Starting,
    Missing,
    /// Ouvert par l'utilisateur, mais son serveur est arrêté.
    Closed,
    /// Un autre logiciel RGB l'empêcherait de voir le matériel.
    Blocked,
    /// Il manque les bibliothèques Visual C++ de Microsoft.
    Runtime,
    Failed,
}
impl Phase {
    pub fn from(n: u32) -> Phase {
        use Phase::*;
        [Idle, Starting, Missing, Closed, Blocked, Runtime, Failed].into_iter().find(|p| *p as u32 == n).unwrap_or_default()
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Prisme").join("openrgb")
}
fn own_exe() -> PathBuf {
    home().join(VERSION).join("OpenRGB.exe")
}
/// (programme, vrai si c'est la copie de Prisme)
fn find() -> Option<(PathBuf, bool)> {
    let system = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join("OpenRGB").join("OpenRGB.exe");
    [(own_exe(), true), (system, false)].into_iter().find(|p| p.0.is_file())
}
pub fn installed() -> bool {
    find().is_some()
}
pub(crate) fn system32(f: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join(f)
}
fn runtime() -> bool {
    ["msvcp140.dll", "msvcp140_codecvt_ids.dll", "vcruntime140.dll", "vcruntime140_1.dll"].iter().all(|f| system32(f).is_file())
}

/// Un groupe de processus que Windows arrête avec nous, même après un plantage.
struct Job(HANDLE);
impl Job {
    fn hold(c: &Child) -> Option<Job> {
        unsafe {
            let j = Job(CreateJobObjectW(None, None).ok()?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32).ok()?;
            AssignProcessToJobObject(j.0, HANDLE(c.as_raw_handle())).ok()?;
            Some(j)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Default)]
pub struct Server {
    child: Option<(Child, Option<Job>)>,
    started: Option<Instant>,
    looked: Option<Instant>,
    looks: u32,
    fails: u32,
    phase: Phase,
}
impl Server {
    pub fn phase(&self) -> Phase {
        self.phase
    }
    /// À appeler à chaque tour du moteur ; ne coûte rien tant qu'OpenRGB est connecté ou inutile.
    /// `guard` : attendre que les autres logiciels RGB soient fermés. `now` : ne pas attendre le prochain essai.
    pub fn tick(&mut self, cfg: &crate::model::Config, connected: bool, guard: bool, now: bool) {
        if !cfg.openrgb {
            if self.phase != Phase::Idle || self.child.is_some() || self.looks > 0 {
                *self = Server::default();
            }
            return;
        }
        if let Some((c, _)) = &mut self.child {
            if let Ok(None) = c.try_wait() {
                self.phase = if connected { Phase::Idle } else { Phase::Starting };
                return;
            }
            // un arrêt après une longue période de service n'est pas un échec de démarrage
            self.fails = if self.started.is_some_and(|t| t.elapsed() > Duration::from_secs(60)) { 1 } else { self.fails + 1 };
            self.child = None;
            self.phase = Phase::Failed;
            self.looked = Some(Instant::now());
        }
        if connected {
            (self.phase, self.fails, self.looks) = (Phase::Idle, 0, 0);
            return;
        }
        if now {
            self.looks = 0;
        }
        // chercher souvent au début, puis se faire oublier
        let pause = Duration::from_secs(match (self.fails, self.looks) { (0, 0..15) => 4, (0, _) => 20, (n, _) => (10 * n as u64).min(120) });
        if self.looked.is_some_and(|t| t.elapsed() < pause) && !(now && self.fails == 0) {
            return;
        }
        self.looked = Some(Instant::now());
        self.looks += 1;
        if rivals::processes().iter().any(|p| p.1 == "openrgb.exe") {
            self.phase = Phase::Closed;
            return;
        }
        let Some((exe, own)) = find() else {
            self.phase = Phase::Missing;
            return;
        };
        if !runtime() {
            self.phase = Phase::Runtime;
            return;
        }
        if guard && !rivals::running(cfg).is_empty() {
            self.phase = Phase::Blocked;
            return;
        }
        let mut c = Command::new(&exe);
        c.args(["--server", "--noautoconnect"]).current_dir(exe.parent().unwrap()).creation_flags(NO_WINDOW).stdout(Stdio::null()).stderr(Stdio::null());
        if own {
            let dir = home().join("config");
            skip_known(&dir, detected());
            c.arg("--config").arg(dir);
        }
        match c.spawn() {
            Ok(c) => {
                let j = Job::hold(&c);
                (self.child, self.started, self.phase) = (Some((c, j)), Some(Instant::now()), Phase::Starting);
            }
            Err(_) => (self.fails, self.phase) = (self.fails + 1, Phase::Failed),
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        if let Some((mut c, _)) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Le matériel que Prisme pilote en direct est caché à OpenRGB : ils ne se le disputent jamais.
fn skip_known(dir: &Path, d: Detected) {
    use serde_json::{json, Value};
    let file = dir.join("OpenRGB.json");
    let mut v: Value = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}));
    if !v.is_object() {
        v = json!({});
    }
    for (part, inner) in [("Detectors", "detectors")] {
        if !v[part].is_object() {
            v[part] = json!({});
        }
        if !v[part][inner].is_object() {
            v[part][inner] = json!({});
        }
        for (name, ours) in [("Wooting 80HE", d.kb), ("Gigabyte RGB Fusion 2 USB", d.mobo), ("Gigabyte Aorus Waterforce X II 360", d.aio)] {
            v[part][inner][name] = json!(!ours);
        }
    }
    let _ = std::fs::create_dir_all(dir);
    if let Ok(b) = serde_json::to_vec_pretty(&v) {
        // remplacement en une fois : une coupure ne laisse pas un fichier à moitié écrit
        let tmp = dir.join("OpenRGB.json.tmp");
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(tmp, file);
        }
    }
}

// ---------------------------------------------------------------- Installation

pub(crate) fn sha256(data: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::*;
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut h) }.is_ok().then(|| h.iter().map(|b| format!("{b:02x}")).collect())
}
/// Télécharge un fichier avec l'outil de Windows. `progress` va de 0 à 95.
pub(crate) fn fetch(url: &str, to: &Path, size: u64, progress: &AtomicU32) -> Result<(), String> {
    // curl et tar font partie de Windows depuis la version minimale demandée par Prisme
    let mut c = Command::new(system32("curl.exe"))
        .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--speed-limit", "1000", "--speed-time", "30", "-A", "Prisme", "-o"])
        .arg(to).arg(url).creation_flags(NO_WINDOW).spawn().map_err(|_| "Le téléchargement n'a pas pu démarrer.".to_string())?;
    let ok = loop {
        let n = std::fs::metadata(to).map_or(0, |m| m.len());
        progress.store((n * 95 / size).min(95) as u32, Relaxed);
        match c.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => break false,
        }
    };
    if ok { Ok(()) } else { Err("Le téléchargement a échoué. Vérifie ta connexion à Internet.".into()) }
}
/// Télécharge et range OpenRGB. `progress` va de 0 à 100. Les messages d'erreur sont en français, à traduire par `lang::msg`.
pub fn install(progress: &AtomicU32) -> Result<(), String> {
    let dir = home();
    std::fs::create_dir_all(&dir).map_err(|_| "Impossible d'écrire dans le dossier de Prisme.".to_string())?;
    let zip = dir.join("telechargement.zip");
    let _ = std::fs::remove_file(&zip);
    let r = fetch(URL, &zip, SIZE, progress).and_then(|_| unpack(&zip, SHA256, &dir.join(VERSION)));
    let _ = std::fs::remove_file(&zip);
    progress.store(100, Relaxed);
    r
}
fn unpack(zip: &Path, want: &str, to: &Path) -> Result<(), String> {
    let data = std::fs::read(zip).map_err(|_| "Le fichier téléchargé est illisible.".to_string())?;
    if sha256(&data).as_deref() != Some(want) {
        return Err("Le fichier téléchargé n'est pas celui attendu : rien n'a été installé.".into());
    }
    let tmp = to.with_extension("neuf");
    let _ = std::fs::remove_dir_all(&tmp);
    let fail = || "OpenRGB n'a pas pu être installé.".to_string();
    std::fs::create_dir_all(&tmp).map_err(|_| fail())?;
    let ok = Command::new(system32("tar.exe")).arg("-xf").arg(zip).arg("-C").arg(&tmp).creation_flags(NO_WINDOW).status().is_ok_and(|s| s.success());
    let inner = std::fs::read_dir(&tmp).ok().and_then(|d| d.flatten().map(|f| f.path()).find(|p| p.join("OpenRGB.exe").is_file()));
    let done = match inner {
        Some(p) if ok => {
            let _ = std::fs::remove_dir_all(to);
            std::fs::rename(p, to).map_err(|_| fail())
        }
        _ => Err(fail()),
    };
    let _ = std::fs::remove_dir_all(&tmp);
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("prisme-serveur-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn empreinte() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn archive_modifiee_refusee() {
        let d = dir("zip");
        // une archive minuscule, avec le même rangement que celle d'OpenRGB
        std::fs::create_dir_all(d.join("src/OpenRGB Windows 64-bit")).unwrap();
        std::fs::write(d.join("src/OpenRGB Windows 64-bit/OpenRGB.exe"), b"faux").unwrap();
        let zip = d.join("a.zip");
        assert!(Command::new(system32("tar.exe")).args(["-a", "-cf"]).arg(&zip).arg("-C").arg(d.join("src")).arg("OpenRGB Windows 64-bit").status().unwrap().success());
        assert!(unpack(&zip, SHA256, &d.join("1.1")).is_err());
        assert!(!d.join("1.1").exists());
        let real = sha256(&std::fs::read(&zip).unwrap()).unwrap();
        unpack(&zip, &real, &d.join("1.1")).unwrap();
        unpack(&zip, &real, &d.join("1.1")).unwrap(); // réinstaller par-dessus
        assert!(d.join("1.1/OpenRGB.exe").is_file() && !d.join("1.neuf").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn detecteurs_deja_pris_en_charge() {
        let d = dir("cfg");
        let read = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(d.join("OpenRGB.json")).unwrap()).unwrap();
        skip_known(&d, Detected { kb: true, ..Default::default() });
        assert_eq!(read()["Detectors"]["detectors"]["Wooting 80HE"], false);
        assert_eq!(read()["Detectors"]["detectors"]["Gigabyte RGB Fusion 2 USB"], true);
        // le reste du fichier est conservé, et un fichier abîmé est remplacé
        std::fs::write(d.join("OpenRGB.json"), br#"{"Autre":{"a":1},"Detectors":{"detectors":{"X":false}}}"#).unwrap();
        skip_known(&d, Detected { mobo: true, ..Default::default() });
        let v = read();
        assert!(v["Autre"]["a"] == 1 && v["Detectors"]["detectors"]["X"] == false && v["Detectors"]["detectors"]["Wooting 80HE"] == true);
        std::fs::write(d.join("OpenRGB.json"), b"[1,").unwrap();
        skip_known(&d, Detected { mobo: true, ..Default::default() });
        assert_eq!(read()["Detectors"]["detectors"]["Gigabyte RGB Fusion 2 USB"], false);
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn rien_a_faire_sans_openrgb() {
        let mut s = Server::default();
        (s.phase, s.fails) = (Phase::Failed, 3);
        s.tick(&crate::model::Config::default(), false, true, true);
        assert_eq!(s.phase(), Phase::Idle);
        for p in [Phase::Idle, Phase::Starting, Phase::Missing, Phase::Closed, Phase::Blocked, Phase::Runtime, Phase::Failed] {
            assert_eq!(Phase::from(p as u32), p);
        }
        assert_eq!(Phase::from(99), Phase::Idle);
    }
}
