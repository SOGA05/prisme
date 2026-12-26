//! Écran Windows secondaire : une fenêtre sans bord qui le recouvre, jamais sur l'écran principal.
use super::canvas::Canvas;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Window {
    h: HWND,
    at: (i32, i32, u32, u32),
    bgr: Vec<u8>,
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => LRESULT(1),
            WM_SETCURSOR => {
                SetCursor(None);
                LRESULT(1)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
impl Window {
    /// À créer et utiliser depuis un seul fil.
    pub fn open(x: i32, y: i32, w: u32, h: u32) -> Result<Window, String> {
        unsafe {
            let inst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("PrismeEcran"), ..Default::default() };
            RegisterClassW(&class);
            // ni barre des tâches, ni focus : un jeu en cours n'est pas dérangé
            let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let hw = CreateWindowExW(ex, w!("PrismeEcran"), PCWSTR::null(), WS_POPUP, x, y, w as i32, h as i32, None, None, Some(inst.into()), None).map_err(|e| e.to_string())?;
            let _ = ShowWindow(hw, SW_SHOWNOACTIVATE);
            Ok(Window { h: hw, at: (x, y, w, h), bgr: vec![] })
        }
    }
    pub fn place(&mut self, x: i32, y: i32, w: u32, h: u32) {
        if self.at != (x, y, w, h) {
            self.at = (x, y, w, h);
            unsafe {
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), x, y, w as i32, h as i32, SWP_NOACTIVATE);
            }
        }
    }
    pub fn pump(&self) {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
    }
    pub fn show(&mut self, c: &Canvas) {
        let stride = (c.w as usize * 3).next_multiple_of(4);
        self.bgr.resize(stride * c.h as usize, 0);
        for (s, d) in c.px.chunks_exact(c.w as usize * 3).zip(self.bgr.chunks_exact_mut(stride)) {
            for (a, b) in s.chunks_exact(3).zip(d.chunks_exact_mut(3)) {
                (b[0], b[1], b[2]) = (a[2], a[1], a[0]);
            }
        }
        let head = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: c.w as i32, biHeight: -(c.h as i32), biPlanes: 1, biBitCount: 24, ..Default::default()
        };
        unsafe {
            let dc = GetDC(Some(self.h));
            SetDIBitsToDevice(dc, 0, 0, c.w, c.h, 0, 0, 0, c.h, self.bgr.as_ptr() as _, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS);
            ReleaseDC(Some(self.h), dc);
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.h);
        }
    }
}
