//! Accès HID minimal (SetupAPI + hid.dll), sans dépendance externe.
use std::ffi::c_void;
use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::IO::*;

#[derive(Clone, Debug)]
pub struct HidInfo {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: u16,
    pub output_len: u16,
    pub feature_len: u16,
    pub product: String,
}

pub struct Hid {
    h: HANDLE,
    ev: HANDLE,
    pub info: HidInfo,
}
unsafe impl Send for Hid {}

impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
            let _ = CloseHandle(self.ev);
        }
    }
}

fn open_raw(path: &str, access: u32) -> Result<HANDLE> {
    unsafe {
        CreateFileW(
            &HSTRING::from(path),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            None,
        )
    }
}

fn parse_hex(path: &str, key: &str) -> u16 {
    path.find(key)
        .and_then(|i| path.get(i + key.len()..i + key.len() + 4))
        .and_then(|s| u16::from_str_radix(s, 16).ok())
        .unwrap_or(0)
}

/// Énumère les interfaces HID dont le VID est accepté par `want`.
pub fn enumerate(want: impl Fn(u16, u16) -> bool) -> Vec<HidInfo> {
    let mut out = vec![];
    unsafe {
        let guid = HidD_GetHidGuid();
        let Ok(set) = SetupDiGetClassDevsW(
            Some(&guid),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        ) else {
            return out;
        };
        for i in 0.. {
            let mut d = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(set, None, &guid, i, &mut d).is_err() {
                break;
            }
            let mut need = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(set, &d, None, 0, Some(&mut need), None);
            if need == 0 {
                continue;
            }
            // u32 pour garantir l'alignement de la structure
            let mut buf = vec![0u32; (need as usize).div_ceil(4) + 1];
            let det = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*det).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &d, Some(det), need, None, None).is_err() {
                continue;
            }
            let p = std::ptr::addr_of!((*det).DevicePath) as *const u16;
            let path = PCWSTR(p).to_string().unwrap_or_default().to_lowercase();
            let (vid, pid) = (parse_hex(&path, "vid_"), parse_hex(&path, "pid_"));
            if !want(vid, pid) {
                continue;
            }
            if let Some(info) = query(&path, vid, pid) {
                out.push(info);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

fn query(path: &str, vid: u16, pid: u16) -> Option<HidInfo> {
    unsafe {
        let h = open_raw(path, 0).ok()?;
        let mut pp = PHIDP_PREPARSED_DATA::default();
        let mut caps = HIDP_CAPS::default();
        let ok = HidD_GetPreparsedData(h, &mut pp) != 0;
        if ok {
            let _ = HidP_GetCaps(pp, &mut caps);
            let _ = HidD_FreePreparsedData(pp);
        }
        let mut name = [0u16; 126];
        let named = HidD_GetProductString(h, name.as_mut_ptr() as *mut c_void, 252) != 0;
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let n = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        Some(HidInfo {
            path: path.into(),
            vid,
            pid,
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            input_len: caps.InputReportByteLength,
            output_len: caps.OutputReportByteLength,
            feature_len: caps.FeatureReportByteLength,
            product: if named { String::from_utf16_lossy(&name[..n]) } else { String::new() },
        })
    }
}

impl Hid {
    pub fn open(info: &HidInfo) -> Result<Hid> {
        unsafe {
            let h = open_raw(&info.path, (GENERIC_READ | GENERIC_WRITE).0)?;
            let ev = CreateEventW(None, true, false, PCWSTR::null())?;
            Ok(Hid { h, ev, info: info.clone() })
        }
    }

    /// `data[0]` est l'identifiant de rapport ; complété à la taille attendue par le pilote.
    pub fn set_feature(&self, data: &[u8]) -> bool {
        let mut b = data.to_vec();
        b.resize((self.info.feature_len as usize).max(data.len()), 0);
        unsafe { HidD_SetFeature(self.h, b.as_ptr() as *const c_void, b.len() as u32) != 0 }
    }

    pub fn get_feature(&self, id: u8) -> Option<Vec<u8>> {
        let mut b = vec![0u8; self.info.feature_len as usize];
        *b.first_mut()? = id;
        unsafe { HidD_GetFeature(self.h, b.as_mut_ptr() as *mut c_void, b.len() as u32) != 0 }.then_some(b)
    }

    fn finish(&self, ov: &OVERLAPPED, ms: u32) -> Option<usize> {
        unsafe {
            let mut n = 0u32;
            if WaitForSingleObject(self.ev, ms) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.h, Some(ov));
                // attendre la fin réelle : le noyau écrit encore dans `ov`
                let _ = GetOverlappedResult(self.h, ov, &mut n, true);
                return None;
            }
            GetOverlappedResult(self.h, ov, &mut n, true).ok()?;
            Some(n as usize)
        }
    }

    pub fn write(&self, data: &[u8], ms: u32) -> bool {
        let mut b = data.to_vec();
        b.resize((self.info.output_len as usize).max(data.len()), 0);
        unsafe {
            let mut ov = OVERLAPPED { hEvent: self.ev, ..Default::default() };
            if let Err(e) = WriteFile(self.h, Some(&b), None, Some(&mut ov)) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return false;
                }
            }
            self.finish(&ov, ms).is_some()
        }
    }

    pub fn read(&self, ms: u32) -> Option<Vec<u8>> {
        let mut b = vec![0u8; self.info.input_len as usize];
        unsafe {
            let mut ov = OVERLAPPED { hEvent: self.ev, ..Default::default() };
            if let Err(e) = ReadFile(self.h, Some(&mut b), None, Some(&mut ov)) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return None;
                }
            }
            let n = self.finish(&ov, ms)?;
            b.truncate(n);
            Some(b)
        }
    }
}
