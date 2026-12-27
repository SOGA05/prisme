//! Autres logiciels RGB : les trouver et, si l'utilisateur le veut, les fermer.
//!
//! Deux logiciels sur les mêmes LED se battent, et OpenRGB peut alors ne voir aucun appareil.
//! Noms de programmes et de services : catalogue de Hypercolor (Apache-2.0, github.com/hyperb1iss/hypercolor)
//! et liste de Tune Center (GPL-3.0, github.com/Atimaniac/tune-center).
use crate::model::{on_board, Config};
use crate::waterforce;
use std::time::{Duration, Instant};
use windows::core::{BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Services::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Matériel que le logiciel dispute à Prisme.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    All,
    Keyboard,
    Board,
    /// Matériel que Prisme ne pilote que par OpenRGB.
    Bridge,
}
/// Ce que le logiciel fait d'autre, et qui s'arrête avec lui.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Also {
    Nothing,
    Buttons,
    Cooling,
}
pub struct Rival {
    pub id: &'static str,
    pub name: &'static str,
    /// En minuscules.
    procs: &'static [&'static str],
    /// Dans l'ordre d'arrêt : le gardien avant le service qu'il relance.
    services: &'static [&'static str],
    pub scope: Scope,
    pub also: Also,
}

macro_rules! rivals {
    ($($id:literal $name:literal $scope:ident $also:ident [$($p:literal),*] [$($s:literal),*];)*) => {
        &[$(Rival { id: $id, name: $name, procs: &[$($p),*], services: &[$($s),*], scope: Scope::$scope, also: Also::$also }),*]
    };
}
pub const RIVALS: &[Rival] = rivals![
    "signalrgb" "SignalRGB" All Cooling ["signalrgb.exe", "signalrgblauncher.exe", "signalrgbservice.exe"] ["SignalRgb.Service"];
    "wootility" "Wootility" Keyboard Nothing ["wootility.exe"] [];
    "gigabyte" "GIGABYTE Control Center" Board Cooling ["gcc.exe", "rgbfusion.exe", "selledv2.exe"] [];
    "msi" "MSI Center" Bridge Cooling
        ["ledkeeper2.exe", "mystic_light_service.exe", "lightkeeperservice.exe", "msi.centralserver.exe", "msi center.exe", "mysticlight.exe", "dragon center.exe"]
        ["Mystic_Light_Service", "LightKeeperService", "MSI_Center_Service", "MSI_Central_Service"];
    "asus" "ASUS Armoury Crate" Bridge Cooling
        ["armourycrate.exe", "armourycrate.service.exe", "armourycrate.usersessionhelper.exe", "lightingservice.exe", "aac3572mbhal_x86.exe", "aac3572dramhal_x86.exe"]
        ["ArmouryCrateService", "LightingService"];
    "asrock" "ASRock Polychrome RGB" Bridge Nothing ["asrpolychromergb.exe", "asrrgbled.exe"] [];
    "razer" "Razer Synapse" Bridge Buttons
        ["razerappengine.exe", "razer synapse 3.exe", "razer synapse service.exe", "razer synapse service process.exe"] ["Razer Synapse Service"];
    "logitech" "Logitech G HUB" Bridge Buttons ["lghub.exe", "lghub_agent.exe", "lghub_system_tray.exe"] [];
    "steelseries" "SteelSeries GG" Bridge Buttons ["steelseriesgg.exe", "steelseriesengine.exe", "steelseriesprism.exe"] [];
    "corsair" "Corsair iCUE" Bridge Cooling ["icue.exe", "corsair.service.exe", "icuedevicepluginhost.exe"] ["iCUEDevicePluginHost", "CorsairService"];
    "nzxt" "NZXT CAM" Bridge Cooling ["nzxt cam.exe", "cam_helper.exe"] ["CAMService"];
    "lianli" "Lian Li L-Connect" Bridge Cooling ["l-connect 3.exe", "l-connect 2.exe", "l-connect-service.exe"] ["LConnectServiceWatcher", "LConnectService"];
    "thermaltake" "Thermaltake TT RGB Plus" Bridge Cooling ["ttrgbplus.exe", "ttrgbplusgui.exe", "ttrgbplusgui_v3.exe"] [];
];

impl Rival {
    /// Ce logiciel gêne-t-il le matériel que Prisme éclaire avec cette configuration ?
    fn matters(&self, c: &Config) -> bool {
        let direct = |kb: bool| c.zones.iter().any(|(k, z)| z.enabled && if kb { k == "kb" } else { on_board(k) });
        match self.scope {
            Scope::All => true,
            Scope::Keyboard => direct(true),
            Scope::Board => direct(false) || c.openrgb,
            Scope::Bridge => c.openrgb,
        }
    }
    /// Fermé d'office sans danger ? Un logiciel qui règle aussi des ventilateurs demande d'abord un accord explicite.
    pub fn safe(&self, c: &Config) -> bool {
        self.also != Also::Cooling || c.may_close.iter().any(|i| i == self.id)
    }
}
pub fn by_id(id: &str) -> Option<&'static Rival> {
    RIVALS.iter().find(|r| r.id == id)
}

/// (numéro, nom en minuscules) de chaque programme en cours.
pub fn processes() -> Vec<(u32, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(h, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            v.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
            more = Process32NextW(h, &mut e).is_ok();
        }
        let _ = CloseHandle(h);
    }
    v
}
fn path(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { String::from_utf16_lossy(&b[..n as usize]).to_lowercase() } else { String::new() }
    }
}
/// `gcc.exe` est aussi le nom d'un compilateur très répandu : son dossier tranche.
fn matches(r: &Rival, name: &str, path: impl FnOnce() -> String) -> bool {
    r.procs.contains(&name) && (name != "gcc.exe" || path().contains("gigabyte"))
}
fn pids(r: &Rival, all: &[(u32, String)]) -> Vec<u32> {
    all.iter().filter(|(pid, n)| matches(r, n, || path(*pid))).map(|p| p.0).collect()
}
/// La pompe d'un WATERFORCE suit la température envoyée par le logiciel Gigabyte : sans lui, elle garderait la dernière reçue.
fn vital(r: &Rival, cooler: impl FnOnce() -> bool) -> bool {
    r.id == "gigabyte" && cooler()
}
/// Logiciels ouverts qui gênent cette configuration.
pub fn running(c: &Config) -> Vec<&'static Rival> {
    let all = processes();
    RIVALS.iter().filter(|r| r.matters(c) && !pids(r, &all).is_empty() && !vital(r, waterforce::present)).collect()
}

unsafe extern "system" fn ask_close(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if (*(l.0 as *const Vec<u32>)).contains(&pid) && IsWindowVisible(h).as_bool() {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    true.into()
}
/// Demande poliment, puis arrête ce qui reste (beaucoup se cachent près de l'horloge au lieu de se fermer).
fn close_programs(list: &[&Rival]) {
    let all = processes();
    let ids: Vec<u32> = list.iter().filter(|r| !vital(r, waterforce::present)).flat_map(|r| pids(r, &all)).collect();
    if ids.is_empty() {
        return;
    }
    unsafe {
        let open: Vec<HANDLE> = ids.iter().filter_map(|p| OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, *p).ok()).collect();
        let _ = EnumWindows(Some(ask_close), LPARAM(&ids as *const _ as isize));
        let end = Instant::now() + Duration::from_millis(1500);
        for h in &open {
            WaitForSingleObject(*h, end.saturating_duration_since(Instant::now()).as_millis() as u32);
        }
        for h in open {
            if WaitForSingleObject(h, 0) != WAIT_OBJECT_0 {
                let _ = TerminateProcess(h, 0);
                WaitForSingleObject(h, 1000);
            }
            let _ = CloseHandle(h);
        }
    }
}
/// Ferme ces logiciels et renvoie ceux qui tournent encore (il faut alors les droits administrateur).
pub fn close(list: &[&'static Rival]) -> Vec<&'static Rival> {
    close_programs(list);
    std::thread::sleep(Duration::from_millis(300));
    let all = processes();
    list.iter().filter(|r| !pids(r, &all).is_empty()).copied().collect()
}

/// Arrête un service jusqu'au prochain démarrage de Windows, sans rien changer à ses réglages.
fn stop_service(name: &str) {
    unsafe {
        let Ok(m) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else { return };
        if let Ok(s) = OpenServiceW(m, &HSTRING::from(name), SERVICE_STOP | SERVICE_QUERY_STATUS) {
            let mut st = SERVICE_STATUS::default();
            let _ = ControlService(s, SERVICE_CONTROL_STOP, &mut st);
            let end = Instant::now() + Duration::from_secs(6);
            while Instant::now() < end && QueryServiceStatus(s, &mut st).is_ok() && st.dwCurrentState != SERVICE_STOPPED {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = CloseServiceHandle(s);
        }
        let _ = CloseServiceHandle(m);
    }
}
/// Côté administrateur : seuls les logiciels du tableau ci-dessus peuvent être visés, quel que soit l'argument.
pub fn close_as_admin(ids: &str) {
    let list: Vec<&Rival> = ids.split(',').filter_map(by_id).collect();
    for s in list.iter().flat_map(|r| r.services) {
        stop_service(s);
    }
    close_programs(&list);
}
/// Demande l'accord de Windows, puis ferme aussi les services. Renvoie ce qui tourne encore.
pub fn close_elevated(list: &[&'static Rival]) -> Vec<&'static Rival> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::*;
    let ids: Vec<&str> = list.iter().map(|r| r.id).collect();
    if let Ok(exe) = std::env::current_exe() {
        let (exe, args) = (HSTRING::from(exe.with_file_name("prisme.exe").as_os_str()), HSTRING::from(format!("--fermer {}", ids.join(","))));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            if ShellExecuteExW(&mut i).is_ok() && !i.hProcess.is_invalid() {
                WaitForSingleObject(i.hProcess, 40_000);
                let _ = CloseHandle(i.hProcess);
            }
        }
    }
    let all = processes();
    list.iter().filter(|r| !pids(r, &all).is_empty()).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_coherent() {
        let mut seen = std::collections::HashSet::new();
        for r in RIVALS {
            assert!(seen.insert(r.id) && !r.id.contains(','));
            for p in r.procs {
                assert_eq!(*p, p.to_lowercase(), "les noms sont comparés en minuscules");
                assert!(p.ends_with(".exe") && seen.insert(p), "{p} en double");
                assert!(!p.contains("openrgb") && !p.starts_with("prisme"), "ne jamais fermer nos propres outils");
            }
        }
    }
    #[test]
    fn le_compilateur_gcc_n_est_pas_gigabyte() {
        let g = by_id("gigabyte").unwrap();
        assert!(!matches(g, "gcc.exe", || "c:\\msys64\\mingw64\\bin\\gcc.exe".into()));
        assert!(!matches(g, "gcc.exe", String::new), "dossier inconnu : ne pas y toucher");
        assert!(matches(g, "gcc.exe", || "c:\\program files\\gigabyte\\control center\\gcc.exe".into()));
        assert!(!matches(g, "notepad.exe", String::new));
    }
    #[test]
    fn ne_jamais_priver_la_pompe_de_temperature() {
        assert!(vital(by_id("gigabyte").unwrap(), || true) && !vital(by_id("gigabyte").unwrap(), || false));
        assert!(!vital(by_id("msi").unwrap(), || true));
    }
    #[test]
    fn seulement_ce_qui_gene() {
        let mut c = Config::default();
        let on = |c: &Config, id: &str| by_id(id).unwrap().matters(c);
        assert!(on(&c, "wootility") && on(&c, "gigabyte") && on(&c, "signalrgb") && !on(&c, "msi"));
        c.zones.values_mut().for_each(|z| z.enabled = false);
        assert!(!on(&c, "wootility") && !on(&c, "gigabyte") && on(&c, "signalrgb"));
        c.openrgb = true;
        assert!(on(&c, "msi") && on(&c, "gigabyte") && on(&c, "logitech") && !on(&c, "wootility"));
    }
    /// Un vrai programme, lancé pour l'occasion, est bien trouvé puis fermé.
    #[test]
    fn fermer_un_programme() {
        let dir = std::env::temp_dir().join(format!("prisme-rival-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("asrrgbled.exe");
        std::fs::copy("C:/Windows/System32/ping.exe", &exe).unwrap();
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new(&exe).args(["-n", "60", "127.0.0.1"]).creation_flags(0x0800_0000).spawn().unwrap();
        let c = Config { openrgb: true, ..Default::default() };
        let r = by_id("asrock").unwrap();
        assert!(running(&c).iter().any(|x| x.id == "asrock"));
        assert!(close(&[r]).is_empty());
        assert!(child.try_wait().unwrap().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
