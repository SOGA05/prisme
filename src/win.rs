//! Petits utilitaires Windows partagés.
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Temps processeur consommé par ce processus (secondes, tous cœurs confondus) et mémoire privée.
pub fn self_cost() -> (f64, u32) {
    unsafe {
        let me = GetCurrentProcess();
        let [mut a, mut b, mut k, mut u] = [FILETIME::default(); 4];
        let _ = GetProcessTimes(me, &mut a, &mut b, &mut k, &mut u);
        let s = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let _ = K32GetProcessMemoryInfo(me, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, n);
        (s(k) + s(u), m.PrivateUsage.min(u32::MAX as usize) as u32)
    }
}

/// Nom de l'exécutable qui possède une fenêtre (« jeu.exe »).
pub fn exe_of(h: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if !ok {
            return String::new();
        }
        String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_string()
    }
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 {
            (*(l.0 as *mut Vec<String>)).push(exe_of(h));
        }
    }
    true.into()
}
/// Applications ayant une fenêtre visible, triées et sans doublon.
pub fn open_apps() -> Vec<String> {
    let mut v: Vec<String> = vec![];
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v.retain(|e| !e.is_empty() && !e.starts_with("prisme"));
    v.sort_by_key(|e| e.to_lowercase());
    v.dedup();
    v
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Prisme"), RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}
pub fn set_autostart(on: bool) -> bool {
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Prisme")) == ERROR_SUCCESS;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let v: Vec<u16> = format!("\"{}\" --tray", exe.with_file_name("prisme.exe").display()).encode_utf16().chain([0]).collect();
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Prisme"), REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32) == ERROR_SUCCESS
    }
}

pub fn open_url(url: &str) {
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &windows::core::HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Fenêtre « Ouvrir » de Windows.
pub fn pick_file<'a>(title: &str, exts: impl Iterator<Item = &'a &'a str>) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
    let (name, spec) = (HSTRING::from(title), HSTRING::from(exts.map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }]).ok()?;
        d.Show(ui_window()).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// La fenêtre de réglage, si elle est ouverte. Un dossier « Prisme » de l'Explorateur porte le même titre :
/// la classe, celle de winit, évite de les confondre.
fn ui_window() -> Option<HWND> {
    unsafe { FindWindowW(w!("Window Class"), w!("Prisme")).ok() }
}

/// Réglage Windows « Effets d'animation ».
pub fn animations() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on.as_bool()
}
/// Donne à la barre de titre la couleur de la fenêtre (Windows 11 ; sans effet avant).
pub fn tint_title_bar(c: [u8; 3]) {
    use windows::Win32::Graphics::Dwm::*;
    unsafe {
        let Some(h) = ui_window() else { return };
        let v = c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
        for a in [DWMWA_CAPTION_COLOR, DWMWA_BORDER_COLOR] {
            let _ = DwmSetWindowAttribute(h, a, &v as *const _ as _, 4);
        }
    }
}

/// Message simple de Windows, quand la fenêtre de Prisme ne peut pas s'afficher.
pub fn alert(text: &str) {
    unsafe {
        MessageBoxW(None, &windows::core::HSTRING::from(text), w!("Prisme"), MB_OK | MB_ICONWARNING);
    }
}
/// Ramène au premier plan l'interface déjà ouverte.
pub fn focus_ui() {
    unsafe {
        if let Some(h) = ui_window() {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
    }
}
