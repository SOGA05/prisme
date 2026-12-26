//! Écran TRYX PANORAMA (391A:1011) : il garde ses vidéos en mémoire et se pilote par messages.
//!
//! Porté de TRYX Control (MIT, © 2026 SOGA05), dont les numéros de champs viennent de
//! DXVSI/Tryx-Linux-GUI (MIT). Volontairement absents : micrologiciel, suppression de fichiers.
//! La configuration est toujours lue, modifiée, écrite puis relue ; un média n'en remplace jamais un autre.
use super::{Info, Live, State, Stored};
use std::collections::VecDeque;
use std::io::Read;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- Messages

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Int(u64),
    Bytes(Vec<u8>),
    /// Champ de taille fixe (4 ou 8 octets), gardé tel quel.
    Fixed(Vec<u8>),
}
/// Message protobuf générique : les champs inconnus sont conservés à l'identique.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Msg(pub Vec<(u32, V)>);

fn varint(b: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        b.push(v as u8 | 0x80);
        v >>= 7;
    }
    b.push(v as u8);
}
fn take_varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for k in 0..10 {
        let c = *b.get(*i)?;
        *i += 1;
        v |= ((c & 0x7f) as u64) << (7 * k);
        if c < 0x80 {
            return Some(v);
        }
    }
    None
}
impl Msg {
    pub fn parse(b: &[u8]) -> Option<Msg> {
        let (mut m, mut i) = (Msg::default(), 0);
        while i < b.len() {
            let tag = take_varint(b, &mut i)?;
            let n = match tag & 7 {
                0 => {
                    m.0.push(((tag >> 3) as u32, V::Int(take_varint(b, &mut i)?)));
                    continue;
                }
                1 => 8,
                2 => take_varint(b, &mut i)? as usize,
                5 => 4,
                _ => return None,
            };
            let v = b.get(i..i.checked_add(n)?)?.to_vec();
            i += n;
            m.0.push(((tag >> 3) as u32, if tag & 7 == 2 { V::Bytes(v) } else { V::Fixed(v) }));
        }
        Some(m)
    }
    pub fn bytes(&self) -> Vec<u8> {
        let mut b = vec![];
        for (f, v) in &self.0 {
            let tag = (*f as u64) << 3;
            match v {
                V::Int(n) => {
                    varint(&mut b, tag);
                    varint(&mut b, *n);
                }
                V::Bytes(d) => {
                    varint(&mut b, tag | 2);
                    varint(&mut b, d.len() as u64);
                    b.extend_from_slice(d);
                }
                V::Fixed(d) => {
                    varint(&mut b, tag | if d.len() == 8 { 1 } else { 5 });
                    b.extend_from_slice(d);
                }
            }
        }
        b
    }
    fn get(&self, f: u32) -> Option<&V> {
        self.0.iter().rev().find(|x| x.0 == f).map(|x| &x.1)
    }
    pub fn int(&self, f: u32) -> u64 {
        if let Some(V::Int(v)) = self.get(f) { *v } else { 0 }
    }
    pub fn str(&self, f: u32) -> String {
        if let Some(V::Bytes(v)) = self.get(f) { String::from_utf8_lossy(v).into_owned() } else { String::new() }
    }
    pub fn msg(&self, f: u32) -> Option<Msg> {
        if let Some(V::Bytes(v)) = self.get(f) { Msg::parse(v) } else { None }
    }
    fn all(&self, f: u32) -> impl Iterator<Item = Msg> + '_ {
        self.0.iter().filter(move |x| x.0 == f).filter_map(|x| if let V::Bytes(b) = &x.1 { Msg::parse(b) } else { None })
    }
    /// Remplace un champ simple, à sa place. Une valeur nulle ne s'écrit pas, comme le veut proto3.
    pub fn set(&mut self, f: u32, v: V) {
        let zero = matches!(&v, V::Int(0)) || matches!(&v, V::Bytes(b) if b.is_empty());
        let at = self.0.iter().position(|x| x.0 == f);
        self.0.retain(|x| x.0 != f);
        if !zero || matches!(v, V::Bytes(_)) {
            let at = at.unwrap_or_else(|| self.0.iter().position(|x| x.0 > f).unwrap_or(self.0.len()));
            self.0.insert(at, (f, v));
        }
    }
    fn i(mut self, f: u32, v: u64) -> Msg {
        if v != 0 {
            self.0.push((f, V::Int(v)));
        }
        self
    }
    fn s(mut self, f: u32, v: &str) -> Msg {
        if !v.is_empty() {
            self.0.push((f, V::Bytes(v.into())));
        }
        self
    }
    fn m(mut self, f: u32, v: Msg) -> Msg {
        self.0.push((f, V::Bytes(v.bytes())));
        self
    }
}
fn new() -> Msg {
    Msg::default()
}

const MAX_PAYLOAD: usize = 1024 * 1024;
pub fn frame(m: &Msg) -> Vec<u8> {
    let p = m.bytes();
    let mut f = b"TRYX".to_vec();
    f.extend_from_slice(&(p.len() as u32).to_le_bytes());
    f.extend_from_slice(&p);
    f
}
/// Reconstitue les messages coupés ou collés par l'USB.
#[derive(Default)]
struct Decoder(Vec<u8>);
impl Decoder {
    fn push(&mut self, b: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        self.0.extend_from_slice(b);
        let mut out = vec![];
        loop {
            let n = self.0.len().min(4);
            if self.0[..n] != b"TRYX"[..n] {
                return Err("réponse hors protocole".into());
            }
            if self.0.len() < 8 {
                return Ok(out);
            }
            let size = u32::from_le_bytes(self.0[4..8].try_into().unwrap()) as usize;
            if size > MAX_PAYLOAD {
                return Err("réponse trop longue".into());
            }
            if self.0.len() < 8 + size {
                return Ok(out);
            }
            out.push(self.0[8..8 + size].to_vec());
            self.0.drain(..8 + size);
        }
    }
}

// ---------------------------------------------------------------- Infos affichées

pub struct Metric {
    group: u32,
    pub title: &'static str,
    ids: [u32; 3],
}
pub fn metric(i: Info) -> Metric {
    let (group, title, first) = match i {
        Info::Cpu => (102, "CPU Usage", 107),
        Info::GpuTemp => (104, "GPU TEMP", 113),
        Info::Gpu => (106, "GPU Usage", 119),
        Info::Ram => (109, "Memory Usage", 128),
        _ => (110, "", 131),
    };
    Metric { group, title, ids: [first, first + 1, first + 2] }
}
/// Hauteur du haut d'un groupe, sur 1080 lignes.
pub fn row(i: usize, n: usize) -> u32 {
    let y = if n == 1 { 540 } else { 1080 / (n as u32 + 1) * (i as u32 + 1) + i as u32 * 10 };
    y - 100
}
fn values(i: Info, l: &Live) -> (String, &'static str) {
    let pct = |v: Option<f32>| (v.map_or("--".into(), |v| format!("{:.0}", v * 100.0)), "%");
    match i {
        Info::Cpu => pct(Some(l.cpu)),
        Info::Ram => pct(Some(l.ram)),
        Info::Gpu => pct(l.gpu),
        Info::GpuTemp => (l.temp.map_or("--".into(), |t| format!("{t:.0}")), "°C"),
        _ => (l.time.clone(), ""),
    }
}
pub fn overlay(infos: &[Info], color: [u8; 3], live: &Live) -> Msg {
    let zig = |v: i64| ((v << 1) ^ (v >> 63)) as u64;
    let rgb = u32::from_be_bytes([0, color[0], color[1], color[2]]) as u64;
    let label = |id: u32, line: u64, gap: i64, size: u64, text: &str| new().i(1, id as u64).i(2, line).i(4, zig(gap)).s(8, "roboto-regular").i(9, size).i(10, rgb).s(11, text);
    let mut all = new();
    for (k, i) in infos.iter().enumerate() {
        let (m, (value, unit)) = (metric(*i), values(*i, live));
        let title = if *i == Info::Time { live.date.as_str() } else { m.title };
        let mut g = new().i(1, m.group as u64).i(2, 60).i(3, row(k, infos.len()) as u64).i(4, 2120).i(5, 160).i(6, 1).i(7, zig(-10))
            .m(8, label(m.ids[0], 1, 13, 30, title)).m(8, label(m.ids[1], 0, 0, 160, &value));
        if !unit.is_empty() {
            g = g.m(8, label(m.ids[2], 0, 0, 36, unit));
        }
        all = all.m(1, g);
    }
    all
}
fn metrics(infos: &[Info], live: &Live) -> Msg {
    let mut all = new();
    for i in infos {
        let (m, (value, unit)) = (metric(*i), values(*i, live));
        let mut put = |label: u32, text: &str| {
            let g = std::mem::take(&mut all);
            all = g.m(1, new().i(1, m.group as u64).m(2, new().i(1, label as u64).s(2, text)));
        };
        if *i == Info::Time {
            put(m.ids[0], &live.date);
        }
        put(m.ids[1], &value);
        if unit == "°C" {
            put(m.ids[2], unit);
        }
    }
    all
}

// ---------------------------------------------------------------- Dialogue

pub trait Transport: Send {
    fn write(&mut self, b: &[u8], timeout: Duration) -> Result<(), String>;
    /// Prochain morceau reçu, ou rien avant la fin du délai.
    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}

/// Refus poli de l'écran : la liaison reste bonne.
pub const REFUSED: &str = "L'écran a refusé cette demande.";

pub struct Device<T: Transport> {
    t: T,
    dec: Decoder,
    queue: VecDeque<Msg>,
    track: u64,
    pub firmware: String,
}
const HEADER: u32 = 1;
const ERROR: u32 = 2;
const PONG: u32 = 10;
const EVENT: u32 = 987;

impl<T: Transport> Device<T> {
    /// Les trois mêmes questions, en lecture seule, que TRYX Control à chaque connexion.
    pub fn connect(t: T) -> Result<Device<T>, String> {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let mut d = Device { t, dec: Decoder::default(), queue: VecDeque::new(), track: seed | 1, firmware: String::new() };
        let na = || new().s(1, "NA");
        d.firmware = d.ask(100, na(), 500, 0)?.str(3);
        d.ask(102, na(), 502, 0)?;
        d.ask(101, new().i(1, 1), 501, 0)?;
        Ok(d)
    }
    fn next_track(&mut self) -> u64 {
        self.track = self.track.wrapping_add(1).max(1);
        self.track
    }
    fn next(&mut self, until: Instant) -> Result<Option<Msg>, String> {
        loop {
            if let Some(m) = self.queue.pop_front() {
                return Ok(Some(m));
            }
            let Some(b) = self.t.read(until.saturating_duration_since(Instant::now()))? else { return Ok(None) };
            for p in self.dec.push(&b)? {
                self.queue.push_back(Msg::parse(&p).ok_or("réponse illisible")?);
            }
        }
    }
    fn ask(&mut self, body: u32, m: Msg, expect: u32, track: u64) -> Result<Msg, String> {
        self.exchange(body, m, expect, track, Duration::from_secs(2), Duration::from_secs(3))
    }
    fn query(&mut self, body: u32, m: Msg, expect: u32) -> Result<Msg, String> {
        let t = self.next_track();
        self.ask(body, m, expect, t)
    }
    fn exchange(&mut self, body: u32, m: Msg, expect: u32, track: u64, write: Duration, wait: Duration) -> Result<Msg, String> {
        self.t.write(&frame(&new().m(HEADER, new().i(1, 1).i(2, track)).m(body, m)), write)?;
        let until = Instant::now() + wait;
        for _ in 0..32 {
            let r = self.next(until)?.ok_or("l'écran ne répond pas")?;
            let ours = r.msg(HEADER).is_some_and(|h| h.int(1) == 1 && h.int(2) == track);
            if ours {
                failure(&r)?;
                if let Some(b) = r.msg(expect) {
                    return Ok(b);
                }
                if let Some(x) = r.0.iter().map(|x| x.0).find(|f| ![HEADER, ERROR, PONG, EVENT].contains(f)) {
                    return Err(format!("réponse inattendue ({x})"));
                }
            }
        }
        Err("trop de messages sans rapport".into())
    }
    /// Lit les réponses facultatives pendant un court instant ; un refus est une erreur.
    fn drain(&mut self, wait: Duration, track: Option<u64>) -> Result<(), String> {
        let until = Instant::now() + wait;
        while let Some(r) = self.next(until)? {
            let id = r.msg(HEADER).map_or(0, |h| h.int(2));
            if track.is_none_or(|t| t == id) {
                failure(&r)?;
            }
            if track == Some(id) {
                break;
            }
        }
        Ok(())
    }
    pub fn ping(&mut self) -> Result<(), String> {
        self.t.write(&frame(&new().m(HEADER, new()).m(PONG, new().s(1, "hello?"))), Duration::from_secs(2))?;
        self.drain(Duration::from_millis(250), None)
    }
    pub fn catalog(&mut self) -> Result<Vec<Stored>, String> {
        let c = self.query(103, new().s(1, "NA"), 503)?;
        let read = |f: u32| c.all(f).map(move |e| Stored { name: media_name(&e.str(1), &e.str(2)), size: e.int(3) as u32, preset: f == 2 }).collect::<Vec<_>>();
        Ok(read(1).into_iter().chain(read(2)).collect())
    }
    pub fn config(&mut self) -> Result<Msg, String> {
        self.query(104, new().s(1, "NA"), 504)
    }
    /// Lit, modifie, écrit puis relit. N'écrit rien si la configuration convient déjà.
    pub fn apply(&mut self, want: &Want) -> Result<Msg, String> {
        let now = self.config()?;
        let (Some(mut work), Some(mut show)) = (now.msg(3), now.msg(5)) else { return Err("La configuration de l'écran est incomplète : rien n'a été écrit.".into()) };
        if want.met(&work, &show) {
            return Ok(now);
        }
        if let Some(f) = &want.media {
            if !safe_name(f) {
                return Err("Ce nom de média n'est pas valable.".into());
            }
            // un seul média en boucle : la rotation entre plusieurs médias fige l'écran (micrologiciel 2.0.6)
            work.set(1, V::Int(0));
            work.set(2, V::Int(0));
            work.set(3, V::Bytes(f.clone().into()));
        }
        if let Some(l) = want.light {
            show.set(2, V::Int(l.min(100) as u64));
        }
        if let Some(p) = want.power {
            show.set(1, V::Int(p as u64));
        }
        if show.int(2) > 100 || (work.int(1) == 0 && !safe_name(&work.str(3))) {
            return Err("Ce réglage n'est pas valable : rien n'a été écrit.".into());
        }
        let mut next = now.clone();
        next.set(3, V::Bytes(work.bytes()));
        next.set(5, V::Bytes(show.bytes()));
        self.query(200, next, 600)?;
        self.set_overlay(new())?;
        let back = self.config()?;
        match (back.msg(3), back.msg(5)) {
            (Some(w), Some(s)) if want.met(&w, &s) => Ok(back),
            _ => Err("L'écran n'a pas retenu ce réglage.".into()),
        }
    }
    /// Range un nouveau fichier H.264 sur l'écran, par morceaux de 256 Ko tous confirmés.
    pub fn send(&mut self, name: &str, file: &mut dyn Read, size: u64, progress: &mut dyn FnMut(f32)) -> Result<(), String> {
        if !new_name_ok(name) || size == 0 || size > super::media::MAX_CONVERTED {
            return Err("fichier refusé avant envoi".into());
        }
        if self.catalog()?.iter().any(|m| m.name == name) {
            return Err("ce nom existe déjà sur l'écran".into());
        }
        let track = self.next_track();
        let step = |d: &mut Self, body: u32, m: Msg, expect: u32| {
            let s = d.exchange(body, m, expect, track, Duration::from_secs(15), Duration::from_secs(30))?;
            match s.int(1) {
                0 => Ok(()),
                1 => Err("La mémoire de l'écran est pleine.".to_string()),
                c => Err(format!("envoi refusé par l'écran ({c})")),
            }
        };
        step(self, 400, new().s(1, name).i(2, size), 800)?;
        let (mut sent, mut last) = (0u64, Instant::now());
        while sent < size {
            let mut b = vec![0; (size - sent).min(0x40000) as usize];
            file.read_exact(&mut b).map_err(|e| e.to_string())?;
            sent += b.len() as u64;
            step(self, 401, Msg(vec![(1, V::Bytes(b))]), 801)?;
            progress(sent as f32 / size as f32);
            if last.elapsed() > Duration::from_secs(2) {
                self.ping()?;
                last = Instant::now();
            }
        }
        step(self, 402, new().s(1, "media"), 802)?;
        for _ in 0..10 {
            if self.catalog()?.iter().any(|m| m.name == name) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err("l'écran a reçu le fichier mais ne le liste pas".into())
    }
    /// Affiche des infos par-dessus le média ; un message vide les retire.
    pub fn set_overlay(&mut self, layout: Msg) -> Result<(), String> {
        let t = self.next_track();
        self.t.write(&frame(&new().m(HEADER, new().i(1, 1).i(2, t)).m(201, layout)), Duration::from_secs(2))?;
        self.drain(Duration::from_millis(250), Some(t))
    }
    /// L'écran retire les infos si on ne les confirme pas régulièrement.
    pub fn renew_overlay(&mut self, layout: Msg) -> Result<(), String> {
        self.t.write(&frame(&new().m(HEADER, new()).m(201, layout)), Duration::from_secs(2))?;
        self.drain(Duration::from_millis(250), None)
    }
    pub fn send_metrics(&mut self, infos: &[Info], live: &Live) -> Result<(), String> {
        self.t.write(&frame(&new().m(300, metrics(infos, live))), Duration::from_secs(2))?;
        self.drain(Duration::ZERO, None)
    }
    /// Après un refus, oublie les réponses encore en route.
    pub fn flush(&mut self) -> Result<(), String> {
        let until = Instant::now() + Duration::from_millis(1200);
        while self.next(until)?.is_some() {}
        Ok(())
    }
}
fn failure(r: &Msg) -> Result<(), String> {
    match r.msg(ERROR) {
        Some(e) if e.int(1) != 0 => Err(REFUSED.to_string()),
        _ => Ok(()),
    }
}

/// Réglages voulus ; ce qui est absent reste comme sur l'écran.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    pub media: Option<String>,
    pub light: Option<u32>,
    pub power: Option<bool>,
}
impl Want {
    fn met(&self, work: &Msg, show: &Msg) -> bool {
        self.media.as_ref().is_none_or(|m| work.int(1) == 0 && work.str(3) == *m)
            && self.light.is_none_or(|l| show.int(2) == l as u64)
            && self.power.is_none_or(|p| (show.int(1) != 0) == p)
    }
}
pub fn describe(c: &Msg, s: &mut State) {
    s.playing = c.msg(3).filter(|w| w.int(1) == 0).map(|w| w.str(3)).unwrap_or_default();
    if let Some(d) = c.msg(5) {
        (s.light, s.power) = (Some(d.int(2) as u32), Some(d.int(1) != 0));
    }
}

fn media_name(path: &str, ext: &str) -> String {
    let n = path.trim().rsplit(['/', '\\']).next().unwrap_or("");
    let e = ext.trim();
    if e.is_empty() || n.to_lowercase().ends_with(&e.to_lowercase()) { n.into() } else { format!("{n}.{}", e.trim_start_matches('.')) }
}
pub fn safe_name(n: &str) -> bool {
    !n.trim().is_empty() && n.len() <= 255 && !n.contains("..") && n.chars().all(|c| c >= ' ' && !"\\/:*?\"<>|".contains(c))
}
/// Même nommage que le logiciel d'origine : « 2026-12-26_18-30-00-123.mp4.h264_2240x1080 ».
pub fn new_name(kind: super::media::Kind) -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let e = match kind {
        super::media::Kind::Picture => "png",
        super::media::Kind::Gif => "gif",
        super::media::Kind::Video => "mp4",
    };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}.{e}.h264_2240x1080", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}
fn new_name_ok(n: &str) -> bool {
    let Some((date, rest)) = n.split_at_checked(23) else { return false };
    let digits = date.bytes().zip(*b"0000-00-00_00-00-00-000").all(|(a, m)| if m == b'0' { a.is_ascii_digit() } else { a == m });
    digits && ["png", "gif", "mp4"].iter().any(|e| rest == format!(".{e}.h264_2240x1080"))
}

// ---------------------------------------------------------------- Partage avec les autres logiciels

/// Logiciels qui parlent au même écran, dont les outils de mise à jour à ne jamais déranger.
const RIVALS: &[(&str, &str)] = &[
    ("tryxcontrol.exe", "TRYX Control"), ("kanali.exe", "KANALI"), ("tryxmiddleware.exe", "KANALI"), ("udb.exe", "KANALI"), ("screen.exe", "KANALI"),
    ("usb_dl.exe", "la mise à jour de l'écran"), ("fwupdate.exe", "la mise à jour de l'écran"),
    ("rkdeveloptool.exe", "la mise à jour de l'écran"), ("upgrade_tool.exe", "la mise à jour de l'écran"),
];
/// Logiciel en cours d'exécution qui occupe déjà l'écran.
pub fn rival() -> Option<&'static str> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut more, mut found) = (Process32FirstW(h, &mut e).is_ok(), None);
        while more && found.is_none() {
            let n = String::from_utf16_lossy(&e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase();
            found = RIVALS.iter().find(|r| r.0 == n).map(|r| r.1);
            more = Process32NextW(h, &mut e).is_ok();
        }
        let _ = CloseHandle(h);
        found
    }
}

pub mod usb {
    //! Transport par le pilote d'imprimante de Windows (usbprint.sys), sans rien changer au système.
    use super::Transport;
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
    use std::sync::Arc;
    use std::time::Duration;
    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::IO::*;

    const USBPRINT: GUID = GUID::from_u128(0x28d78fad_5a12_11d1_ae5b_0000f803a8c2);

    fn path() -> Option<String> {
        unsafe {
            let set = SetupDiGetClassDevsW(Some(&USBPRINT), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
            let mut out = None;
            for i in 0.. {
                let mut d = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
                if SetupDiEnumDeviceInterfaces(set, None, &USBPRINT, i, &mut d).is_err() {
                    break;
                }
                let mut need = 0;
                let _ = SetupDiGetDeviceInterfaceDetailW(set, &d, None, 0, Some(&mut need), None);
                let mut buf = vec![0u32; (need as usize).div_ceil(4) + 1];
                let det = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*det).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if need > 0 && SetupDiGetDeviceInterfaceDetailW(set, &d, Some(det), need, None, None).is_ok() {
                    let p = PCWSTR(std::ptr::addr_of!((*det).DevicePath) as *const u16).to_string().unwrap_or_default();
                    if p.to_lowercase().contains("vid_391a&pid_1011") {
                        out = Some(p);
                        break;
                    }
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
            out
        }
    }

    struct Handle(HANDLE);
    unsafe impl Send for Handle {}
    unsafe impl Sync for Handle {}
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    fn event() -> Result<Handle, String> {
        unsafe { CreateEventW(None, true, false, None) }.map(Handle).map_err(|e| e.to_string())
    }

    /// Une opération en cours : sa mémoire n'est rendue que si Windows confirme qu'il ne l'utilise plus.
    struct Op {
        o: OVERLAPPED,
        b: Vec<u8>,
    }
    /// Attend la fin de l'opération ; annule au bout du délai ou quand `stop` se déclenche.
    fn finish(h: HANDLE, ev: HANDLE, mut op: Box<Op>, stop: Option<HANDLE>, ms: u32) -> Result<(Vec<u8>, usize), String> {
        unsafe {
            let hs = [ev, stop.unwrap_or(ev)];
            let r = WaitForMultipleObjects(&hs[..if stop.is_some() { 2 } else { 1 }], false, ms);
            let done = r == WAIT_OBJECT_0;
            if !done {
                let _ = CancelIoEx(h, Some(&op.o));
                if WaitForSingleObject(ev, 2000) != WAIT_OBJECT_0 {
                    Box::leak(op);
                    return Err("l'écran ne libère pas l'échange en cours".into());
                }
            }
            let mut n = 0;
            let res = GetOverlappedResult(h, &op.o, &mut n, false);
            if !done {
                return Err(if r == WAIT_TIMEOUT { "l'écran ne répond plus" } else { "arrêt" }.into());
            }
            res.map_err(|_| "l'écran s'est déconnecté".to_string())?;
            Ok((std::mem::take(&mut op.b), n as usize))
        }
    }

    pub struct UsbPrint {
        h: Arc<Handle>,
        ev: Handle,
        stop: Arc<Handle>,
        rx: Receiver<Result<Vec<u8>, String>>,
        reader: Option<std::thread::JoinHandle<()>>,
    }
    impl UsbPrint {
        pub fn open() -> Result<UsbPrint, String> {
            let p = path().ok_or("écran débranché")?;
            // aucun partage : deux programmes ne peuvent pas parler en même temps à l'écran
            let h = unsafe { CreateFileW(&HSTRING::from(p), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None) }
                .map_err(|_| "Un autre logiciel utilise cet écran. Ferme-le pour laisser la place à Prisme.")?;
            let (h, stop) = (Arc::new(Handle(h)), Arc::new(event()?));
            let (tx, rx) = channel();
            let (armed, ready) = channel();
            let (rh, rs) = (h.clone(), stop.clone());
            // une lecture reste toujours en attente : sans elle, l'écran se déconnecte
            let reader = std::thread::spawn(move || {
                let Ok(ev) = event() else { return };
                let mut idle = 0u64;
                loop {
                    let mut op = Box::new(Op { o: OVERLAPPED { hEvent: ev.0, ..Default::default() }, b: vec![0; 64 * 1024] });
                    let r = unsafe {
                        let _ = ResetEvent(ev.0);
                        let (o, b) = (&mut op.o as *mut OVERLAPPED, std::slice::from_raw_parts_mut(op.b.as_mut_ptr(), op.b.len()));
                        ReadFile(rh.0, Some(b), None, Some(o))
                    };
                    if r.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
                        let _ = tx.send(Err("l'écran s'est déconnecté".into()));
                        return;
                    }
                    let _ = armed.send(());
                    match finish(rh.0, ev.0, op, Some(rs.0), INFINITE) {
                        Ok((_, 0)) => {
                            idle = (idle * 2).clamp(20, 200);
                            if unsafe { WaitForSingleObject(rs.0, idle as u32) } == WAIT_OBJECT_0 {
                                return;
                            }
                        }
                        Ok((b, n)) => {
                            idle = 0;
                            if tx.send(Ok(b[..n].to_vec())).is_err() {
                                return;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            return;
                        }
                    }
                }
            });
            let u = UsbPrint { h, ev: event()?, stop, rx, reader: Some(reader) };
            ready.recv_timeout(Duration::from_secs(1)).map_err(|_| "l'écran n'accepte pas la lecture")?;
            Ok(u)
        }
    }
    impl Transport for UsbPrint {
        fn write(&mut self, b: &[u8], timeout: Duration) -> Result<(), String> {
            let mut op = Box::new(Op { o: OVERLAPPED { hEvent: self.ev.0, ..Default::default() }, b: b.to_vec() });
            unsafe {
                let _ = ResetEvent(self.ev.0);
                let (o, d) = (&mut op.o as *mut OVERLAPPED, std::slice::from_raw_parts(op.b.as_ptr(), op.b.len()));
                if WriteFile(self.h.0, Some(d), None, Some(o)).is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
                    return Err("l'écran s'est déconnecté".into());
                }
            }
            let (_, n) = finish(self.h.0, self.ev.0, op, None, timeout.as_millis() as u32)?;
            if n == b.len() { Ok(()) } else { Err("envoi incomplet".into()) }
        }
        fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
            match self.rx.recv_timeout(timeout) {
                Ok(r) => r.map(Some),
                Err(RecvTimeoutError::Timeout) => Ok(None),
                Err(RecvTimeoutError::Disconnected) => Err("l'écran s'est déconnecté".into()),
            }
        }
    }
    impl Drop for UsbPrint {
        fn drop(&mut self) {
            unsafe {
                let _ = SetEvent(self.stop.0);
            }
            if let Some(r) = self.reader.take() {
                let _ = r.join();
            }
        }
    }

    /// Verrou commun avec TRYX Control ; à prendre et à rendre sur le même fil.
    pub struct Owner(HANDLE);
    impl Owner {
        pub fn take() -> Option<Owner> {
            unsafe {
                let h = CreateMutexW(None, false, windows::core::w!("Global\\TryxControl.UsbDeviceOwner")).ok()?;
                let r = WaitForSingleObject(h, 0);
                if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                    return Some(Owner(h));
                }
                let _ = CloseHandle(h);
                None
            }
        }
    }
    impl Drop for Owner {
        fn drop(&mut self) {
            unsafe {
                let _ = ReleaseMutex(self.0);
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }
    /// Configuration relevée sur un vrai écran.
    const CONFIG: &str = "0A 2C 0A 2A 2F 75 73 65 72 64 61 74 61 2F 64 65 66 61 75 6C 74 2F 73 74 61 72 74 2E 6D 70 34 2E 68 32 36 34 5F 32 32 34 30 78 31 30 38 30
        12 34 08 01 12 30 2F 75 73 65 72 64 61 74 61 2F 64 65 66 61 75 6C 74 2F 73 63 72 65 65 6E 73 61 76 65 72 2E 6D 70 34 2E 68 32 36 34 5F 32 32 34 30 78 31 30 38 30
        1A 2C 1A 2A 32 30 32 36 2D 31 32 2D 32 35 5F 32 33 2D 30 31 2D 32 30 2D 30 34 38 2E 70 6E 67 2E 68 32 36 34 5F 32 32 34 30 78 31 30 38 30
        22 20 12 1C 66 69 6C 74 65 72 5F 30 31 2E 6D 70 34 2E 68 32 36 34 5F 32 32 34 30 78 31 30 38 30 18 50 2A 04 08 01 10 64";
    pub const PLAYING: &str = "2026-12-25_23-01-20-048.png.h264_2240x1080";

    /// Un écran simulé, au même protocole.
    #[derive(Default)]
    pub struct Fake {
        pub config: Vec<u8>,
        pub files: Vec<(String, u32)>,
        pub incoming: Option<(String, usize, Vec<u8>)>,
        /// Numéros des demandes reçues, dans l'ordre.
        pub log: Vec<u32>,
        pub refuse: Option<u32>,
        pub full: bool,
        pub out: VecDeque<Vec<u8>>,
        /// Coupe la liaison à la réception de cette demande.
        pub cut: Option<u32>,
    }
    #[derive(Clone)]
    pub struct Wire(pub Arc<Mutex<Fake>>);
    impl Transport for Wire {
        fn write(&mut self, b: &[u8], _: Duration) -> Result<(), String> {
            let mut f = self.0.lock().unwrap();
            assert_eq!(&b[..4], b"TRYX");
            assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
            let r = Msg::parse(&b[8..]).unwrap();
            let (body, V::Bytes(raw)) = r.0.last().unwrap().clone() else { panic!() };
            let m = Msg::parse(&raw).unwrap();
            f.log.push(body);
            if f.cut == Some(body) {
                return Err("l'écran s'est déconnecté".into());
            }
            let head = r.msg(HEADER).unwrap_or_default();
            let ok = |f: u32, m: Msg| Some((f, m));
            let answer = match body {
                10 => ok(PONG, new().s(1, "Hey!")),
                100 => ok(500, new().s(3, "v2.0.6")),
                101 => ok(501, new().s(1, "ok")),
                102 => ok(502, new().s(1, "PANO")),
                103 => {
                    let mut c = new();
                    for (n, s) in &f.files {
                        c = c.m(1, new().s(1, &format!("/userdata/user/{n}")).s(2, ".h264_2240x1080").i(3, *s as u64));
                    }
                    ok(503, c)
                }
                104 => ok(504, Msg::parse(&f.config).unwrap()),
                200 => {
                    f.config = raw.clone();
                    ok(600, new())
                }
                400 => {
                    f.incoming = Some((m.str(1), m.int(2) as usize, vec![]));
                    ok(800, new().i(1, f.full as u64))
                }
                401 => {
                    let V::Bytes(d) = m.get(1).unwrap() else { panic!() };
                    f.incoming.as_mut().unwrap().2.extend_from_slice(d);
                    ok(801, new())
                }
                402 => {
                    let (n, size, d) = f.incoming.take().unwrap();
                    assert_eq!(size, d.len());
                    f.files.push((n, size as u32));
                    ok(802, new())
                }
                201 | 300 => None,
                x => panic!("demande interdite {x}"),
            };
            if f.refuse == Some(body) {
                f.out.push_back(frame(&new().m(HEADER, head).m(ERROR, new().i(1, 1).s(2, "non"))));
            } else if let Some((id, m)) = answer {
                // une notification s'intercale, et la réponse arrive en deux morceaux
                f.out.push_back(frame(&new().m(HEADER, new().i(1, 1)).m(EVENT, new().i(1, 1))));
                let r = frame(&new().m(HEADER, head).m(ERROR, new()).m(id, m));
                let (a, b) = r.split_at(5);
                f.out.push_back(a.to_vec());
                f.out.push_back(b.to_vec());
            }
            Ok(())
        }
        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.0.lock().unwrap().out.pop_front())
        }
    }
    pub fn fake() -> (Device<Wire>, Arc<Mutex<Fake>>) {
        let f = Arc::new(Mutex::new(Fake { config: hex(CONFIG), files: vec![(PLAYING.into(), 1000)], ..Default::default() }));
        (Device::connect(Wire(f.clone())).unwrap(), f)
    }

    #[test]
    fn trames_identiques_a_tryx_control() {
        // demandes relevées entre TRYX Control et un vrai écran
        let ask = |track: u64, body: u32, m: Msg| frame(&new().m(HEADER, new().i(1, 1).i(2, track)).m(body, m));
        assert_eq!(ask(0, 100, new().s(1, "NA")), hex("54 52 59 58 0B 00 00 00 0A 02 08 01 A2 06 04 0A 02 4E 41"));
        assert_eq!(ask(0, 101, new().i(1, 1)), hex("54 52 59 58 09 00 00 00 0A 02 08 01 AA 06 02 08 01"));
        assert_eq!(ask(8432235254090833787, 104, new().s(1, "NA")), hex("54 52 59 58 15 00 00 00 0A 0C 08 01 10 FB BE F0 B4 9A A9 D4 82 75 C2 06 04 0A 02 4E 41"));
        assert_eq!(ask(7819591997317065179, 201, new()), hex("54 52 59 58 11 00 00 00 0A 0C 08 01 10 DB D3 C8 C4 DD AF B1 C2 6C CA 0C 00"));
        let live = Live { cpu: 0.03, gpu: Some(0.17), ..Default::default() };
        let infos = [Info::Cpu, Info::Gpu];
        assert_eq!(ask(9040554570938501435, 201, overlay(&infos, [255; 3], &live)), hex(
            "54 52 59 58 07 01 00 00 0A 0C 08 01 10 BB 92 CB EA BB 8F A0 BB 7D CA 0C F5 01 0A 78 08 66 10 3C
             18 84 02 20 C8 10 28 A0 01 30 01 38 13 42 28 08 6B 10 01 20 1A 42 0E 72 6F 62 6F 74 6F 2D 72 65
             67 75 6C 61 72 48 1E 50 FF FF FF 07 5A 09 43 50 55 20 55 73 61 67 65 42 1D 08 6C 42 0E 72 6F 62
             6F 74 6F 2D 72 65 67 75 6C 61 72 48 A0 01 50 FF FF FF 07 5A 01 33 42 1C 08 6D 42 0E 72 6F 62 6F
             74 6F 2D 72 65 67 75 6C 61 72 48 24 50 FF FF FF 07 5A 01 25 0A 79 08 6A 10 3C 18 F6 04 20 C8 10
             28 A0 01 30 01 38 13 42 28 08 77 10 01 20 1A 42 0E 72 6F 62 6F 74 6F 2D 72 65 67 75 6C 61 72 48
             1E 50 FF FF FF 07 5A 09 47 50 55 20 55 73 61 67 65 42 1E 08 78 42 0E 72 6F 62 6F 74 6F 2D 72 65
             67 75 6C 61 72 48 A0 01 50 FF FF FF 07 5A 02 31 37 42 1C 08 79 42 0E 72 6F 62 6F 74 6F 2D 72 65
             67 75 6C 61 72 48 24 50 FF FF FF 07 5A 01 25"));
        let live = Live { cpu: 0.04, ..live };
        assert_eq!(frame(&new().m(300, metrics(&infos, &live))), hex(
            "54 52 59 58 1A 00 00 00 E2 12 17 0A 09 08 66 12 05 08 6C 12 01 34 0A 0A 08 6A 12 06 08 78 12 02 31 37"));
    }
    #[test]
    fn configuration_conservee_a_l_octet() {
        assert_eq!(Msg::parse(&hex(CONFIG)).unwrap().bytes(), hex(CONFIG));
        let (mut d, f) = fake();
        // rien de voulu, ou déjà en place : aucune écriture
        d.apply(&Want::default()).unwrap();
        d.apply(&Want { media: Some(PLAYING.into()), light: Some(100), power: Some(true) }).unwrap();
        assert!(!f.lock().unwrap().log.contains(&200));
        let mut s = State::default();
        describe(&d.apply(&Want { light: Some(40), ..Default::default() }).unwrap(), &mut s);
        assert_eq!((s.light, s.power, s.playing.as_str()), (Some(40), Some(true), PLAYING));
        // seul l'octet de luminosité a changé
        let mut want = hex(CONFIG);
        *want.last_mut().unwrap() = 40;
        assert_eq!(f.lock().unwrap().config, want);
        // éteindre retire le champ, rallumer le remet à sa place
        d.apply(&Want { power: Some(false), ..Default::default() }).unwrap();
        d.apply(&Want { power: Some(true), ..Default::default() }).unwrap();
        assert_eq!(f.lock().unwrap().config, want);
        assert!(d.apply(&Want { media: Some("../x".into()), ..Default::default() }).is_err());
        assert_eq!(f.lock().unwrap().config, want);
    }
    #[test]
    fn envoi_d_un_media() {
        let (mut d, f) = fake();
        let data: Vec<u8> = (0..600_000u32).map(|i| i as u8).collect();
        let name = new_name(super::super::media::Kind::Video);
        let mut seen = vec![];
        d.send(&name, &mut &data[..], data.len() as u64, &mut |p| seen.push(p)).unwrap();
        assert_eq!((seen.len(), seen[2]), (3, 1.0));
        assert!(d.catalog().unwrap().iter().any(|m| m.name == name && m.size == 600_000));
        // jamais d'écrasement, ni de nom inventé
        assert!(d.send(&name, &mut &data[..], 9, &mut |_| {}).is_err());
        assert!(d.send("autre.h264", &mut &data[..], 9, &mut |_| {}).is_err());
        f.lock().unwrap().full = true;
        let name = name.replace("mp4", "gif");
        assert!(d.send(&name, &mut &data[..], 9, &mut |_| {}).unwrap_err().contains("pleine"));
    }
    #[test]
    fn refus_et_reponses_abimees() {
        let (mut d, f) = fake();
        d.ping().unwrap();
        f.lock().unwrap().refuse = Some(201);
        let live = Live::default();
        assert_eq!(d.set_overlay(overlay(&[Info::Time], [1, 2, 3], &live)).unwrap_err(), REFUSED);
        d.flush().unwrap();
        d.config().unwrap();
        f.lock().unwrap().out.push_back(b"n'importe quoi".to_vec());
        assert!(d.ping().is_err());
        // aucune suite d'octets ne doit faire planter la lecture
        let mut x = 7u32;
        for n in 0..4000 {
            let b: Vec<u8> = (0..n % 60).map(|_| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 24) as u8 }).collect();
            let _ = Msg::parse(&b);
            let _ = Decoder::default().push(&b);
        }
    }
    #[test]
    fn noms() {
        assert!(new_name_ok(&new_name(super::super::media::Kind::Gif)));
        assert!(!new_name_ok("2026-12-26_18-30-00-123.exe.h264_2240x1080") && !new_name_ok("é"));
        assert_eq!(media_name("/userdata/user/a.png.h264_2240x1080", ".h264_2240x1080"), "a.png.h264_2240x1080");
        assert_eq!(media_name("/x/b", "mp4"), "b.mp4");
    }
}
