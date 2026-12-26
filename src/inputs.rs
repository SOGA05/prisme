//! Sources : audio (WASAPI loopback), écran (duplication DXGI), charge système (Win32 + NVML).
//! Chacune vit dans son fil, démarré seulement quand un effet en a besoin.
use crate::expr::V;
use crate::render::{BANDS, SH, SW};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{Interface, Result, PCSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::GetSystemTimes;

/// Fil de capture qui s'arrête de lui-même quand on le lâche, sans faire attendre le moteur.
pub struct Source<T: Send + 'static> {
    stop: Arc<AtomicBool>,
    pub data: Arc<Mutex<T>>,
}
impl<T: Send + 'static> Source<T> {
    fn spawn(name: &str, init: T, f: fn(&AtomicBool, &Mutex<T>) -> Result<()>) -> Self {
        let (stop, data) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(init)));
        let (s, d) = (stop.clone(), data.clone());
        let _ = std::thread::Builder::new()
            .name(name.into())
            .stack_size(256 * 1024)
            .spawn(move || {
                // périphérique changé, plein écran exclusif, session verrouillée : on recommence
                while !s.load(Relaxed) {
                    let _ = f(&s, &d);
                    for _ in 0..10 {
                        if !s.load(Relaxed) {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            });
        Source { stop, data }
    }
}
impl<T: Send + 'static> Drop for Source<T> {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

// ---------------------------------------------------------------- Audio

#[derive(Clone, Copy, Default)]
pub struct AudioData {
    pub bands: [f32; BANDS],
    pub vol: f32,
}
pub fn audio() -> Source<AudioData> {
    Source::spawn("audio", AudioData::default(), audio_loop)
}

const FFT: usize = 2048;

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in s..s + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * cr - im[m] * ci, re[m] * ci + im[m] * cr);
                (re[m], im[m]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}

/// Analyse un bloc mono et met à jour les bandes avec contrôle automatique du gain.
pub struct Analyzer {
    ring: Vec<f32>,
    pos: usize,
    peak: f32,
    vpeak: f32,
    rate: f32,
    re: Vec<f32>,
    im: Vec<f32>,
}
impl Analyzer {
    pub fn new(rate: f32) -> Self {
        Analyzer { ring: vec![0.0; FFT], pos: 0, peak: 0.0, vpeak: 0.0, rate, re: vec![0.0; FFT], im: vec![0.0; FFT] }
    }
    pub fn push(&mut self, s: f32) {
        self.ring[self.pos] = s;
        self.pos = (self.pos + 1) % FFT;
    }
    pub fn analyze(&mut self, dt: f32, out: &mut AudioData) {
        let mut rms = 0.0;
        for i in 0..FFT {
            let s = self.ring[(self.pos + i) % FFT];
            if i >= FFT / 2 {
                rms += s * s;
            }
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos();
            self.re[i] = s * w;
            self.im[i] = 0.0;
        }
        let rms = (rms / (FFT / 2) as f32).sqrt();
        fft(&mut self.re, &mut self.im);
        let bin = self.rate / FFT as f32;
        let mut raw = [0.0f32; BANDS];
        let edge = |b: f32| 40.0 * (14000.0f32 / 40.0).powf(b / BANDS as f32);
        for (b, r) in raw.iter_mut().enumerate() {
            let lo = ((edge(b as f32) / bin) as usize).clamp(1, FFT / 2 - 1);
            let hi = ((edge(b as f32 + 1.0) / bin).ceil() as usize).clamp(lo + 1, FFT / 2);
            let m = (lo..hi).map(|k| self.re[k].hypot(self.im[k])).fold(0.0, f32::max) / (FFT / 4) as f32;
            *r = m * (1.0 + b as f32 * 0.12); // compense la pente naturelle de la musique
        }
        let fall = (-dt / 6.0).exp();
        self.peak = raw.iter().copied().fold(self.peak * fall, f32::max).max(0.004);
        self.vpeak = (self.vpeak * fall).max(rms).max(0.004);
        let env = |old: f32, new: f32| {
            let tau = if new > old { 0.015 } else { 0.18 };
            old + (new - old) * (1.0 - (-dt / tau).exp())
        };
        for (o, r) in out.bands.iter_mut().zip(raw) {
            *o = env(*o, (r / self.peak).sqrt().min(1.0));
        }
        out.vol = env(out.vol, (rms / self.vpeak).min(1.0));
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct MixFormat(*mut WAVEFORMATEX);
impl Drop for MixFormat {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as _)) }
    }
}

fn audio_loop(stop: &AtomicBool, out: &Mutex<AudioData>) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = ComGuard;
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let id = dev.GetId().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s })?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = MixFormat(client.GetMixFormat()?);
        let f = *fmt.0;
        // le mélangeur partagé de Windows travaille toujours en flottant 32 bits
        if f.wBitsPerSample != 32 || f.nChannels == 0 {
            return Err(E_FAIL.into());
        }
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, fmt.0, None)?;
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let ch = f.nChannels as usize;
        let mut an = Analyzer::new(f.nSamplesPerSec as f32);
        let mut cur = AudioData::default();
        let (mut ticks, mut silent) = (0u32, 0u32);
        const DT: u64 = 20;
        while !stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(DT));
            let mut got = false;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut fl) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut fl, None, None)?;
                if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !p.is_null() {
                    let s = std::slice::from_raw_parts(p as *const f32, n as usize * ch);
                    for fr in s.chunks_exact(ch) {
                        let m = fr.iter().sum::<f32>() / ch as f32;
                        an.push(if m.is_finite() { m } else { 0.0 });
                    }
                    got = true;
                }
                cap.ReleaseBuffer(n)?;
            }
            silent = if got { 0 } else { silent + 1 };
            if silent == 3 {
                an.ring.fill(0.0);
            }
            // plus rien à analyser après une seconde de silence complet
            if silent < 60 {
                an.analyze(DT as f32 / 1000.0, &mut cur);
                *out.lock().unwrap() = cur;
            }
            ticks += 1;
            if ticks % 100 == 0 {
                let d = en.GetDefaultAudioEndpoint(eRender, eConsole)?.GetId()?;
                let same = d.to_string().unwrap_or_default() == id;
                CoTaskMemFree(Some(d.0 as _));
                if !same {
                    break;
                }
            }
        }
        let _ = client.Stop();
        Ok(())
    }
}

// ---------------------------------------------------------------- Écran

pub fn screen() -> Source<Vec<V>> {
    Source::spawn("ecran", vec![[0.0; 3]; SW * SH], screen_loop)
}

fn screen_loop(stop: &AtomicBool, out: &Mutex<Vec<V>>) -> Result<()> {
    unsafe {
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
        let adapter = dev.cast::<IDXGIDevice>()?.GetAdapter()?;
        let output: IDXGIOutput1 = adapter.EnumOutputs(0)?.cast()?;
        let dup = output.DuplicateOutput(&dev)?;
        // le GPU réduit l'image par mipmaps ; seules quelques centaines de pixels reviennent au processeur
        let mut chain: Option<(ID3D11Texture2D, ID3D11ShaderResourceView, ID3D11Texture2D, u32, u32, u32)> = None;
        while !stop.load(Relaxed) {
            let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match dup.AcquireNextFrame(250, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                Err(e) => return Err(e),
            }
            if info.LastPresentTime != 0 {
                let tex: ID3D11Texture2D = res.unwrap().cast()?;
                let mut d = D3D11_TEXTURE2D_DESC::default();
                tex.GetDesc(&mut d);
                if d.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                    let _ = dup.ReleaseFrame();
                    return Err(E_FAIL.into());
                }
                if chain.is_none() {
                    let mut mip = 0;
                    while d.Width >> (mip + 1) >= SW as u32 * 2 && d.Height >> (mip + 1) >= SH as u32 {
                        mip += 1;
                    }
                    let (w, h) = (d.Width >> mip, d.Height >> mip);
                    let td = D3D11_TEXTURE2D_DESC {
                        MipLevels: mip + 1,
                        ArraySize: 1,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                        CPUAccessFlags: 0,
                        MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                        ..d
                    };
                    let sd = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..td };
                    let (mut t, mut s, mut v) = (None, None, None);
                    dev.CreateTexture2D(&td, None, Some(&mut t))?;
                    dev.CreateTexture2D(&sd, None, Some(&mut s))?;
                    let t = t.unwrap();
                    dev.CreateShaderResourceView(&t, None, Some(&mut v))?;
                    chain = Some((t, v.unwrap(), s.unwrap(), mip, w, h));
                }
                let (t, v, s, mip, w, h) = chain.as_ref().unwrap();
                ctx.CopySubresourceRegion(t, 0, 0, 0, 0, &tex, 0, None);
                ctx.GenerateMips(v);
                ctx.CopySubresourceRegion(s, 0, 0, 0, 0, t, *mip, None);
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                {
                    let px = std::slice::from_raw_parts(m.pData as *const u8, m.RowPitch as usize * *h as usize);
                    let mut o = out.lock().unwrap();
                    downsample(px, m.RowPitch as usize, *w as usize, *h as usize, &mut o);
                }
                ctx.Unmap(s, 0);
            }
            dup.ReleaseFrame()?;
            std::thread::sleep(Duration::from_millis(33));
        }
        Ok(())
    }
}

fn downsample(px: &[u8], pitch: usize, w: usize, h: usize, out: &mut [V]) {
    for j in 0..SH {
        for i in 0..SW {
            let (x0, y0) = (i * w / SW, j * h / SH);
            let (x1, y1) = (((i + 1) * w / SW).max(x0 + 1), ((j + 1) * h / SH).max(y0 + 1));
            let mut a = [0.0f32; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = &px[y * pitch + x * 4..];
                    for k in 0..3 {
                        a[k] += p[2 - k] as f32;
                    }
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as f32 * 255.0;
            out[j * SW + i] = a.map(|v| v / n);
        }
    }
}

// ---------------------------------------------------------------- Système

type NvInit = unsafe extern "C" fn() -> i32;
type NvHandle = unsafe extern "C" fn(u32, *mut usize) -> i32;
type NvUtil = unsafe extern "C" fn(usize, *mut [u32; 2]) -> i32;
type NvTemp = unsafe extern "C" fn(usize, u32, *mut u32) -> i32;
struct Nvml {
    dev: usize,
    util: NvUtil,
    temp: NvTemp,
}
impl Nvml {
    fn load() -> Option<Nvml> {
        unsafe {
            // System32 uniquement : pas de chargement de DLL depuis un dossier arbitraire
            let m = LoadLibraryExW(windows::core::w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let f = |n: &'static [u8]| GetProcAddress(m, PCSTR(n.as_ptr()));
            let init: NvInit = std::mem::transmute(f(b"nvmlInit_v2\0")?);
            let handle: NvHandle = std::mem::transmute(f(b"nvmlDeviceGetHandleByIndex_v2\0")?);
            let util: NvUtil = std::mem::transmute(f(b"nvmlDeviceGetUtilizationRates\0")?);
            let temp: NvTemp = std::mem::transmute(f(b"nvmlDeviceGetTemperature\0")?);
            let mut dev = 0;
            (init() == 0 && handle(0, &mut dev) == 0).then_some(Nvml { dev, util, temp })
        }
    }
}

#[derive(Default)]
pub struct Sensors {
    prev: (u64, u64),
    nv: Option<Option<Nvml>>,
    /// Charge (0..1) et température (°C) brutes ; absentes sans carte NVIDIA.
    pub gpu_raw: Option<(f32, f32)>,
}
impl Sensors {
    /// (cpu, ram, gpu, température GPU), tous ramenés à 0..1 (température : 30 à 90 °C).
    pub fn read(&mut self, gpu: bool) -> [f32; 4] {
        let mut o = [0.0; 4];
        unsafe {
            let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
                let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
                let (idle, total) = (t(i), t(k) + t(u));
                let (di, dt) = (idle.saturating_sub(self.prev.0), total.saturating_sub(self.prev.1));
                if self.prev.1 != 0 && dt > 0 {
                    o[0] = (1.0 - di as f32 / dt as f32).clamp(0.0, 1.0);
                }
                self.prev = (idle, total);
            }
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                o[1] = m.dwMemoryLoad as f32 / 100.0;
            }
            if gpu {
                if let Some(n) = self.nv.get_or_insert_with(Nvml::load) {
                    let (mut u, mut t) = ([0u32; 2], 0u32);
                    let (a, b) = ((n.util)(n.dev, &mut u) == 0, (n.temp)(n.dev, 0, &mut t) == 0);
                    self.gpu_raw = (a && b).then_some((u[0] as f32 / 100.0, t as f32));
                    if a {
                        o[2] = u[0] as f32 / 100.0;
                    }
                    if b {
                        o[3] = ((t as f32 - 30.0) / 60.0).clamp(0.0, 1.0);
                    }
                }
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sinus_dans_la_bonne_bande() {
        for (hz, lo, hi) in [(80.0, 0, 7), (900.0, 13, 20), (8000.0, 26, 32)] {
            let mut a = Analyzer::new(48000.0);
            let mut o = AudioData::default();
            for i in 0..FFT {
                a.push((i as f32 * hz * std::f32::consts::TAU / 48000.0).sin() * 0.3);
            }
            for _ in 0..20 {
                a.analyze(0.02, &mut o);
            }
            let (b, _) = o.bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
            assert!((lo..hi).contains(&b), "{hz} Hz -> bande {b}");
            assert!(o.vol > 0.9);
        }
    }
    #[test]
    fn silence_reste_a_zero() {
        let mut a = Analyzer::new(44100.0);
        let mut o = AudioData::default();
        a.analyze(0.02, &mut o);
        assert_eq!(o.vol, 0.0);
        assert!(o.bands.iter().all(|b| *b == 0.0));
    }
    #[test]
    fn reduction_ecran() {
        let (w, h, pitch) = (60, 33, 256);
        let px: Vec<u8> = (0..pitch * h).map(|i| [10, 20, 255, 0][i % 4]).collect();
        let mut o = vec![[0.0; 3]; SW * SH];
        downsample(&px, pitch, w, h, &mut o);
        assert!(o.iter().all(|c| (c[0] - 1.0).abs() < 1e-4 && (c[2] - 10.0 / 255.0).abs() < 1e-4));
    }
}
