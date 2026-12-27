//! Images, GIF et vidéos. Les vidéos passent par ffmpeg s'il est installé.
use super::canvas::Canvas;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::fs::File;
use std::io::{BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp"];
pub const VIDEOS: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Gif,
    Video,
}
pub fn kind(p: &str) -> Option<Kind> {
    let e = Path::new(p).extension()?.to_str()?.to_lowercase();
    match e.as_str() {
        "gif" => Some(Kind::Gif),
        e if PICTURES.contains(&e) => Some(Kind::Picture),
        e if VIDEOS.contains(&e) => Some(Kind::Video),
        _ => None,
    }
}

pub const NO_FFMPEG: &str = "ffmpeg est introuvable. Installe-le avec « winget install ffmpeg », ou pose ffmpeg.exe à côté de Prisme.";
/// ffmpeg posé à côté de Prisme, dans le PATH, ou livré avec un logiciel d'écran déjà installé.
pub fn ffmpeg() -> Option<PathBuf> {
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let near = here.into_iter().flat_map(|d| [d.join("ffmpeg.exe"), d.join("ffmpeg").join("ffmpeg.exe")]);
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).filter(|d| d.is_absolute()).map(|d| d.join("ffmpeg.exe")).collect::<Vec<_>>()).unwrap_or_default();
    let kanali = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("KANALI/resources/Connect/ffmpeg/ffmpeg.exe"));
    near.chain(path).chain(kanali).find(|p| p.is_file())
}
fn command() -> Result<Command, String> {
    const HIDDEN: u32 = 0x0800_0000;
    const LOW_PRIORITY: u32 = 0x4000;
    let mut c = Command::new(ffmpeg().ok_or(NO_FFMPEG)?);
    c.creation_flags(HIDDEN | LOW_PRIORITY).args(["-y", "-nostdin", "-hide_banner", "-loglevel", "error"]).stdin(Stdio::null());
    Ok(c)
}
/// Cadrage ; pixels carrés et zones transparentes en noir.
fn filter(kind: Kind, w: u32, h: u32, fill: bool) -> String {
    let alpha = if kind == Kind::Video { "" } else { "format=gbrap,premultiply=inplace=1," };
    let square = "scale='if(lte(sar,0),iw,max(1,round(iw*sar)))':ih,setsar=1,";
    if fill {
        format!("{alpha}{square}scale={w}:{h}:force_original_aspect_ratio=increase:force_divisible_by=2,crop={w}:{h}")
    } else {
        format!("{alpha}{square}scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:black")
    }
}

// ---------------------------------------------------------------- Lecture image par image

/// Partage la dernière image décodée par ffmpeg ; s'arrête avec son propriétaire.
struct Video {
    child: Child,
    last: Arc<Mutex<Option<Vec<u8>>>>,
    ended: Arc<AtomicBool>,
}
impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
enum Source {
    Still,
    Gif { frames: image::Frames<'static>, count: u32, until: Instant },
    Video(Video),
}
/// Un média ouvert à la taille d'un écran.
pub struct Media {
    path: String,
    fill: bool,
    pub canvas: Canvas,
    src: Source,
}

fn reader(p: &str) -> Result<BufReader<File>, String> {
    File::open(p).map(BufReader::new).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "Ce fichier n'existe plus. Choisis-en un autre.".to_string(),
        _ => format!("Ce fichier ne s'ouvre pas : {e}"),
    })
}
const UNREADABLE: &str = "Ce fichier est illisible ou son format n'est pas pris en charge.";
fn gif(p: &str) -> Result<image::Frames<'static>, String> {
    image::codecs::gif::GifDecoder::new(reader(p)?).map(|d| d.into_frames()).map_err(|_| UNREADABLE.into())
}

impl Media {
    pub fn open(path: &str, w: u32, h: u32, fill: bool) -> Result<Media, String> {
        let mut canvas = Canvas::new(w, h);
        let src = match kind(path).ok_or(UNREADABLE)? {
            Kind::Picture => {
                let mut r = ImageReader::new(reader(path)?).with_guessed_format().map_err(|_| UNREADABLE)?;
                r.limits(image::Limits::default());
                let mut d = r.into_decoder().map_err(|_| UNREADABLE)?;
                let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
                let mut i = DynamicImage::from_decoder(d).map_err(|_| UNREADABLE)?;
                i.apply_orientation(turn);
                fit(&i.to_rgba8(), &mut canvas, fill, true);
                Source::Still
            }
            Kind::Gif => {
                let mut m = Media { path: path.into(), fill, canvas, src: Source::Gif { frames: gif(path)?, count: 0, until: Instant::now() } };
                m.advance(Instant::now())?;
                return Ok(m);
            }
            Kind::Video => {
                reader(path)?;
                let mut child = command()?
                    .args(["-re", "-stream_loop", "-1", "-i", path, "-map", "0:v:0", "-an", "-vf"])
                    .arg(filter(Kind::Video, w, h, fill) + ",fps=24").args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
                    .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("ffmpeg ne démarre pas : {e}"))?;
                let mut out = child.stdout.take().unwrap();
                let (last, ended) = (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
                let (l, e, n) = (last.clone(), ended.clone(), canvas.px.len());
                std::thread::spawn(move || {
                    let mut b = vec![0; n];
                    while out.read_exact(&mut b).is_ok() {
                        *l.lock().unwrap() = Some(b.clone());
                    }
                    e.store(true, Relaxed);
                });
                Source::Video(Video { child, last, ended })
            }
        };
        Ok(Media { path: path.into(), fill, canvas, src })
    }
    pub fn is(&self, path: &str, w: u32, h: u32, fill: bool) -> bool {
        self.path == path && self.fill == fill && (self.canvas.w, self.canvas.h) == (w, h)
    }
    pub fn moving(&self) -> bool {
        !matches!(self.src, Source::Still)
    }
    /// Passe à l'image du moment ; vrai si elle a changé.
    pub fn advance(&mut self, now: Instant) -> Result<bool, String> {
        match &mut self.src {
            Source::Still => Ok(false),
            Source::Video(v) => {
                if let Some(b) = v.last.lock().unwrap().take() {
                    self.canvas.px = b;
                    return Ok(true);
                }
                if v.ended.load(Relaxed) { Err(UNREADABLE.into()) } else { Ok(false) }
            }
            Source::Gif { frames, count, until } => {
                if now < *until {
                    return Ok(false);
                }
                let mut next = frames.next();
                if next.is_none() {
                    if *count <= 1 {
                        self.src = Source::Still;
                        return Ok(false);
                    }
                    (*frames, *count) = (gif(&self.path)?, 0);
                    next = frames.next();
                }
                let f = next.ok_or(UNREADABLE)?.map_err(|_| UNREADABLE)?;
                let ms = Duration::from(f.delay()).as_millis() as u64;
                // les navigateurs ralentissent aussi les GIF sans durée
                *until = now + Duration::from_millis(if ms < 20 { 100 } else { ms });
                *count += 1;
                fit(f.buffer(), &mut self.canvas, self.fill, false);
                Ok(true)
            }
        }
    }
}

/// Met une image à la taille du canevas ; la transparence devient noire.
fn fit(src: &RgbaImage, c: &mut Canvas, fill: bool, fine: bool) {
    let (sw, sh, w, h) = (src.width().max(1) as f32, src.height().max(1) as f32, c.w, c.h);
    let (kx, ky) = (w as f32 / sw, h as f32 / sh);
    let k = if fill { kx.max(ky) } else { kx.min(ky) };
    // ne redimensionne que la partie visible
    let (vw, vh) = ((w as f32 / k).min(sw), (h as f32 / k).min(sh));
    let crop = image::imageops::crop_imm(src, ((sw - vw) / 2.0) as u32, ((sh - vh) / 2.0) as u32, (vw.round() as u32).max(1), (vh.round() as u32).max(1)).to_image();
    let (nw, nh) = (((vw * k).round() as u32).clamp(1, w.max(1)), ((vh * k).round() as u32).clamp(1, h.max(1)));
    let r = image::imageops::resize(&crop, nw, nh, if fine { image::imageops::FilterType::CatmullRom } else { image::imageops::FilterType::Triangle });
    c.px.fill(0);
    let (ox, oy) = ((w - nw) / 2, (h - nh) / 2);
    for (y, line) in r.rows().enumerate() {
        let o = (((y as u32 + oy) * w + ox) * 3) as usize;
        for (p, d) in line.zip(c.px[o..].chunks_exact_mut(3)) {
            let a = p[3] as u32;
            (0..3).for_each(|i| d[i] = (p[i] as u32 * a / 255) as u8);
        }
    }
}

/// Les premières images d'un média, à cadence fixe, pour un écran qui les garde. Une seule si rien ne bouge.
pub fn frames(src: &str, w: u32, h: u32, fill: bool, fps: u32, max: usize, stop: &dyn Fn() -> bool) -> Result<Vec<Canvas>, String> {
    match kind(src).ok_or(UNREADABLE)? {
        Kind::Picture => Ok(vec![Media::open(src, w, h, fill)?.canvas]),
        Kind::Gif => {
            let (step, mut at, mut out) = (1000 / fps as u64, 0u64, vec![]);
            let mut n = 0;
            for f in gif(src)? {
                if stop() {
                    return Err("Conversion annulée".into());
                }
                let f = f.map_err(|_| UNREADABLE)?;
                let ms = Duration::from(f.delay()).as_millis() as u64;
                at += if ms < 20 { 100 } else { ms };
                n += 1;
                // l'image reste affichée jusqu'à la suivante
                let until = (at.div_ceil(step) as usize).min(max);
                if out.len() < until {
                    let mut c = Canvas::new(w, h);
                    fit(f.buffer(), &mut c, fill, true);
                    out.resize_with(until, || Canvas { w, h, px: c.px.clone() });
                }
                if out.len() >= max {
                    break;
                }
            }
            if out.is_empty() {
                return Err(UNREADABLE.into());
            }
            if n == 1 {
                out.truncate(1);
            }
            Ok(out)
        }
        Kind::Video => {
            reader(src)?;
            let mut p = command()?.args(["-i", src, "-map", "0:v:0", "-an", "-vf"]).arg(filter(Kind::Video, w, h, fill) + &format!(",fps={fps}"))
                .args(["-frames:v", &max.to_string(), "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
                .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("ffmpeg ne démarre pas : {e}"))?;
            let mut pipe = p.stdout.take().unwrap();
            let (mut out, mut c) = (vec![], Canvas::new(w, h));
            while !stop() && pipe.read_exact(&mut c.px).is_ok() {
                out.push(std::mem::replace(&mut c, Canvas::new(w, h)));
            }
            let _ = p.kill();
            let _ = p.wait();
            if out.is_empty() { Err(UNREADABLE.into()) } else { Ok(out) }
        }
    }
}

// ---------------------------------------------------------------- Conversion pour un écran à mémoire

pub const MAX_CONVERTED: u64 = 200 * 1024 * 1024;

/// Une image d'un média, à la taille voulue, enregistrée en JPEG.
pub fn thumbnail(src: &str, to: &Path, w: u32, h: u32, fill: bool) -> Result<(), String> {
    let c = if kind(src) == Some(Kind::Video) {
        let out = command()?.args(["-i", src, "-map", "0:v:0", "-vf", &filter(Kind::Video, w, h, fill), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .output().map_err(|e| e.to_string())?;
        if out.stdout.len() != (w * h * 3) as usize {
            return Err(UNREADABLE.into());
        }
        Canvas { w, h, px: out.stdout }
    } else {
        Media::open(src, w, h, fill)?.canvas
    };
    let _ = to.parent().map(std::fs::create_dir_all);
    image::save_buffer(to, &c.px, w, h, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())
}

/// Convertit un média en flux H.264 brut. `stop` interrompt la conversion.
pub fn convert(src: &str, to: &Path, w: u32, h: u32, fill: bool, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let k = kind(src).ok_or(UNREADABLE)?;
    reader(src)?;
    let still = k == Kind::Picture || (k == Kind::Gif && gif(src)?.take(2).count() < 2);
    let base = filter(k, w, h, fill) + ",scale=out_range=tv,setsar=1,format=yuv420p";
    let mut c = command()?;
    if k == Kind::Picture {
        c.args(["-f", "image2", "-pattern_type", "none", "-framerate", "30"]);
    }
    c.args(["-i", src, "-map", "0:v:0", "-vf"]);
    if still {
        // l'écran ne lit que des vidéos : une image fixe devient une minute de la même image
        c.arg(base + ",loop=loop=1799:size=1:start=0,setpts=N/30/TB").args(["-r", "30", "-frames:v", "1800"]);
    } else {
        c.arg(base + ",fps=30");
    }
    c.args(["-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-f", "h264", "-fs", &MAX_CONVERTED.to_string()]).arg(to);
    let mut p = c.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("ffmpeg ne démarre pas : {e}"))?;
    let ok = loop {
        match p.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if !stop() => std::thread::sleep(Duration::from_millis(60)),
            _ => {
                let _ = p.kill();
                let _ = p.wait();
                let _ = std::fs::remove_file(to);
                return Err("Conversion annulée".into());
            }
        }
    };
    let size = std::fs::metadata(to).map_or(0, |m| m.len());
    let r = match (ok, size) {
        (false, _) | (_, 0) => Err(UNREADABLE.to_string()),
        // ffmpeg s'arrête près de la limite : ne jamais envoyer une vidéo tronquée en silence
        (_, s) if s > MAX_CONVERTED - 4 * 1024 * 1024 => Err("Cette vidéo est trop longue pour l'écran (200 Mo au maximum une fois convertie).".into()),
        _ => Ok(()),
    };
    if r.is_err() {
        let _ = std::fs::remove_file(to);
    }
    r
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("prisme-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    pub fn make_gif(p: &Path, colors: &[[u8; 3]]) {
        let mut e = image::codecs::gif::GifEncoder::new(File::create(p).unwrap());
        e.set_repeat(image::codecs::gif::Repeat::Infinite).unwrap();
        for c in colors {
            let f = image::Frame::from_parts(RgbaImage::from_pixel(40, 20, image::Rgba([c[0], c[1], c[2], 255])), 0, 0, image::Delay::from_numer_denom_ms(50, 1));
            e.encode_frame(f).unwrap();
        }
    }
    #[test]
    fn cadrage() {
        let src = RgbaImage::from_fn(200, 100, |x, _| image::Rgba([if (50..150).contains(&x) { 255 } else { 0 }, 0, 0, 255]));
        let mut c = Canvas::new(50, 50);
        fit(&src, &mut c, true, true);
        // rempli : seul le centre rouge reste
        assert!(c.px.chunks(3).all(|p| p[0] > 200), "bords rognés");
        fit(&src, &mut c, false, true);
        assert_eq!((c.px[0], c.px[(25 * 50 + 25) * 3]), (0, 255), "bandes noires puis image");
        let clear = RgbaImage::from_pixel(10, 10, image::Rgba([255, 255, 255, 0]));
        fit(&clear, &mut c, true, false);
        assert!(c.px.iter().all(|v| *v == 0), "transparent = noir");
    }
    #[test]
    fn images_a_cadence_fixe() {
        let d = dir("cadence");
        let p = d.join("a.gif");
        // 50 ms par image, lues à 10 par seconde : 0, 100 et 200 ms
        make_gif(&p, &[[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255]]);
        let get = |p: &Path, max| frames(p.to_str().unwrap(), 10, 20, true, 10, max, &|| false);
        let main = |c: &Canvas| (0..3).max_by_key(|k| c.px[*k]).unwrap();
        assert_eq!(get(&p, 48).unwrap().iter().map(main).collect::<Vec<_>>(), [0, 2, 1]);
        assert_eq!(get(&p, 2).unwrap().len(), 2, "jamais plus que la limite");
        assert!(frames(p.to_str().unwrap(), 10, 20, true, 10, 48, &|| true).is_err());
        if let Some(f) = ffmpeg() {
            let v = d.join("a.mp4");
            assert!(Command::new(f).args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=blue:s=64x48:d=2:r=25"]).arg(&v).status().unwrap().success());
            let out = get(&v, 12).unwrap();
            assert!(out.len() == 12 && out.iter().all(|c| main(c) == 2 && c.px.len() == 600));
        }
        make_gif(&p, &[[0, 255, 0]]);
        assert_eq!(get(&p, 48).unwrap().len(), 1, "un GIF fixe est une image");
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn gif_en_boucle() {
        let d = dir("gif");
        let p = d.join("a.gif");
        make_gif(&p, &[[255, 0, 0], [0, 0, 255]]);
        let mut m = Media::open(p.to_str().unwrap(), 10, 10, true).unwrap();
        assert!(m.moving());
        let mut now = Instant::now();
        let mut seen = vec![m.canvas.px[0] > 200];
        for _ in 0..5 {
            now += Duration::from_millis(60);
            assert!(m.advance(now).unwrap());
            seen.push(m.canvas.px[0] > 200);
        }
        assert_eq!(seen, [true, false, true, false, true, false]);
        // un GIF d'une seule image devient fixe
        make_gif(&p, &[[0, 255, 0]]);
        let mut m = Media::open(p.to_str().unwrap(), 10, 10, true).unwrap();
        m.advance(Instant::now() + Duration::from_secs(1)).unwrap();
        assert!(!m.moving());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn fichiers_impossibles() {
        let d = dir("casse");
        let p = d.join("faux.png");
        std::fs::write(&p, b"pas une image").unwrap();
        let e = |p: &str| Media::open(p, 10, 10, true).err().unwrap();
        assert_eq!(e(p.to_str().unwrap()), UNREADABLE);
        assert!(e("C:/nulle/part.png").contains("n'existe plus"));
        assert_eq!(e("texte.txt"), UNREADABLE);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn video_et_conversion() {
        if ffmpeg().is_none() {
            eprintln!("ffmpeg absent : test sauté");
            return;
        }
        let d = dir("video");
        let (g, h) = (d.join("a.gif"), d.join("a.h264"));
        make_gif(&g, &[[255, 0, 0], [250, 0, 0], [255, 0, 0]]);
        convert(g.to_str().unwrap(), &h, 320, 180, true, &|| false).unwrap();
        // flux brut : commence par un marqueur H.264
        assert_eq!(&std::fs::read(&h).unwrap()[..4], &[0, 0, 0, 1]);
        assert!(convert(g.to_str().unwrap(), &h, 320, 180, true, &|| true).is_err() && !h.exists(), "annulation propre");
        let v = d.join("a.mp4");
        assert!(command().unwrap().args(["-f", "lavfi", "-i", "color=c=red:s=64x64:d=1:r=24", "-pix_fmt", "yuv420p"]).arg(&v).status().unwrap().success());
        let mut m = Media::open(v.to_str().unwrap(), 32, 32, true).unwrap();
        let t = Instant::now();
        while !m.advance(Instant::now()).unwrap() {
            assert!(t.elapsed() < Duration::from_secs(20), "aucune image");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(m.canvas.px[0] > 200 && m.canvas.px[1] < 40);
        drop(m);
        thumbnail(v.to_str().unwrap(), &d.join("t.jpg"), 32, 16, true).unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }
}
