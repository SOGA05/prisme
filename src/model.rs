//! Modèle de configuration partagé entre le moteur et l'interface.
use crate::lang::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub type Rgb = [u8; 3];

macro_rules! choices {
    ($(#[$m:meta])* $name:ident { $($var:ident = $label:expr),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name { $($var),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn label(self) -> &'static str { $crate::lang::tr(match self { $($name::$var => $label),+ }) }
        }
    };
}

choices!(Lang { Auto = "Automatique", Fr = "Français", En = "English", Es = "Español", De = "Deutsch", Pt = "Português" });
choices!(Effect {
    Solid = "Couleur unie", Gradient = "Dégradé", Breathing = "Respiration", Wave = "Vague",
    Radial = "Cercles", Spiral = "Spirale", Plasma = "Plasma", Aurora = "Aurore", Fire = "Feu",
    Twinkle = "Étoiles", Rain = "Pluie", Comet = "Comète", Meteor = "Météores", Tide = "Marée lumineuse",
    Stack = "Empilement", Water = "Reflets d'eau", Spring = "Ressort", Flow = "Flux lumineux", Storm = "Orage",
    Strobe = "Stroboscope", Cycle = "Cycle de couleurs", Random = "Couleurs au hasard", Scan = "Balayage",
    Cram = "Remplissage", Neon = "Néon", Prism = "Prisme", Vortex = "Tourbillon", Kaleido = "Kaléidoscope",
    Galaxy = "Galaxie", Lava = "Lampe à lave", Heartbeat = "Battement de cœur", Helix = "Double hélice",
    Fireworks = "Feux d'artifice", Fireflies = "Lucioles", Beacon = "Gyrophare",
    KeyFade = "Touches lumineuses", Ripple = "Ondes de frappe", Heatmap = "Carte de chaleur",
    Spectrum = "Spectre audio", Pulse = "Pulsation audio", Ambient = "Ambiance écran",
    Gauge = "Jauge système", Paint = "Peinture par LED", Script = "Script",
});
choices!(Blend {
    Normal = "Normal", Add = "Addition", Screen = "Superposition claire", Multiply = "Multiplication",
    Lighten = "Plus clair", Subtract = "Soustraction", Overlay = "Incrustation", Mask = "Masque",
});
choices!(Signal {
    None = "Aucun", Volume = "Volume audio", Bass = "Basses", Mid = "Médiums", Treble = "Aigus",
    Cpu = "Charge CPU", Ram = "Mémoire", Gpu = "Charge GPU", GpuTemp = "Température GPU", Typing = "Vitesse de frappe",
});
// comportement d'une LED réglée à la main
choices!(LedMode { Fixed = "Fixe", Breathe = "Respire", Press = "À la frappe" });
#[allow(clippy::derivable_impls)] // l'énumération vient d'une macro
impl Default for LedMode {
    fn default() -> Self {
        LedMode::Fixed
    }
}
// que faire des autres logiciels RGB ouverts
choices!(Others { Ask = "Me demander", Close = "Toujours les fermer", Keep = "Les laisser ouverts" });
choices!(Target { Opacity = "Opacité", Speed = "Vitesse", Scale = "Échelle", Shift = "Teinte de la palette" });

impl Signal {
    pub fn is_audio(self) -> bool {
        matches!(self, Signal::Volume | Signal::Bass | Signal::Mid | Signal::Treble)
    }
    pub fn is_gpu(self) -> bool {
        matches!(self, Signal::Gpu | Signal::GpuTemp)
    }
    pub fn is_system(self) -> bool {
        matches!(self, Signal::Cpu | Signal::Ram) || self.is_gpu()
    }
}

impl Effect {
    pub fn is_static(self) -> bool {
        matches!(self, Effect::Solid | Effect::Gradient | Effect::Paint)
    }
    pub fn uses_keys(self) -> bool {
        matches!(self, Effect::KeyFade | Effect::Ripple | Effect::Heatmap)
    }
    pub fn has_angle(self) -> bool {
        use Effect::*;
        matches!(self, Gradient | Wave | Aurora | Comet | Gauge | Meteor | Tide | Stack | Spring | Flow | Scan | Cram | Neon | Prism | Helix | Beacon)
    }
    pub fn has_scale(self) -> bool {
        use Effect::*;
        !matches!(self, Solid | Breathing | Strobe | Twinkle | KeyFade | Ripple | Heatmap | Spectrum | Ambient | Gauge | Paint | Spring | Storm | Cycle | Random | Scan | Neon | Prism | Beacon)
    }
    /// Libellés des deux réglages propres à l'effet (None = sans objet).
    pub fn params(self) -> [Option<&'static str>; 2] {
        match self {
            Effect::Breathing => [Some("Minimum"), None],
            Effect::Radial => [None, Some("Netteté")],
            Effect::Spiral => [Some("Bras"), Some("Torsion")],
            Effect::Fire => [Some("Hauteur"), Some("Turbulence")],
            Effect::Twinkle => [Some("Densité"), None],
            Effect::Rain => [Some("Densité"), Some("Traînée")],
            Effect::Comet => [Some("Longueur"), Some("Aller-retour")],
            Effect::Meteor => [Some("Longueur"), Some("Scintillement")],
            Effect::Tide => [Some("Longueur du dégradé"), Some("Reflux")],
            Effect::Water => [Some("Éclat"), None],
            Effect::Flow => [Some("Fond"), Some("Netteté")],
            Effect::Storm => [Some("Fréquence"), Some("Fond")],
            Effect::Strobe => [Some("Durée allumée"), None],
            Effect::Random => [Some("Fondu"), None],
            Effect::Scan => [Some("Épaisseur"), Some("Fond")],
            Effect::Neon => [Some("Scintillement"), None],
            Effect::Prism => [Some("Épaisseur"), Some("Étendue")],
            Effect::Vortex => [Some("Bras"), Some("Torsion")],
            Effect::Kaleido => [Some("Facettes"), None],
            Effect::Galaxy => [Some("Étoiles"), Some("Fond")],
            Effect::Heartbeat => [Some("Minimum"), None],
            Effect::Helix => [Some("Épaisseur"), None],
            Effect::Fireworks => [Some("Densité"), None],
            Effect::Fireflies => [Some("Taille"), None],
            Effect::Beacon => [Some("Fond"), None],
            Effect::KeyFade => [Some("Durée"), Some("Étendue")],
            Effect::Ripple => [Some("Durée"), Some("Épaisseur")],
            Effect::Heatmap => [Some("Mémoire"), None],
            Effect::Spectrum => [Some("Sensibilité"), Some("Fond")],
            Effect::Pulse => [Some("Sensibilité"), None],
            Effect::Ambient => [Some("Saturation"), Some("Lissage")],
            Effect::Gauge => [None, Some("Fond")],
            _ => [None, None],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub pos: f32,
    pub color: Rgb,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    pub enabled: bool,
    pub effect: Effect,
    pub blend: Blend,
    pub opacity: f32,
    pub speed: f32,
    pub scale: f32,
    /// Degrés.
    pub angle: f32,
    pub cx: f32,
    pub cy: f32,
    pub p1: f32,
    pub p2: f32,
    pub palette: Vec<Stop>,
    /// Vide = toutes les zones.
    pub zones: Vec<String>,
    /// Étire l'effet sur chaque zone au lieu du plan global.
    pub fit: bool,
    pub signal: Signal,
    pub target: Target,
    pub amount: f32,
    pub script: String,
    pub paint: BTreeMap<String, Rgb>,
    /// Comportement des LED peintes ; ne sert qu'aux calques créés par `Profile::compose`.
    #[serde(skip)]
    pub mode: LedMode,
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            name: String::new(),
            enabled: true,
            effect: Effect::Wave,
            blend: Blend::Normal,
            opacity: 1.0,
            speed: 0.3,
            scale: 1.0,
            angle: 0.0,
            cx: 0.5,
            cy: 0.3,
            p1: 0.5,
            p2: 0.5,
            palette: rainbow(),
            zones: vec![],
            fit: false,
            signal: Signal::None,
            target: Target::Opacity,
            amount: 1.0,
            script: DEFAULT_SCRIPT.into(),
            paint: BTreeMap::new(),
            mode: LedMode::Fixed,
        }
    }
}

pub const DEFAULT_SCRIPT: &str = "// x, y : position   t : temps   bass, mid, treble : audio\n\
d = length(x - cx, y - cy);\n\
wave = 0.5 + 0.5 * sin(d * 20 - t * 4);\n\
hsv(d + t * 0.1, 1, wave)";

impl Layer {
    pub fn new(effect: Effect) -> Self {
        let mut l = Layer { effect, ..Default::default() };
        match effect {
            Effect::KeyFade | Effect::Ripple => {
                l.blend = Blend::Add;
                l.palette = stops(&[(0.0, 0xffffff), (1.0, 0x00a2ff)]);
            }
            Effect::Fire => {
                l.palette = stops(&[(0.0, 0x000000), (0.35, 0xc01800), (0.7, 0xff7a00), (1.0, 0xffe08a)]);
                l.speed = 0.8;
            }
            Effect::Aurora => l.palette = stops(&[(0.0, 0x001a2c), (0.4, 0x00c98d), (0.7, 0x00a7e0), (1.0, 0x9be870)]),
            Effect::Twinkle | Effect::Rain => {
                l.palette = stops(&[(0.0, 0x4fc3ff), (1.0, 0xffffff)]);
                l.p1 = 0.35;
            }
            Effect::Heatmap | Effect::Gauge | Effect::Spectrum => {
                l.palette = stops(&[(0.0, 0x00c46a), (0.55, 0xffc400), (1.0, 0xff2a1a)]);
                if effect == Effect::Gauge {
                    l.signal = Signal::Cpu;
                }
                l.p2 = 0.05;
            }
            Effect::Solid | Effect::Breathing | Effect::Strobe => l.palette = stops(&[(0.0, 0xff5a00)]),
            Effect::Meteor => {
                l.palette = stops(&[(0.0, 0xffffff), (0.25, 0x5cc8ff), (1.0, 0x1b2cff)]);
                (l.speed, l.fit) = (0.45, true);
            }
            Effect::Tide => {
                l.palette = stops(&[(0.0, 0x12d873), (0.5, 0x0a14f0), (1.0, 0x5cff00)]);
                (l.speed, l.fit) = (0.35, true);
            }
            Effect::Stack => {
                l.palette = stops(&[(0.0, 0xff2d78), (1.0, 0x00d5ff)]);
                (l.speed, l.fit) = (0.6, true);
            }
            Effect::Water => l.palette = stops(&[(0.0, 0x001a4d), (0.5, 0x0077d6), (0.8, 0x19d3e6), (1.0, 0xe8ffff)]),
            Effect::Spring => {
                l.palette = stops(&[(0.0, 0x00e08a), (0.6, 0xffe14d), (1.0, 0xff4d2e)]);
                l.fit = true;
            }
            Effect::Flow => {
                l.palette = stops(&[(0.0, 0x7a1cff), (0.5, 0xff3fa4), (1.0, 0x7a1cff)]);
                l.p1 = 0.12;
            }
            Effect::Storm => {
                l.palette = stops(&[(0.0, 0x1e3cb8), (1.0, 0xf0f5ff)]);
                (l.p1, l.p2, l.speed) = (0.35, 0.5, 1.0);
            }
            Effect::Scan => {
                l.palette = stops(&[(0.0, 0xff1e3c), (1.0, 0xff8a00)]);
                (l.speed, l.p1, l.p2, l.fit) = (0.5, 0.3, 0.1, true);
            }
            Effect::Cram => {
                l.palette = stops(&[(0.0, 0x00d5ff), (0.35, 0x7a1cff), (0.7, 0xff2d78), (1.0, 0xffb300)]);
                (l.speed, l.fit) = (0.4, true);
            }
            Effect::Neon => {
                l.palette = stops(&[(0.0, 0xff2fb3), (0.5, 0x23c8ff), (1.0, 0xff2fb3)]);
                (l.speed, l.p1) = (0.2, 0.4);
            }
            Effect::Prism => {
                l.palette = stops(&[(0.0, 0xff1e1e), (0.2, 0xff9a00), (0.4, 0xf4ff2a), (0.58, 0x1eff6a), (0.78, 0x1e8cff), (1.0, 0x8a1eff)]);
                (l.speed, l.p1, l.fit) = (0.15, 0.4, true);
            }
            Effect::Vortex => l.palette = stops(&[(0.0, 0x7a1cff), (0.35, 0x00e5ff), (0.7, 0xff2d78), (1.0, 0x7a1cff)]),
            Effect::Kaleido => {
                l.palette = stops(&[(0.0, 0xff2d78), (0.33, 0xffb300), (0.66, 0x00d5ff), (1.0, 0xff2d78)]);
                l.speed = 0.15;
            }
            Effect::Galaxy => {
                l.palette = stops(&[(0.0, 0xfff1d6), (0.3, 0xff7ac6), (0.6, 0x5a3cff), (1.0, 0x0a2a8a)]);
                (l.speed, l.p1, l.p2) = (0.1, 0.4, 0.3);
            }
            Effect::Lava => {
                l.palette = stops(&[(0.0, 0x24003a), (0.4, 0xff2a6d), (0.75, 0xff7a1a), (1.0, 0xffe14d)]);
                (l.speed, l.fit) = (0.1, true);
            }
            Effect::Heartbeat => {
                l.palette = stops(&[(0.0, 0x5a0018), (1.0, 0xff1e46)]);
                (l.speed, l.p1) = (0.9, 0.12);
            }
            Effect::Helix => {
                l.palette = stops(&[(0.0, 0x00e5ff), (0.5, 0xb9a8ff), (1.0, 0xff2fb3)]);
                (l.speed, l.fit) = (0.3, true);
            }
            Effect::Fireworks => {
                l.palette = stops(&[(0.0, 0xff3b5c), (0.25, 0xffb300), (0.5, 0x5cff8a), (0.75, 0x3ab4ff), (1.0, 0xc05cff)]);
                (l.speed, l.p1) = (0.6, 0.7);
            }
            Effect::Fireflies => {
                l.palette = stops(&[(0.0, 0xe2ff6a), (1.0, 0x5ad13c)]);
                l.speed = 0.25;
            }
            Effect::Beacon => {
                l.palette = stops(&[(0.0, 0xff1e28), (1.0, 0x1e50ff)]);
                // moins de trois éclats par seconde, pour les yeux sensibles
                (l.speed, l.p1, l.fit) = (0.45, 0.08, true);
            }
            Effect::Random => l.speed = 0.5,
            Effect::Cycle => l.speed = 0.1,
            Effect::Radial => l.p2 = 0.0,
            Effect::Ambient => l.p1 = 0.6,
            _ => {}
        }
        if effect == Effect::Breathing {
            l.p1 = 0.05;
        }
        l
    }
    pub fn title(&self) -> &str {
        if self.name.is_empty() { self.effect.label() } else { &self.name }
    }
}

pub fn stops(v: &[(f32, u32)]) -> Vec<Stop> {
    v.iter().map(|&(pos, c)| Stop { pos, color: [(c >> 16) as u8, (c >> 8) as u8, c as u8] }).collect()
}
pub fn rainbow() -> Vec<Stop> {
    stops(&[(0.0, 0xff0000), (0.17, 0xffff00), (0.33, 0x00ff00), (0.5, 0x00ffff), (0.67, 0x0000ff), (0.83, 0xff00ff), (1.0, 0xff0000)])
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub layers: Vec<Layer>,
    /// Appareils qui ne suivent pas simplement les calques, par identifiant de zone.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub own: BTreeMap<String, Own>,
}
impl Default for Profile {
    fn default() -> Self {
        Profile { name: "Nouveau profil".into(), layers: vec![], own: BTreeMap::new() }
    }
}

/// Personnalisation d'un appareil dans un profil.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    /// Vrai : l'appareil ignore les calques du profil et joue `effect`.
    pub alone: bool,
    /// Conservé quand `alone` est coupé, pour retrouver ses réglages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<Layer>,
    /// LED réglées à la main, par identifiant (« kb:3:5 »).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub leds: BTreeMap<String, OwnLed>,
}
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnLed {
    pub color: Rgb,
    pub mode: LedMode,
}
impl Own {
    pub fn is_empty(&self) -> bool {
        !self.alone && self.effect.is_none() && self.leds.is_empty()
    }
    /// Effet joué à la place des calques du profil.
    pub fn solo(&self) -> Option<&Layer> {
        self.effect.as_ref().filter(|_| self.alone)
    }
}

impl Profile {
    /// Calques à calculer pour ces zones. Les appareils personnalisés deviennent des calques ordinaires :
    /// le rendu n'a rien de plus à connaître, et un profil sans personnalisation ne coûte rien de plus.
    pub fn compose(&self, zones: &[&str]) -> Vec<Layer> {
        let mine: Vec<_> = self.own.iter().filter(|(z, _)| zones.contains(&z.as_str())).collect();
        let solo = |z: &str| mine.iter().any(|(k, o)| *k == z && o.solo().is_some());
        let any = zones.iter().any(|z| solo(z));
        let mut out = vec![];
        for l in self.layers.iter().filter(|l| l.enabled) {
            let mut l = l.clone();
            if any {
                l.zones = zones.iter().filter(|z| !solo(z) && (l.zones.is_empty() || l.zones.iter().any(|k| k == *z))).map(|z| z.to_string()).collect();
                if l.zones.is_empty() {
                    continue; // une liste vide voudrait dire « toutes les zones »
                }
            }
            out.push(l);
        }
        for (z, o) in &mine {
            if let Some(l) = o.solo() {
                out.push(Layer { enabled: true, zones: vec![z.to_string()], fit: true, blend: Blend::Normal, ..l.clone() });
            }
            for &mode in LedMode::ALL {
                let paint: BTreeMap<_, _> = o.leds.iter().filter(|(_, l)| l.mode == mode).map(|(k, l)| (k.clone(), l.color)).collect();
                if !paint.is_empty() {
                    out.push(Layer { zones: vec![z.to_string()], paint, mode, blend: Blend::Normal, ..Layer::new(Effect::Paint) });
                }
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rule {
    pub exe: String,
    pub profile: String,
}

/// Placement et étalonnage d'une zone sur le plan (x : 0..1, y : 0..0.6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoneCfg {
    pub enabled: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub reverse: bool,
    pub leds: u32,
    pub brightness: f32,
    pub gamma: f32,
    pub gain: [f32; 3],
    /// Description fournie par OpenRGB ; absente pour les zones pilotées directement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ext: Option<Ext>,
}

/// Zone d'un appareil OpenRGB. Conservée dans la configuration : la scène reste intacte si OpenRGB est fermé.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ext {
    pub device: String,
    pub zone: String,
    /// Index de la première LED de la zone dans l'appareil.
    pub first: u16,
    /// Largeur de la matrice, 0 si la zone est linéaire.
    pub cols: u16,
    /// Matrice : LED de chaque case, `NO_LED` si la case est vide.
    pub cells: Vec<u16>,
    /// Clavier : touche physique de chaque LED (voir `layout::key_named`), `NO_LED` sinon.
    pub keys: Vec<u16>,
    /// Zone que Prisme sait déjà piloter directement (« kb » ou « dled1 »), vide sinon.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub twin: String,
    /// Prise ARGB : nombres de LED acceptés par OpenRGB, (0, 0) si la taille est fixe.
    #[serde(skip_serializing_if = "fixed")]
    pub range: (u32, u32),
    /// Nombre de LED annoncé par OpenRGB ; un écart avec `ZoneCfg::leds` est une demande de l'utilisateur.
    #[serde(skip_serializing_if = "fixed_size")]
    pub size: u32,
}
fn fixed(r: &(u32, u32)) -> bool {
    *r == (0, 0)
}
fn fixed_size(n: &u32) -> bool {
    *n == 0
}
impl Ext {
    pub fn resizable(&self) -> bool {
        self.range.1 > self.range.0
    }
}
pub const NO_LED: u16 = u16::MAX;
/// Préfixe des zones OpenRGB.
pub const EXT: &str = "orgb:";
pub const MAX_EXT: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyboard,
    Strip,
    Matrix,
    Single,
}
impl ZoneCfg {
    pub fn kind(&self, id: &str) -> Kind {
        match &self.ext {
            Some(e) if e.cols > 0 => Kind::Matrix,
            Some(e) if self.leds > 1 || e.resizable() => Kind::Strip,
            Some(_) => Kind::Single,
            None if matches!(id, "kb" | AL80) => Kind::Keyboard,
            None if ZONES.iter().any(|z| z.0 == id && z.2) => Kind::Strip,
            None => Kind::Single,
        }
    }
    pub fn name(&self, id: &str) -> String {
        match &self.ext {
            Some(e) if e.device == AORUS_RAM => tr("RAM AORUS").into(),
            Some(e) if e.zone.is_empty() || e.zone == e.device => e.device.clone(),
            Some(e) => format!("{}, {}", e.device, e.zone),
            None => ZONES.iter().find(|z| z.0 == id).map_or(id, |z| tr(z.1)).to_string(),
        }
    }
    fn overlaps(&self, o: &ZoneCfg) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}
impl Default for ZoneCfg {
    fn default() -> Self {
        ZoneCfg { enabled: true, x: 0.0, y: 0.0, w: 0.1, h: 0.05, reverse: false, leds: 1, brightness: 1.0, gamma: 1.0, gain: [1.0; 3], ext: None }
    }
}

pub const AL80: &str = "al80";
/// Watercooling AORUS WATERFORCE.
pub const AIO: &str = "aio";
/// Nom que donne OpenRGB à la mémoire AORUS.
pub const AORUS_RAM: &str = "RGB Fusion 2 DRAM";
/// Zone pilotée par le contrôleur de la carte mère Gigabyte.
pub fn on_board(id: &str) -> bool {
    ZONES.iter().any(|z| z.0 == id) && !matches!(id, "kb" | AL80 | AIO)
}
/// (id, nom, adressable)
pub const ZONES: &[(&str, &str, bool)] = &[
    ("kb", "Wooting 80HE", false),
    (AL80, "YUNZII AL80", false),
    ("dled1", "Bande D_LED1", true),
    ("dled2", "Bande D_LED2", true),
    ("ledc1", "Connecteur LED_C1", false),
    ("ledc2", "Connecteur LED_C2", false),
    ("cpu", "Ventirad LED_CPU", false),
    (AIO, "Watercooling AORUS", false),
];
pub const MAX_STRIP: u32 = 256;
pub const MAX_EXT_LEDS: u32 = 1024;

fn default_zone(id: &str) -> ZoneCfg {
    let (x, y, w, h, leds) = match id {
        "kb" => (0.02, 0.32, 0.72, 0.26, 1),
        AL80 => (0.02, 0.32, 0.67, 0.26, 1),
        "dled1" => (0.02, 0.05, 0.45, 0.04, 30),
        "dled2" => (0.02, 0.15, 0.45, 0.04, 30),
        "ledc1" => (0.55, 0.05, 0.08, 0.08, 1),
        "ledc2" => (0.67, 0.05, 0.08, 0.08, 1),
        AIO => (0.82, 0.24, 0.12, 0.12, 1),
        _ => (0.82, 0.05, 0.12, 0.12, 1),
    };
    // ajouté après coup : ne doit pas apparaître chez ceux qui ne l'ont pas
    ZoneCfg { x, y, w, h, leds, enabled: !matches!(id, AL80 | AIO), ..Default::default() }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Une configuration d'avant les langues reste en français.
    #[serde(default = "french")]
    pub lang: Lang,
    pub enabled: bool,
    pub fps: u32,
    pub brightness: f32,
    pub active: String,
    pub fade_ms: u32,
    pub iso: bool,
    /// 0 = jamais.
    pub idle_minutes: u32,
    pub off_on_lock: bool,
    pub hotkeys: bool,
    /// Utilise les appareils d'un serveur OpenRGB lancé sur ce PC.
    pub openrgb: bool,
    pub others: Others,
    /// Logiciels réglant aussi des ventilateurs que l'utilisateur a accepté de fermer d'office.
    pub may_close: Vec<String>,
    /// Animations de la fenêtre de réglage.
    pub animations: bool,
    /// Visite guidée déjà faite ou passée. Une configuration d'avant la visite n'est pas une première fois.
    #[serde(default = "done")]
    pub welcomed: bool,
    /// Dernière version dont les nouveautés ont été montrées.
    #[serde(default)]
    pub seen: String,
    /// Chercher une nouvelle version à l'ouverture de la fenêtre.
    pub updates: bool,
    pub profiles: Vec<Profile>,
    pub rules: Vec<Rule>,
    /// À l'allumage, une lumière fait le tour des LED avant le profil.
    pub intro: bool,
    /// Profil choisi à l'allumage ; vide : le dernier utilisé.
    pub start_on: String,
    pub zones: BTreeMap<String, ZoneCfg>,
    /// Écrans du PC, par identifiant de [`crate::screens::detect`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub screens: BTreeMap<String, crate::screens::Screen>,
}

fn done() -> bool {
    true
}
fn french() -> Lang {
    Lang::Fr
}
impl Default for Config {
    fn default() -> Self {
        let mut c = Config {
            lang: Lang::Auto,
            enabled: true,
            fps: 30,
            brightness: 1.0,
            active: String::new(),
            fade_ms: 400,
            iso: true,
            idle_minutes: 0,
            off_on_lock: true,
            hotkeys: false,
            openrgb: false,
            others: Others::Ask,
            may_close: vec![],
            animations: true,
            welcomed: false,
            seen: env!("CARGO_PKG_VERSION").into(),
            updates: false,
            profiles: presets(),
            rules: vec![],
            intro: true,
            start_on: String::new(),
            zones: BTreeMap::new(),
            screens: BTreeMap::new(),
        };
        c.normalize();
        c
    }
}

pub(crate) fn clamp(v: &mut f32, lo: f32, hi: f32, def: f32) {
    *v = if v.is_finite() { v.clamp(lo, hi) } else { def };
}

impl Config {
    /// Ramène toute valeur (fichier édité à la main compris) dans des bornes sûres.
    pub fn normalize(&mut self) {
        self.seen.truncate(self.seen.char_indices().nth(20).map_or(self.seen.len(), |c| c.0));
        self.fps = self.fps.clamp(5, 60);
        clamp(&mut self.brightness, 0.0, 1.0, 1.0);
        self.fade_ms = self.fade_ms.min(5000);
        self.idle_minutes = self.idle_minutes.min(24 * 60);
        if self.profiles.is_empty() {
            self.profiles = presets();
        }
        if !self.profiles.iter().any(|p| p.name == self.active) {
            self.active = self.profiles[0].name.clone();
        }
        if !self.profiles.iter().any(|p| p.name == self.start_on) {
            self.start_on.clear();
        }
        let mut n = 0;
        self.zones.retain(|k, z| {
            let ext = k.starts_with(EXT) && z.ext.is_some();
            n += ext as usize;
            if ext { n <= MAX_EXT } else { ZONES.iter().any(|z| z.0 == k) }
        });
        for (id, _, strip) in ZONES {
            let z = self.zones.entry(id.to_string()).or_insert_with(|| default_zone(id));
            z.leds = if *strip { z.leds.min(MAX_STRIP) } else { 1 };
            z.ext = None;
        }
        for z in self.zones.values_mut() {
            if let Some(e) = &mut z.ext {
                e.range.1 = e.range.1.min(MAX_EXT_LEDS);
                z.leds = if e.resizable() { z.leds.clamp(e.range.0, e.range.1) } else { z.leds.clamp(1, MAX_EXT_LEDS) };
                if e.cols > 256 || e.cells.len() > 8192 || (e.cols > 0 && !e.cells.len().is_multiple_of(e.cols as usize)) {
                    (e.cols, e.cells) = (0, vec![]);
                }
            }
            clamp(&mut z.w, 0.01, 1.0, 0.1);
            clamp(&mut z.h, 0.01, 0.6, 0.05);
            clamp(&mut z.x, 0.0, 1.0, 0.0);
            clamp(&mut z.y, 0.0, 0.6, 0.0);
            clamp(&mut z.brightness, 0.0, 1.0, 1.0);
            clamp(&mut z.gamma, 0.3, 4.0, 1.0);
            z.gain.iter_mut().for_each(|g| clamp(g, 0.0, 1.0, 1.0));
        }
        // les écrans du bureau Windows ne sont plus pilotés
        self.screens.retain(|id, _| !id.starts_with("win-"));
        while self.screens.len() > 32 {
            self.screens.pop_last();
        }
        self.screens.values_mut().for_each(|s| s.normalize());
        for p in &mut self.profiles {
            p.own.retain(|_, o| !o.is_empty());
            for o in p.own.values_mut().filter(|o| o.leds.len() > MAX_EXT_LEDS as usize) {
                o.leds = std::mem::take(&mut o.leds).into_iter().take(MAX_EXT_LEDS as usize).collect();
            }
        }
        for l in self.profiles.iter_mut().flat_map(|p| p.layers.iter_mut().chain(p.own.values_mut().filter_map(|o| o.effect.as_mut()))) {
            clamp(&mut l.opacity, 0.0, 1.0, 1.0);
            clamp(&mut l.speed, -5.0, 5.0, 0.3);
            clamp(&mut l.scale, 0.05, 10.0, 1.0);
            clamp(&mut l.angle, -360.0, 360.0, 0.0);
            clamp(&mut l.cx, 0.0, 1.0, 0.5);
            clamp(&mut l.cy, 0.0, 0.6, 0.3);
            clamp(&mut l.p1, 0.0, 1.0, 0.5);
            clamp(&mut l.p2, 0.0, 1.0, 0.5);
            clamp(&mut l.amount, -2.0, 2.0, 1.0);
            l.palette.iter_mut().for_each(|s| clamp(&mut s.pos, 0.0, 1.0, 0.0));
            if l.palette.is_empty() {
                l.palette = rainbow();
            }
        }
    }

    /// À l'allumage : passe au profil prévu. Vrai si quelque chose change.
    pub fn begin(&mut self) -> bool {
        let go = !self.start_on.is_empty() && self.active != self.start_on && self.profiles.iter().any(|p| p.name == self.start_on);
        if go {
            self.active.clone_from(&self.start_on);
        }
        go
    }
    /// Zones présentes sur la scène.
    pub fn lit(&self) -> impl DoubleEndedIterator<Item = (&String, &ZoneCfg)> {
        self.zones.iter().filter(|(_, z)| z.enabled && (self.openrgb || z.ext.is_none()))
    }
    /// Zones dans l'ordre d'affichage : pilotes directs, puis OpenRGB s'il est activé.
    pub fn zone_ids(&self) -> Vec<String> {
        let own = ZONES.iter().map(|z| z.0.to_string());
        own.chain(self.zones.keys().filter(|k| self.openrgb && k.starts_with(EXT)).cloned()).filter(|k| self.zones.contains_key(k)).collect()
    }
    /// Intègre les zones annoncées par OpenRGB sans toucher aux réglages déjà faits. `off` : zones à ne pas activer d'office.
    pub fn merge_ext(&mut self, found: Vec<(String, u32, Ext)>, off: impl Fn(&Ext) -> bool) -> bool {
        let mut changed = false;
        for (id, leds, e) in found {
            if let Some(z) = self.zones.get_mut(&id) {
                if z.leds != leds || z.ext.as_ref() != Some(&e) {
                    (z.leds, z.ext) = (leds, Some(e));
                    changed = true;
                }
                continue;
            }
            if self.zones.keys().filter(|k| k.starts_with(EXT)).count() >= MAX_EXT {
                break;
            }
            let (w, h) = if e.cols > 0 { (0.3, 0.12) } else if leds > 1 || e.resizable() { (0.3, 0.03) } else { (0.06, 0.05) };
            let mut z = ZoneCfg { enabled: !off(&e), w, h, leds, ext: Some(e), ..Default::default() };
            if z.enabled {
                self.place(&mut z);
            }
            self.zones.insert(id, z);
            changed = true;
        }
        changed
    }
    /// Nombre de LED de chaque prise ARGB, pour [`crate::openrgb::want`].
    pub fn sizes(&self) -> Vec<crate::openrgb::Size> {
        self.zones.iter().filter_map(|(k, z)| z.ext.as_ref().filter(|e| e.resizable()).map(|e| (k.clone(), z.leds, e.size != z.leds))).filter(|s| s.1 > 0 || s.2).collect()
    }
    /// Vrai si l'utilisateur a changé un nombre de LED qu'OpenRGB ne connaît pas encore.
    pub fn resized(&self) -> bool {
        self.sizes().iter().any(|s| s.2)
    }
    /// Écarte une zone qu'on vient d'allumer si elle en recouvre une autre.
    pub fn settle(&mut self, id: &str) {
        let Some(mut z) = self.zones.get(id).cloned() else { return };
        if self.zones.iter().any(|(k, o)| k != id && o.enabled && o.overlaps(&z)) {
            z.enabled = false;
            self.zones.insert(id.into(), z.clone());
            self.place(&mut z);
            z.enabled = true;
            self.zones.insert(id.into(), z);
        }
    }
    /// Pose la zone au premier emplacement libre de la scène, en la réduisant s'il le faut.
    fn place(&self, z: &mut ZoneCfg) {
        for k in [1.0, 0.7, 0.5, 0.35] {
            for yi in 0..28 {
                for xi in 0..48 {
                    let t = ZoneCfg { x: 0.02 + xi as f32 * 0.02, y: 0.04 + yi as f32 * 0.02, w: z.w * k, h: z.h * k, ..Default::default() };
                    // place pour le nom de la zone (au-dessus) et celui de sa voisine (au-dessous)
                    let pad = ZoneCfg { y: t.y - 0.03, h: t.h + 0.06, w: t.w + 0.01, ..t.clone() };
                    if t.x + t.w <= 0.99 && t.y + t.h <= 0.59 && !self.zones.values().any(|o| o.enabled && o.overlaps(&pad)) {
                        (z.x, z.y, z.w, z.h) = (t.x, t.y, t.w, t.h);
                        return;
                    }
                }
            }
        }
        (z.x, z.y) = (0.02, 0.04);
    }

    pub fn dir() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Prisme")
    }
    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }
    fn copy_path() -> PathBuf {
        Self::path().with_extension("secours.json")
    }
    pub fn load() -> Config {
        let p = Self::path();
        let Ok(s) = std::fs::read(&p) else { return Config::default() };
        let mut c = serde_json::from_slice(&s).unwrap_or_else(|_| {
            // ne jamais écraser une configuration illisible
            let _ = std::fs::copy(&p, p.with_extension("invalide.json"));
            rescue(&s).or_else(|| rescue(&std::fs::read(Self::copy_path()).ok()?)).unwrap_or_default()
        });
        c.normalize();
        c
    }
    /// Garde une copie de la configuration si elle est saine : le secours de [`Config::load`].
    pub fn keep_copy() {
        if std::fs::read(Self::path()).is_ok_and(|s| serde_json::from_slice::<Config>(&s).is_ok()) {
            let _ = std::fs::copy(Self::path(), Self::copy_path());
        }
    }
    pub fn save(&self) -> std::io::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(Self::dir())?;
        let tmp = Self::path().with_extension(format!("{}.tmp", std::process::id()));
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        // sur le disque avant de remplacer l'ancienne : une coupure de courant ne laisse pas un fichier vide
        f.sync_all()?;
        drop(f);
        std::fs::rename(tmp, Self::path())
    }
}

/// Lit ce qui est lisible : un effet inconnu ou une valeur abîmée ne fait pas perdre tout le reste.
/// `None` si ce n'est même pas du JSON.
fn rescue(s: &[u8]) -> Option<Config> {
    use serde_json::{from_value, Value};
    fn ok<T: serde::de::DeserializeOwned>(v: &Value) -> bool {
        from_value::<T>(v.clone()).is_ok()
    }
    let mut all: Value = serde_json::from_slice(s).ok()?;
    let o = all.as_object_mut()?;
    for (key, v) in o.iter_mut() {
        match (key.as_str(), v) {
            ("profiles", Value::Array(l)) => {
                for p in l.iter_mut().filter(|p| !ok::<Profile>(p)) {
                    if let Some(Value::Array(l)) = p.get_mut("layers") {
                        l.retain(ok::<Layer>);
                    }
                    if let Some(Value::Object(l)) = p.get_mut("own") {
                        l.retain(|_, o| ok::<Own>(o));
                    }
                }
                l.retain(ok::<Profile>);
            }
            ("rules", Value::Array(l)) => l.retain(ok::<Rule>),
            ("zones", Value::Object(l)) => l.retain(|_, z| ok::<ZoneCfg>(z)),
            ("screens", Value::Object(l)) => l.retain(|_, s| ok::<crate::screens::Screen>(s)),
            _ => {}
        }
    }
    o.retain(|k, v| ok::<Config>(&Value::Object([(k.clone(), v.clone())].into_iter().collect())));
    from_value(all).ok()
}

pub fn presets() -> Vec<Profile> {
    let p = |name: &str, layers: Vec<Layer>| Profile { name: tr(name).into(), layers, ..Default::default() };
    let l = Layer::new;
    vec![
        p("Aurore", vec![
            Layer { speed: 0.25, scale: 1.2, ..l(Effect::Aurora) },
            Layer { palette: stops(&[(0.0, 0xffffff), (1.0, 0x58ffd0)]), ..l(Effect::Ripple) },
        ]),
        p("Arc-en-ciel", vec![Layer { angle: 20.0, ..l(Effect::Wave) }]),
        p("Braise", vec![
            l(Effect::Fire),
            Layer { palette: stops(&[(0.0, 0xfff2c0), (1.0, 0xff5000)]), ..l(Effect::KeyFade) },
        ]),
        p("Musique", vec![
            Layer { palette: stops(&[(0.0, 0x00123a), (1.0, 0x3a0030)]), speed: 0.1, signal: Signal::Bass, target: Target::Opacity, ..l(Effect::Plasma) },
            Layer { fit: true, blend: Blend::Lighten, ..l(Effect::Spectrum) },
        ]),
        p("Ambiance écran", vec![l(Effect::Ambient)]),
        p("Système", vec![
            Layer { palette: stops(&[(0.0, 0x06121e)]), ..l(Effect::Solid) },
            Layer { name: tr("Charge CPU").into(), fit: true, blend: Blend::Lighten, ..l(Effect::Gauge) },
            Layer { palette: stops(&[(0.0, 0xffffff), (1.0, 0x3aa0ff)]), ..l(Effect::KeyFade) },
        ]),
        p("Nuit étoilée", vec![
            Layer { palette: stops(&[(0.0, 0x000618), (1.0, 0x06205a)]), angle: 90.0, ..l(Effect::Gradient) },
            Layer { blend: Blend::Add, ..l(Effect::Twinkle) },
        ]),
        p("Blanc fixe", vec![Layer { palette: stops(&[(0.0, 0xffffff)]), ..l(Effect::Solid) }]),
        p("Script", vec![l(Effect::Script)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn une_valeur_inconnue_ne_fait_pas_tout_perdre() {
        let mut c = Config { brightness: 0.4, hotkeys: true, rules: vec![Rule { exe: "jeu.exe".into(), profile: "Aurore".into() }], ..Default::default() };
        c.profiles[0].own.insert("kb".into(), Own { alone: true, ..Default::default() });
        c.zones.get_mut("kb").unwrap().x = 0.33;
        let good = serde_json::to_string(&c).unwrap();
        assert_eq!(rescue(good.as_bytes()).unwrap(), c, "une configuration saine revient intacte");
        // un effet d'une version plus récente : seul son calque disparaît
        let n = c.profiles[0].layers.len();
        let r = rescue(good.replacen("\"Aurora\"", "\"EffetDuFutur\"", 1).as_bytes()).unwrap();
        assert_eq!((r.profiles.len(), r.profiles[0].layers.len(), r.brightness, r.zones["kb"].x), (c.profiles.len(), n - 1, 0.4, 0.33));
        assert_eq!((&r.profiles[0].own, &r.rules, r.hotkeys), (&c.profiles[0].own, &c.rules, true));
        // un réglage abîmé reprend sa valeur de départ
        let r = rescue(good.replacen("\"fps\":30", "\"fps\":\"vite\"", 1).as_bytes()).unwrap();
        assert_eq!((r.fps, &r.profiles), (30, &c.profiles));
        // coupure de courant : fichier vide, tronqué ou rempli de zéros
        assert!(rescue(b"").is_none() && rescue(&good.as_bytes()[..good.len() / 2]).is_none() && rescue(&[0; 900]).is_none() && rescue(b"[]").is_none());
    }
    #[test]
    fn duree_d_inactivite_bornee() {
        let mut c = Config { idle_minutes: u32::MAX, ..Default::default() };
        c.normalize();
        assert!(c.idle_minutes.checked_mul(60_000).is_some());
    }
}
