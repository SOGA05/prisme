//! Écrans branchés au PC : watercooling, ventilateurs, petits écrans USB et claviers à écran.
//!
//! Tout ce qui leur parle vit dans un programme à part, `prisme-ecrans.exe`, que le moteur
//! lance seulement si un écran est activé : le moteur RGB garde son coût.
pub mod canvas;
pub mod detect;
pub mod drive;
pub mod keyboard;
pub mod media;
pub mod tryx;

use crate::model::{clamp, rainbow, Rgb, Stop};
use serde::{Deserialize, Serialize};

pub use detect::{detect, Found, Link};

choices!(Back { Color = "Couleur unie", Gradient = "Dégradé", Lights = "Mes lumières", Media = "Image, GIF ou vidéo" });
choices!(Info {
    Time = "Heure", Date = "Date", Cpu = "Processeur", Ram = "Mémoire", Gpu = "Carte graphique",
    GpuTemp = "Température GPU", Text = "Texte libre",
});
choices!(Look { Text = "Texte", Ring = "Anneau", Bar = "Barre" });

impl Info {
    /// Valeur entre 0 et 1, qu'un anneau ou une barre peut dessiner.
    pub fn is_level(self) -> bool {
        matches!(self, Info::Cpu | Info::Ram | Info::Gpu | Info::GpuTemp)
    }
    pub fn short(self) -> &'static str {
        match self {
            Info::Cpu => "CPU",
            Info::Ram => "RAM",
            Info::Gpu => "GPU",
            Info::GpuTemp => "GPU",
            _ => "",
        }
    }
}

/// Élément posé sur le fond ; position du centre et taille en fraction de l'écran.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub info: Info,
    pub look: Look,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: Rgb,
    /// Nom de la mesure affiché avec la valeur.
    pub label: bool,
    pub text: String,
}
impl Default for Widget {
    fn default() -> Self {
        Widget { info: Info::Time, look: Look::Text, x: 0.5, y: 0.5, size: 0.3, color: [255; 3], label: true, text: String::new() }
    }
}

/// Réglages d'un écran qui garde lui-même ses médias (TRYX PANORAMA).
/// Une valeur absente laisse l'écran comme il est.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    /// Média déjà rangé sur l'écran ; `Screen::media` est prioritaire.
    pub stored: String,
    pub light: Option<u32>,
    pub power: Option<bool>,
    pub infos: Vec<Info>,
}
pub const PANEL_INFOS: &[Info] = &[Info::Cpu, Info::Gpu, Info::GpuTemp, Info::Ram, Info::Time];
pub const PANEL_MAX: usize = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// Prisme pilote cet écran. Rien ne lui est envoyé tant que c'est faux.
    pub on: bool,
    /// Nom retenu pour l'afficher même débranché.
    pub name: String,
    pub back: Back,
    pub palette: Vec<Stop>,
    pub angle: f32,
    /// Image, GIF ou vidéo du PC.
    pub media: String,
    /// Remplit l'écran en rognant, sinon montre tout avec des bandes noires.
    pub fill: bool,
    pub rotation: u32,
    pub brightness: f32,
    pub fps: u32,
    /// S'éteint quand les lumières s'éteignent.
    pub follow: bool,
    pub widgets: Vec<Widget>,
    pub panel: Panel,
    /// Clavier à écran : montrer notre image au lieu de son horloge.
    pub picture: bool,
    pub color: Rgb,
}
pub const MAX_WIDGETS: usize = 24;

impl Default for Screen {
    fn default() -> Self {
        Screen {
            on: false, name: String::new(), back: Back::Gradient, palette: crate::model::stops(&[(0.0, 0x0a1030), (1.0, 0x05060c)]), angle: 90.0,
            media: String::new(), fill: true, rotation: 0, brightness: 1.0, fps: 24, follow: true,
            widgets: layouts()[0].1.clone(), panel: Panel::default(), picture: false, color: [255; 3],
        }
    }
}
impl Screen {
    pub fn normalize(&mut self) {
        clamp(&mut self.brightness, 0.0, 1.0, 1.0);
        clamp(&mut self.angle, -360.0, 360.0, 0.0);
        self.fps = self.fps.clamp(1, 30);
        self.rotation = self.rotation / 90 % 4 * 90;
        if self.palette.is_empty() {
            self.palette = rainbow();
        }
        self.palette.iter_mut().for_each(|s| clamp(&mut s.pos, 0.0, 1.0, 0.0));
        self.widgets.truncate(MAX_WIDGETS);
        for w in &mut self.widgets {
            clamp(&mut w.x, 0.0, 1.0, 0.5);
            clamp(&mut w.y, 0.0, 1.0, 0.5);
            clamp(&mut w.size, 0.04, 1.0, 0.3);
            if !w.info.is_level() {
                w.look = Look::Text;
            }
            if w.text.chars().count() > 60 {
                w.text = w.text.chars().take(60).collect();
            }
        }
        if let Some(l) = &mut self.panel.light {
            *l = (*l).min(100);
        }
        let mut seen = vec![];
        self.panel.infos.retain(|i| PANEL_INFOS.contains(i) && !seen.contains(i) && { seen.push(*i); seen.len() <= PANEL_MAX });
    }
    /// L'image change d'elle-même, sans attendre une mesure.
    pub fn moving(&self) -> bool {
        self.back == Back::Lights
    }
    pub fn needs_gpu(&self) -> bool {
        let g = |i: Info| matches!(i, Info::Gpu | Info::GpuTemp);
        self.widgets.iter().any(|w| g(w.info)) || self.panel.infos.iter().any(|i| g(*i))
    }
}

/// Mises en page prêtes à l'emploi.
pub fn layouts() -> Vec<(&'static str, Vec<Widget>)> {
    let w = |info, look, x, y, size, c: u32| Widget { info, look, x, y, size, color: [(c >> 16) as u8, (c >> 8) as u8, c as u8], ..Default::default() };
    vec![
        ("Horloge", vec![w(Info::Time, Look::Text, 0.5, 0.46, 0.34, 0xffffff), w(Info::Date, Look::Text, 0.5, 0.72, 0.1, 0xa9b4c8)]),
        ("Mesures", vec![
            w(Info::Cpu, Look::Ring, 0.27, 0.5, 0.42, 0x5ce1ff),
            w(Info::Gpu, Look::Ring, 0.73, 0.5, 0.42, 0xff7ad9),
        ]),
        ("Température", vec![
            w(Info::GpuTemp, Look::Ring, 0.5, 0.45, 0.72, 0xffa14a),
            w(Info::Time, Look::Text, 0.5, 0.91, 0.11, 0xa9b4c8),
        ]),
        ("Complet", vec![
            w(Info::Time, Look::Text, 0.5, 0.2, 0.24, 0xffffff),
            w(Info::Cpu, Look::Bar, 0.5, 0.46, 0.13, 0x5ce1ff),
            w(Info::Gpu, Look::Bar, 0.5, 0.65, 0.13, 0xff7ad9),
            w(Info::Ram, Look::Bar, 0.5, 0.84, 0.13, 0x9dff8a),
        ]),
        ("Vide", vec![]),
    ]
}

// ---------------------------------------------------------------- État publié

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Off,
    /// Connexion, conversion ou envoi en cours.
    Busy,
    On,
    /// Il faut une action de l'utilisateur.
    Problem,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    pub name: String,
    pub size: u32,
    /// Fourni avec l'écran.
    pub preset: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub phase: Phase,
    pub text: String,
    /// Avancement d'un envoi, de 0 à 1.
    pub progress: Option<f32>,
    /// Taille réelle de l'image, une fois l'écran connu.
    pub size: (u32, u32),
    pub fps: f32,
    pub stored: Vec<Stored>,
    pub playing: String,
    pub light: Option<u32>,
    pub power: Option<bool>,
}
impl State {
    pub fn new(phase: Phase, text: impl Into<String>) -> State {
        State { phase, text: text.into(), ..Default::default() }
    }
}
pub type States = std::collections::BTreeMap<String, State>;

/// Mesures partagées par tous les écrans.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub time: String,
    pub date: String,
    pub cpu: f32,
    pub ram: f32,
    pub gpu: Option<f32>,
    pub temp: Option<f32>,
}
impl Live {
    /// (texte, niveau de 0 à 1) d'une mesure ; « -- » si le PC ne la donne pas.
    pub fn read(&self, w: &Widget) -> (String, f32) {
        let pct = |v: Option<f32>| (v.map_or("--".into(), |v| format!("{:.0} %", v * 100.0)), v.unwrap_or(0.0));
        match w.info {
            Info::Time => (self.time.clone(), 0.0),
            Info::Date => (self.date.clone(), 0.0),
            Info::Text => (w.text.clone(), 0.0),
            Info::Cpu => pct(Some(self.cpu)),
            Info::Ram => pct(Some(self.ram)),
            Info::Gpu => pct(self.gpu),
            Info::GpuTemp => (self.temp.map_or("--".into(), |t| format!("{t:.0} °C")), self.temp.map_or(0.0, |t| (t / 100.0).clamp(0.0, 1.0))),
        }
    }
    pub fn now(&mut self) {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        self.time = format!("{:02}:{:02}", t.wHour, t.wMinute);
        self.date = crate::lang::date();
    }
    pub fn sample(&mut self, s: &mut crate::inputs::Sensors, gpu: bool) {
        let v = s.read(gpu);
        (self.cpu, self.ram) = (v[0], v[1]);
        (self.gpu, self.temp) = s.gpu_raw.map_or((None, None), |(u, t)| (Some(u), Some(t)));
        self.now();
    }
}

/// Dossier local : médias convertis, aperçus et correspondances.
pub fn local_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Prisme").join("ecrans")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reglages_bornes_et_relus() {
        let mut s = Screen { fps: 900, rotation: 100, brightness: f32::NAN, palette: vec![], ..Default::default() };
        s.widgets = vec![Widget { x: 9.0, size: 0.0, look: Look::Ring, text: "x".repeat(200), ..Default::default() }; 90];
        s.panel.infos = vec![Info::Cpu, Info::Cpu, Info::Text, Info::Gpu, Info::Ram, Info::Time];
        s.panel.light = Some(900);
        s.normalize();
        assert_eq!((s.fps, s.rotation, s.brightness, s.widgets.len()), (30, 90, 1.0, MAX_WIDGETS));
        assert_eq!((s.widgets[0].x, s.widgets[0].look, s.widgets[0].text.len()), (1.0, Look::Text, 60));
        assert_eq!(s.panel.infos, [Info::Cpu, Info::Gpu, Info::Ram]);
        assert_eq!(s.panel.light, Some(100));
        let back: Screen = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        // un réglage encore inconnu ne casse pas la lecture
        assert!(!serde_json::from_str::<Screen>("{\"futur\":1}").unwrap().on);
    }
    #[test]
    fn les_ecrans_du_bureau_ne_sont_plus_pilotes() {
        let mut c = crate::model::Config::default();
        for id in ["win-hkc0088-5", "usb-0416-5302"] {
            c.screens.insert(id.into(), Screen { on: true, ..Default::default() });
        }
        c.normalize();
        assert_eq!(c.screens.keys().collect::<Vec<_>>(), ["usb-0416-5302"]);
    }
    #[test]
    fn mesures_absentes() {
        let l = Live::default();
        let w = |info| Widget { info, ..Default::default() };
        assert_eq!(l.read(&w(Info::GpuTemp)).0, "--");
        assert_eq!(l.read(&w(Info::Cpu)).0, "0 %");
        assert_eq!(Live { temp: Some(61.4), ..l }.read(&w(Info::GpuTemp)).0, "61 °C");
    }
}
