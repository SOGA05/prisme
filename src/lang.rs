//! Langues de l'interface. Le français du code sert de clé ; un texte absent du tableau reste tel quel.
use crate::model::{Config, Lang};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

// chaque programme n'affiche du texte que depuis son fil principal
thread_local!(static LANG: Cell<usize> = const { Cell::new(0) });

fn index(l: Lang) -> usize {
    match l {
        Lang::Auto => match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff {
            0x0c => 0,
            0x0a => 2,
            0x07 => 3,
            0x16 => 4,
            _ => 1,
        },
        Lang::Fr => 0,
        Lang::En => 1,
        Lang::Es => 2,
        Lang::De => 3,
        Lang::Pt => 4,
    }
}
/// Choisit la langue du fil en cours ; sans appel, c'est le français.
pub fn set(l: Lang) {
    LANG.set(index(l));
}
fn current() -> usize {
    LANG.get()
}
fn pick(e: &'static Entry, lang: usize) -> &'static str {
    [e.0, e.1, e.2, e.3, e.4][lang]
}
fn find(s: &str) -> Option<&'static Entry> {
    static MAP: OnceLock<HashMap<&str, &Entry>> = OnceLock::new();
    MAP.get_or_init(|| TEXTS.iter().map(|e| (e.0, e)).collect()).get(s).copied()
}

pub fn tr(s: &str) -> &str {
    match current() {
        0 => s,
        l => find(s).map_or(s, |e| pick(e, l)),
    }
}
/// Texte à trous : chaque « {} » reçoit la valeur suivante, sans la traduire.
pub fn tf(s: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut a = args.iter();
    for (i, part) in tr(s).split("{}").enumerate() {
        if i > 0 {
            out += a.next().unwrap_or(&"");
        }
        out += part;
    }
    out
}
/// Traduit un message déjà composé en français, comme ceux qui viennent d'un autre programme.
pub fn msg(s: &str) -> String {
    let l = current();
    if l == 0 || s.is_empty() {
        return s.into();
    }
    if let Some(e) = find(s) {
        return pick(e, l).into();
    }
    // le modèle le plus précis l'emporte
    let best = TEXTS.iter().filter(|e| e.0.contains("{}")).filter_map(|e| Some((e.0.len(), e, holes(e.0, s)?))).max_by_key(|x| x.0);
    match best {
        Some((_, e, args)) => {
            let args: Vec<String> = args.into_iter().map(msg).collect();
            tf(e.0, &args.iter().map(String::as_str).collect::<Vec<_>>())
        }
        None => s.into(),
    }
}
/// Vrai si ce texte est déjà une traduction de la langue en cours.
pub fn known(s: &str) -> bool {
    TEXTS.iter().any(|e| pick(e, current()) == s)
}
/// Ce qui remplit les trous d'un modèle, s'il correspond au texte.
fn holes<'a>(model: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = model.split("{}");
    let mut rest = s.strip_prefix(parts.next()?)?;
    let parts: Vec<&str> = parts.collect();
    let mut out = vec![];
    for (i, p) in parts.iter().enumerate() {
        let at = if i + 1 == parts.len() { rest.len().checked_sub(p.len()).filter(|_| rest.ends_with(p))? } else { rest.find(p)? };
        out.push(&rest[..at]);
        rest = &rest[at + p.len()..];
    }
    // un trou vide, ou un modèle fait presque seulement de trous, ne prouve rien
    (out.iter().all(|a| !a.is_empty()) && model.len() > 2 * out.len() + 4).then_some(out)
}
/// Noms fournis par Prisme : ils suivent la langue tant que l'utilisateur ne les a pas changés.
const NAMES: &[&str] = &["Aurore", "Arc-en-ciel", "Braise", "Musique", "Ambiance écran", "Système", "Nuit étoilée", "Blanc fixe", "Mon profil", "Couleur fixe", "Charge CPU", "Mémoire", "Charge GPU"];
pub fn rename_known(c: &mut Config) {
    let new = |n: &str| NAMES.iter().find(|k| find(k).is_some_and(|e| (0..5).any(|l| pick(e, l) == n))).map(|k| tr(k).to_string());
    for i in 0..c.profiles.len() {
        c.profiles[i].layers.iter_mut().for_each(|l| if let Some(n) = new(&l.name) { l.name = n });
        let old = c.profiles[i].name.clone();
        let Some(n) = new(&old).filter(|n| !c.profiles.iter().any(|p| p.name == *n)) else { continue };
        c.rules.iter_mut().filter(|r| r.profile == old).for_each(|r| r.profile.clone_from(&n));
        if c.start_on == old {
            c.start_on.clone_from(&n);
        }
        if c.active == old {
            c.active.clone_from(&n);
        }
        c.profiles[i].name = n;
    }
}
/// Virgule décimale, sauf en anglais.
pub fn num(s: String) -> String {
    if current() == 1 { s } else { s.replace('.', ",") }
}
/// « sam. 26 déc. » dans la langue choisie.
pub fn date() -> String {
    use windows::core::w;
    use windows::Win32::Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS};
    let l = [w!("fr-FR"), w!("en-US"), w!("es-ES"), w!("de-DE"), w!("pt-BR")][current()];
    let f = if current() == 1 { w!("ddd, MMM d") } else { w!("ddd d MMM") };
    let mut b = [0u16; 64];
    let n = unsafe { GetDateFormatEx(l, ENUM_DATE_FORMATS_FLAGS(0), None, f, Some(&mut b), None) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

type Entry = (&'static str, &'static str, &'static str, &'static str, &'static str);
/// Français, anglais, espagnol, allemand, portugais.
#[rustfmt::skip]
const TEXTS: &[Entry] = &[
    // menu et barre du haut
    ("Éclairage", "Lighting", "Luces", "Licht", "Luzes"),
    ("Appareils", "Devices", "Equipos", "Geräte", "Aparelhos"),
    ("Écrans", "Screens", "Pantallas", "Displays", "Telas"),
    ("Réglages", "Settings", "Ajustes", "Optionen", "Ajustes"),
    ("Ce que Prisme consomme en ce moment : processeur et mémoire du moteur.", "What Prisme is using right now: processor and memory of the engine.", "Lo que Prisme consume ahora mismo: procesador y memoria del motor.", "Was Prisme gerade verbraucht: Prozessor und Speicher der Engine.", "O que o Prisme consome agora: processador e memória do motor."),
    ("Éteint : session verrouillée", "Off: session locked", "Apagado: sesión bloqueada", "Aus: Sitzung gesperrt", "Apagado: sessão bloqueada"),
    ("Éteint : PC inactif", "Off: PC idle", "Apagado: PC inactivo", "Aus: PC inaktiv", "Apagado: PC inativo"),
    ("Clavier introuvable", "Keyboard not found", "Teclado no encontrado", "Tastatur nicht gefunden", "Teclado não encontrado"),
    ("Carte mère introuvable", "Motherboard not found", "Placa base no encontrada", "Mainboard nicht gefunden", "Placa-mãe não encontrada"),
    ("Allumer ou éteindre toutes les LED", "Turn all LEDs on or off", "Encender o apagar todos los LED", "Alle LEDs ein- oder ausschalten", "Ligar ou desligar todos os LEDs"),
    ("Luminosité générale", "Overall brightness", "Brillo general", "Gesamthelligkeit", "Brilho geral"),
    ("Rétablir (Ctrl+Y)", "Redo (Ctrl+Y)", "Rehacer (Ctrl+Y)", "Wiederholen (Strg+Y)", "Refazer (Ctrl+Y)"),
    ("Annuler (Ctrl+Z)", "Undo (Ctrl+Z)", "Deshacer (Ctrl+Z)", "Rückgängig (Strg+Z)", "Desfazer (Ctrl+Z)"),
    ("Démarrer le moteur", "Start the engine", "Iniciar el motor", "Engine starten", "Iniciar o motor"),
    ("Moteur arrêté", "Engine stopped", "Motor detenido", "Engine gestoppt", "Motor parado"),
    ("Glisse un appareil pour le placer comme chez toi. Le point en bas à droite change sa taille.", "Drag a device to match your desk. The dot at the bottom right resizes it.", "Arrastra un equipo para colocarlo como en tu escritorio. El punto de abajo a la derecha cambia su tamaño.", "Zieh ein Gerät dorthin, wo es bei dir steht. Der Punkt unten rechts ändert die Größe.", "Arraste um aparelho para deixá-lo como na sua mesa. O ponto no canto inferior direito muda o tamanho."),
    // profils
    ("Profils", "Profiles", "Perfiles", "Profile", "Perfis"),
    ("Profil", "Profile", "Perfil", "Profil", "Perfil"),
    ("Nouveau profil", "New profile", "Nuevo perfil", "Neues Profil", "Novo perfil"),
    ("Affiché en ce moment par une règle d'application", "Currently shown by an app rule", "Mostrado ahora por una regla de aplicación", "Wird gerade durch eine App-Regel angezeigt", "Exibido agora por uma regra de aplicativo"),
    ("Renommer", "Rename", "Cambiar nombre", "Umbenennen", "Renomear"),
    ("Dupliquer", "Duplicate", "Duplicar", "Duplizieren", "Duplicar"),
    ("Copier pour partager", "Copy to share", "Copiar para compartir", "Zum Teilen kopieren", "Copiar para compartilhar"),
    ("Supprimer", "Delete", "Eliminar", "Löschen", "Excluir"),
    ("« {} » est copié : colle-le où tu veux", "“{}” is copied: paste it anywhere", "«{}» copiado: pégalo donde quieras", "„{}“ ist kopiert: füge es ein, wo du willst", "“{}” copiado: cole onde quiser"),
    ("Profil « {} » supprimé", "Profile “{}” deleted", "Perfil «{}» eliminado", "Profil „{}“ gelöscht", "Perfil “{}” excluído"),
    ("Nom du profil", "Profile name", "Nombre del perfil", "Profilname", "Nome do perfil"),
    ("Mon profil", "My profile", "Mi perfil", "Mein Profil", "Meu perfil"),
    ("Arc-en-ciel", "Rainbow", "Arcoíris", "Regenbogen", "Arco-íris"),
    ("Braise", "Embers", "Brasas", "Glut", "Brasa"),
    ("Musique", "Music", "Música", "Musik", "Música"),
    ("Système", "System", "Sistema", "System", "Sistema"),
    ("Nuit étoilée", "Starry night", "Noche estrellada", "Sternennacht", "Noite estrelada"),
    ("Blanc fixe", "Solid white", "Blanco fijo", "Weiß", "Branco fixo"),
    // moteur
    ("Moteur", "Engine", "Motor", "Engine", "Motor"),
    ("Le moteur est arrêté : tes LED ne reçoivent rien.", "The engine is stopped: your LEDs receive nothing.", "El motor está detenido: tus LED no reciben nada.", "Die Engine ist gestoppt: Deine LEDs empfangen nichts.", "O motor está parado: seus LEDs não recebem nada."),
    ("Carte mère", "Motherboard", "Placa base", "Mainboard", "Placa-mãe"),
    ("connecté", "connected", "conectado", "verbunden", "conectado"),
    ("introuvable", "not found", "no encontrado", "nicht gefunden", "não encontrado"),
    ("Coût du moteur", "Engine cost", "Consumo del motor", "Verbrauch der Engine", "Consumo do motor"),
    ("{} %, {} Mo", "{}%, {} MB", "{} %, {} MB", "{} %, {} MB", "{}%, {} MB"),
    ("{} Mo", "{} MB", "{} MB", "{} MB", "{} MB"),
    ("Mesuré en direct sur le moteur seul : part du processeur entier et mémoire privée.\nCette fenêtre ne consomme plus rien une fois fermée.\n{} images par seconde, {} µs de calcul par image.", "Measured live on the engine alone: share of the whole processor and private memory.\nThis window uses nothing once closed.\n{} frames per second, {} µs of computing per frame.", "Medido en directo solo en el motor: parte del procesador completo y memoria privada.\nEsta ventana no consume nada una vez cerrada.\n{} imágenes por segundo, {} µs de cálculo por imagen.", "Live nur an der Engine gemessen: Anteil am gesamten Prozessor und privater Speicher.\nDieses Fenster verbraucht nichts mehr, sobald es geschlossen ist.\n{} Bilder pro Sekunde, {} µs Rechenzeit pro Bild.", "Medido ao vivo só no motor: parte do processador inteiro e memória privada.\nEsta janela não consome nada depois de fechada.\n{} quadros por segundo, {} µs de cálculo por quadro."),
    ("Envoi", "Sending", "Envío", "Senden", "Envio"),
    ("clavier {} ms, carte mère {} ms", "keyboard {} ms, motherboard {} ms", "teclado {} ms, placa base {} ms", "Tastatur {} ms, Mainboard {} ms", "teclado {} ms, placa-mãe {} ms"),
    // calques
    ("Calques", "Layers", "Capas", "Ebenen", "Camadas"),
    ("Ajouter un effet", "Add an effect", "Añadir un efecto", "Effekt hinzufügen", "Adicionar um efeito"),
    ("Ce profil est vide : tes LED restent éteintes. Ajoute un effet pour commencer.", "This profile is empty: your LEDs stay off. Add an effect to get started.", "Este perfil está vacío: tus LED siguen apagados. Añade un efecto para empezar.", "Dieses Profil ist leer: Deine LEDs bleiben aus. Füge zum Start einen Effekt hinzu.", "Este perfil está vazio: seus LEDs ficam apagados. Adicione um efeito para começar."),
    ("Calque « {} » supprimé", "Layer “{}” deleted", "Capa «{}» eliminada", "Ebene „{}“ gelöscht", "Camada “{}” excluída"),
    ("Calque {}", "Layer {}", "Capa {}", "Ebene {}", "Camada {}"),
    ("{} à {}", "{} at {}", "{} al {}", "{} mit {}", "{} a {}"),
    ("Supprimer ce calque", "Delete this layer", "Eliminar esta capa", "Diese Ebene löschen", "Excluir esta camada"),
    ("Dupliquer ce calque", "Duplicate this layer", "Duplicar esta capa", "Diese Ebene duplizieren", "Duplicar esta camada"),
    ("Masquer ce calque", "Hide this layer", "Ocultar esta capa", "Diese Ebene ausblenden", "Ocultar esta camada"),
    ("Afficher ce calque", "Show this layer", "Mostrar esta capa", "Diese Ebene einblenden", "Mostrar esta camada"),
    ("Monter", "Move up", "Subir", "Nach oben", "Mover para cima"),
    ("Descendre", "Move down", "Bajar", "Nach unten", "Mover para baixo"),
    ("Changer d'effet", "Change effect", "Cambiar de efecto", "Effekt wechseln", "Trocar de efeito"),
    ("Changer", "Change", "Cambiar", "Wechseln", "Trocar"),
    ("Tout remplir", "Fill all", "Rellenar todo", "Alles füllen", "Preencher tudo"),
    ("Effacer", "Clear", "Borrar", "Leeren", "Limpar"),
    ("Clic gauche sur la scène : peindre. Clic droit : effacer.", "Left click on the stage: paint. Right click: erase.", "Clic izquierdo en la escena: pintar. Clic derecho: borrar.", "Linksklick auf die Szene: malen. Rechtsklick: löschen.", "Clique esquerdo na cena: pintar. Clique direito: apagar."),
    ("Script", "Script", "Script", "Skript", "Script"),
    ("Erreur, {}", "Error, {}", "Error, {}", "Fehler, {}", "Erro, {}"),
    ("Aide du langage", "Language help", "Ayuda del lenguaje", "Hilfe zur Sprache", "Ajuda da linguagem"),
    ("La dernière ligne donne la couleur. Les lignes précédentes définissent des variables : nom = valeur;", "The last line gives the color. The lines before it define variables: name = value;", "La última línea da el color. Las anteriores definen variables: nombre = valor;", "Die letzte Zeile liefert die Farbe. Die Zeilen davor legen Variablen fest: name = wert;", "A última linha dá a cor. As anteriores definem variáveis: nome = valor;"),
    ("Variables : {}", "Variables: {}", "Variables: {}", "Variablen: {}", "Variáveis: {}"),
    ("Couleurs : rgb(r, g, b), hsv(teinte, saturation, valeur), pal(position), screen(x, y)", "Colors: rgb(r, g, b), hsv(hue, saturation, value), pal(position), screen(x, y)", "Colores: rgb(r, g, b), hsv(tono, saturación, valor), pal(posición), screen(x, y)", "Farben: rgb(r, g, b), hsv(farbton, sättigung, wert), pal(position), screen(x, y)", "Cores: rgb(r, g, b), hsv(matiz, saturação, valor), pal(posição), screen(x, y)"),
    ("Calcul : sin cos tan abs floor fract sqrt exp sat rand min max mod pow step atan length noise mix clamp smooth band, if(condition, oui, non)", "Math: sin cos tan abs floor fract sqrt exp sat rand min max mod pow step atan length noise mix clamp smooth band, if(condition, yes, no)", "Cálculo: sin cos tan abs floor fract sqrt exp sat rand min max mod pow step atan length noise mix clamp smooth band, if(condición, sí, no)", "Rechnen: sin cos tan abs floor fract sqrt exp sat rand min max mod pow step atan length noise mix clamp smooth band, if(bedingung, ja, nein)", "Cálculo: sin cos tan abs floor fract sqrt exp sat rand min max mod pow step atan length noise mix clamp smooth band, if(condição, sim, não)"),
    ("Définis « alpha » pour rendre le calque transparent par endroits.", "Set “alpha” to make parts of the layer transparent.", "Define «alpha» para que la capa sea transparente en algunas zonas.", "Setze „alpha“, um die Ebene stellenweise transparent zu machen.", "Defina “alpha” para deixar partes da camada transparentes."),
    ("Vitesse", "Speed", "Velocidad", "Tempo", "Velocidade"),
    ("Échelle", "Scale", "Escala", "Skalierung", "Escala"),
    ("Angle", "Angle", "Ángulo", "Winkel", "Ângulo"),
    ("Aller-retour", "Back and forth", "Ida y vuelta", "Hin und her", "Ida e volta"),
    ("Glisse le cercle sur la scène pour déplacer le centre.", "Drag the circle on the stage to move the center.", "Arrastra el círculo en la escena para mover el centro.", "Zieh den Kreis in der Szene, um die Mitte zu verschieben.", "Arraste o círculo na cena para mover o centro."),
    ("Mesure affichée", "Displayed reading", "Medida mostrada", "Angezeigter Messwert", "Medida exibida"),
    ("Réaction", "Reaction", "Reacción", "Reaktion", "Reação"),
    ("Mesure", "Reading", "Medida", "Messwert", "Medida"),
    ("Réagit à", "Reacts to", "Reacciona a", "Reagiert auf", "Reage a"),
    ("Niveau actuel", "Current level", "Nivel actual", "Aktueller Pegel", "Nível atual"),
    ("Agit sur", "Affects", "Actúa sobre", "Wirkt auf", "Age sobre"),
    ("Intensité", "Intensity", "Intensidad", "Intensität", "Intensidade"),
    ("Plus de réglages", "More settings", "Más ajustes", "Mehr Optionen", "Mais ajustes"),
    ("Nom", "Name", "Nombre", "Name", "Nome"),
    ("Mélange", "Blending", "Fusión", "Mischmodus", "Mesclagem"),
    ("Opacité", "Opacity", "Opacidad", "Deckkraft", "Opacidade"),
    ("Zones éclairées", "Lit zones", "Zonas iluminadas", "Beleuchtete Zonen", "Zonas iluminadas"),
    ("Répéter l'effet sur chaque zone", "Repeat the effect on each zone", "Repetir el efecto en cada zona", "Effekt in jeder Zone wiederholen", "Repetir o efeito em cada zona"),
    // effets
    ("Couleur unie", "Solid color", "Color liso", "Einfarbig", "Cor sólida"),
    ("Dégradé", "Gradient", "Degradado", "Verlauf", "Degradê"),
    ("Respiration", "Breathing", "Respiración", "Atmen", "Respiração"),
    ("Vague", "Wave", "Ola", "Welle", "Onda"),
    ("Cercles", "Circles", "Círculos", "Kreise", "Círculos"),
    ("Spirale", "Spiral", "Espiral", "Spirale", "Espiral"),
    ("Plasma", "Plasma", "Plasma", "Plasma", "Plasma"),
    ("Aurore", "Aurora", "Aurora", "Polarlicht", "Aurora"),
    ("Feu", "Fire", "Fuego", "Feuer", "Fogo"),
    ("Étoiles", "Stars", "Estrellas", "Sterne", "Estrelas"),
    ("Pluie", "Rain", "Lluvia", "Regen", "Chuva"),
    ("Comète", "Comet", "Cometa", "Komet", "Cometa"),
    ("Météores", "Meteors", "Meteoros", "Meteore", "Meteoros"),
    ("Marée lumineuse", "Luminous Tide", "Marea luminosa", "Leuchtende Flut", "Maré luminosa"),
    ("Empilement", "Stacking", "Apilado", "Stapeln", "Empilhamento"),
    ("Reflets d'eau", "Water", "Reflejos de agua", "Wasser", "Reflexos de água"),
    ("Ressort", "Spring", "Muelle", "Feder", "Mola"),
    ("Flux lumineux", "Glow Stream", "Flujo luminoso", "Lichtstrom", "Fluxo luminoso"),
    ("Orage", "Storm", "Tormenta", "Gewitter", "Tempestade"),
    ("Scintillement", "Sparkle", "Centelleo", "Funkeln", "Cintilação"),
    ("Longueur du dégradé", "Gradient length", "Longitud del degradado", "Länge des Verlaufs", "Comprimento do degradê"),
    ("Reflux", "Ebb", "Reflujo", "Rückzug", "Refluxo"),
    ("Éclat", "Shine", "Brillo", "Glanz", "Brilho"),
    ("Fréquence", "Frequency", "Frecuencia", "Häufigkeit", "Frequência"),
    ("Avec son logiciel interne d'origine, ce clavier n'accepte qu'une couleur pour toutes les touches : elle suit le centre de l'effet.", "With its original firmware, this keyboard accepts only one color for all keys: it follows the center of the effect.", "Con su firmware original, este teclado solo acepta un color para todas las teclas: sigue el centro del efecto.", "Mit der Original-Firmware nimmt diese Tastatur nur eine Farbe für alle Tasten an: Sie folgt der Mitte des Effekts.", "Com o firmware original, este teclado aceita só uma cor para todas as teclas: ela segue o centro do efeito."),
    ("Stroboscope", "Strobe", "Estroboscopio", "Stroboskop", "Estroboscópio"),
    ("Touches lumineuses", "Glowing keys", "Teclas luminosas", "Leuchtende Tasten", "Teclas luminosas"),
    ("Ondes de frappe", "Key ripples", "Ondas al teclear", "Tastenwellen", "Ondas ao digitar"),
    ("Carte de chaleur", "Heatmap", "Mapa de calor", "Heatmap", "Mapa de calor"),
    ("Spectre audio", "Audio spectrum", "Espectro de audio", "Audiospektrum", "Espectro de áudio"),
    ("Pulsation audio", "Audio pulse", "Pulso de audio", "Audiopuls", "Pulso de áudio"),
    ("Ambiance écran", "Screen ambience", "Ambiente de pantalla", "Bildschirmlicht", "Ambiente da tela"),
    ("Jauge système", "System gauge", "Indicador del sistema", "Systemanzeige", "Medidor do sistema"),
    ("Peinture par LED", "Paint by LED", "Pintar LED a LED", "LEDs bemalen", "Pintar LED por LED"),
    ("Couleurs", "Colors", "Colores", "Farben", "Cores"),
    ("Mouvement", "Motion", "Movimiento", "Bewegung", "Movimento"),
    ("Réagit à tes touches", "Reacts to your keys", "Reacciona a tus teclas", "Reagiert auf deine Tasten", "Reage às suas teclas"),
    ("Réagit au son, à l'écran et au PC", "Reacts to sound, screen and PC", "Reacciona al sonido, la pantalla y el PC", "Reagiert auf Ton, Bild und PC", "Reage ao som, à tela e ao PC"),
    ("À écrire soi-même", "Write your own", "Escríbelo tú mismo", "Selbst schreiben", "Escreva o seu"),
    ("Normal", "Normal", "Normal", "Normal", "Normal"),
    ("Addition", "Add", "Suma", "Addieren", "Adição"),
    ("Superposition claire", "Screen", "Trama", "Negativ multiplizieren", "Divisão"),
    ("Multiplication", "Multiply", "Multiplicar", "Multiplizieren", "Multiplicação"),
    ("Plus clair", "Lighten", "Aclarar", "Aufhellen", "Clarear"),
    ("Soustraction", "Subtract", "Restar", "Subtrahieren", "Subtração"),
    ("Incrustation", "Overlay", "Superponer", "Überlagern", "Sobrepor"),
    ("Masque", "Mask", "Máscara", "Maske", "Máscara"),
    ("Aucun", "None", "Nada", "Nichts", "Nenhum"),
    ("Volume audio", "Audio volume", "Volumen de audio", "Lautstärke", "Volume do áudio"),
    ("Basses", "Bass", "Graves", "Bässe", "Graves"),
    ("Médiums", "Mids", "Medios", "Mitten", "Médios"),
    ("Aigus", "Treble", "Agudos", "Höhen", "Agudos"),
    ("Charge CPU", "CPU load", "Carga de CPU", "CPU-Last", "Carga da CPU"),
    ("Mémoire", "Memory", "Memoria", "Speicher", "Memória"),
    ("Charge GPU", "GPU load", "Carga de GPU", "GPU-Last", "Carga da GPU"),
    ("Température GPU", "GPU temperature", "Temperatura de GPU", "GPU-Temperatur", "Temperatura da GPU"),
    ("Vitesse de frappe", "Typing speed", "Velocidad al teclear", "Tipptempo", "Velocidade de digitação"),
    ("Teinte de la palette", "Palette hue", "Tono de la paleta", "Farbton der Palette", "Matiz da paleta"),
    ("Fixe", "Solid", "Fijo", "Fest", "Fixo"),
    ("Respire", "Breathes", "Respira", "Atmet", "Respira"),
    ("À la frappe", "On key press", "Al pulsar", "Beim Tippen", "Ao digitar"),
    ("Minimum", "Minimum", "Mínimo", "Minimum", "Mínimo"),
    ("Netteté", "Sharpness", "Nitidez", "Schärfe", "Nitidez"),
    ("Bras", "Arms", "Brazos", "Arme", "Braços"),
    ("Torsion", "Twist", "Torsión", "Drehung", "Torção"),
    ("Hauteur", "Height", "Altura", "Höhe", "Altura"),
    ("Turbulence", "Turbulence", "Turbulencia", "Turbulenz", "Turbulência"),
    ("Densité", "Density", "Densidad", "Dichte", "Densidade"),
    ("Traînée", "Trail", "Estela", "Schweif", "Rastro"),
    ("Longueur", "Length", "Longitud", "Länge", "Comprimento"),
    ("Durée allumée", "Time lit", "Tiempo encendido", "Leuchtdauer", "Tempo aceso"),
    ("Durée", "Duration", "Duración", "Dauer", "Duração"),
    ("Étendue", "Spread", "Alcance", "Ausdehnung", "Alcance"),
    ("Épaisseur", "Thickness", "Grosor", "Dicke", "Espessura"),
    ("Sensibilité", "Sensitivity", "Sensibilidad", "Empfindlichkeit", "Sensibilidade"),
    ("Fond", "Background", "Fondo", "Hintergrund", "Fundo"),
    ("Saturation", "Saturation", "Saturación", "Sättigung", "Saturação"),
    ("Lissage", "Smoothing", "Suavizado", "Glättung", "Suavização"),
    // palettes
    ("Coucher de soleil", "Sunset", "Atardecer", "Sonnenuntergang", "Pôr do sol"),
    ("Océan", "Ocean", "Océano", "Ozean", "Oceano"),
    ("Forêt", "Forest", "Bosque", "Wald", "Floresta"),
    ("Lave", "Lava", "Lava", "Lava", "Lava"),
    ("Glace", "Ice", "Hielo", "Eis", "Gelo"),
    ("Néon", "Neon", "Neón", "Neon", "Neon"),
    ("Cerisier", "Cherry blossom", "Cerezo", "Kirschblüte", "Cerejeira"),
    ("Couleur {}", "Color {}", "Color {}", "Farbe {}", "Cor {}"),
    ("Clic : ajouter une couleur. Glisser un repère : le déplacer. Clic droit : le supprimer.", "Click: add a color. Drag a marker: move it. Right click: remove it.", "Clic: añadir un color. Arrastrar una marca: moverla. Clic derecho: quitarla.", "Klick: Farbe hinzufügen. Marke ziehen: verschieben. Rechtsklick: entfernen.", "Clique: adicionar uma cor. Arrastar um marcador: movê-lo. Clique direito: removê-lo."),
    ("Code couleur", "Color code", "Código de color", "Farbcode", "Código da cor"),
    ("Palettes", "Palettes", "Paletas", "Paletten", "Paletas"),
    ("Inverser", "Reverse", "Invertir", "Umkehren", "Inverter"),
    // appareils
    ("Aucun appareil à éclairer", "No device to light", "Ningún equipo que iluminar", "Kein Gerät zum Beleuchten", "Nenhum aparelho para iluminar"),
    ("Voir les appareils", "See devices", "Ver los equipos", "Geräte ansehen", "Ver aparelhos"),
    ("Bande D_LED1", "Strip D_LED1", "Tira D_LED1", "Streifen D_LED1", "Fita D_LED1"),
    ("Bande D_LED2", "Strip D_LED2", "Tira D_LED2", "Streifen D_LED2", "Fita D_LED2"),
    ("Connecteur LED_C1", "Header LED_C1", "Conector LED_C1", "Anschluss LED_C1", "Conector LED_C1"),
    ("Connecteur LED_C2", "Header LED_C2", "Conector LED_C2", "Anschluss LED_C2", "Conector LED_C2"),
    ("Ventirad LED_CPU", "CPU cooler LED_CPU", "Disipador LED_CPU", "CPU-Kühler LED_CPU", "Cooler LED_CPU"),
    ("« {} » est retiré", "“{}” is removed", "«{}» se ha quitado", "„{}“ wurde entfernt", "“{}” foi removido"),
    ("Connecté. Choisis ce que tu veux éclairer ci-dessus.", "Connected. Choose what to light above.", "Conectado. Elige arriba lo que quieres iluminar.", "Verbunden. Wähle oben, was leuchten soll.", "Conectado. Escolha acima o que quer iluminar."),
    ("Me demander", "Ask me", "Preguntarme", "Mich fragen", "Perguntar"),
    ("Toujours les fermer", "Always close them", "Cerrarlos siempre", "Immer schließen", "Sempre fechar"),
    ("Les laisser ouverts", "Leave them open", "Dejarlos abiertos", "Offen lassen", "Deixar abertos"),
    ("Autres logiciels RGB", "Other RGB apps", "Otros programas RGB", "Andere RGB-Programme", "Outros programas RGB"),
    ("Recherche de ton matériel...", "Looking for your hardware...", "Buscando tu hardware...", "Deine Hardware wird gesucht...", "Procurando seu hardware..."),
    ("OpenRGB n'est pas prêt", "OpenRGB is not ready", "OpenRGB no está listo", "OpenRGB ist nicht bereit", "O OpenRGB não está pronto"),
    ("Clic gauche : peindre. Clic droit : effacer. Glisse pour en faire plusieurs d'un coup.", "Left click: paint. Right click: erase. Drag to do several at once.", "Clic izquierdo: pintar. Clic derecho: borrar. Arrastra para hacer varios a la vez.", "Linksklick: malen. Rechtsklick: löschen. Ziehen, um mehrere auf einmal zu färben.", "Clique esquerdo: pintar. Clique direito: apagar. Arraste para fazer vários de uma vez."),
    ("La plupart des appareils passent par OpenRGB, un logiciel gratuit que Prisme installe et lance pour toi.", "Most devices work through OpenRGB, a free app that Prisme installs and runs for you.", "La mayoría de los equipos funcionan con OpenRGB, un programa gratuito que Prisme instala y abre por ti.", "Die meisten Geräte laufen über OpenRGB, ein kostenloses Programm, das Prisme für dich installiert und startet.", "A maioria dos aparelhos funciona pelo OpenRGB, um programa gratuito que o Prisme instala e abre para você."),
    ("Combien de LED ?", "How many LEDs?", "¿Cuántos LED?", "Wie viele LEDs?", "Quantos LEDs?"),
    ("LED branchées", "LEDs connected", "LED conectados", "Angeschlossene LEDs", "LEDs conectados"),
    ("Indique combien de LED sont branchées sur cette prise. C'est souvent écrit dans la notice du ventilateur ou de la bande.", "Enter how many LEDs are plugged into this header. The fan or strip manual often says.", "Indica cuántos LED hay en este conector. Suele ponerlo en el manual del ventilador o de la tira.", "Gib an, wie viele LEDs an diesem Anschluss hängen. Oft steht es in der Anleitung des Lüfters oder Streifens.", "Informe quantos LEDs estão ligados neste conector. Costuma estar no manual da ventoinha ou da fita."),
    ("Personnaliser", "Customize", "Personalizar", "Anpassen", "Personalizar"),
    ("Un autre logiciel pilote sans doute les mêmes LED.", "Another app is probably controlling the same LEDs.", "Seguramente otro programa controla los mismos LED.", "Wahrscheinlich steuert ein anderes Programm dieselben LEDs.", "Provavelmente outro programa controla os mesmos LEDs."),
    ("Chercher les autres logiciels RGB", "Look for other RGB apps", "Buscar otros programas RGB", "Andere RGB-Programme suchen", "Procurar outros programas RGB"),
    ("Aucun autre logiciel RGB n'est ouvert", "No other RGB app is open", "No hay otro programa RGB abierto", "Kein anderes RGB-Programm ist geöffnet", "Nenhum outro programa RGB está aberto"),
    ("Fermés : {}", "Closed: {}", "Cerrados: {}", "Geschlossen: {}", "Fechados: {}"),
    ("{} est fermé", "{} is closed", "{} está cerrado", "{} ist geschlossen", "{} foi fechado"),
    ("Toujours ouvert : quitte-le par son icône près de l'horloge", "Still open: quit it from its icon near the clock", "Sigue abierto: ciérralo desde su icono junto al reloj", "Noch geöffnet: Beende es über sein Symbol neben der Uhr", "Ainda aberto: feche pelo ícone perto do relógio"),
    ("D'autres logiciels RGB sont ouverts", "Other RGB apps are open", "Hay otros programas RGB abiertos", "Andere RGB-Programme sind geöffnet", "Outros programas RGB estão abertos"),
    ("Un autre logiciel RGB est ouvert", "Another RGB app is open", "Hay otro programa RGB abierto", "Ein anderes RGB-Programm ist geöffnet", "Outro programa RGB está aberto"),
    ("Windows demande ton accord pour fermer ce qui reste. Rien n'est désinstallé : tout revient au prochain démarrage du PC.", "Windows will ask for your permission to close what is left. Nothing is uninstalled: everything comes back when the PC restarts.", "Windows te pedirá permiso para cerrar lo que queda. No se desinstala nada: todo vuelve al reiniciar el PC.", "Windows fragt dich, ob der Rest geschlossen werden darf. Nichts wird deinstalliert: Nach dem Neustart ist alles wieder da.", "O Windows pedirá sua permissão para fechar o que resta. Nada é desinstalado: tudo volta ao reiniciar o PC."),
    ("À plusieurs sur les mêmes LED, les couleurs se battent et des appareils peuvent rester introuvables. Rien n'est désinstallé.", "When several apps share the same LEDs, colors fight and some devices may not be found. Nothing is uninstalled.", "Si varios programas comparten los LED, los colores se pelean y algunos equipos pueden no aparecer. No se desinstala nada.", "Teilen sich mehrere Programme dieselben LEDs, flackern die Farben und Geräte werden eventuell nicht gefunden. Nichts wird deinstalliert.", "Com vários programas nos mesmos LEDs, as cores brigam e alguns aparelhos podem não aparecer. Nada é desinstalado."),
    ("Gère aussi tes macros et tes boutons : ils s'arrêtent avec lui.", "Also runs your macros and buttons: they stop with it.", "También gestiona tus macros y botones: se paran con él.", "Steuert auch deine Makros und Tasten: Sie enden mit ihm.", "Também cuida das suas macros e botões: eles param junto."),
    ("Gère aussi tes ventilateurs ou ta pompe : garde-le ouvert si tu y as réglé des vitesses.", "Also runs your fans or pump: keep it open if you set speeds in it.", "También gestiona tus ventiladores o tu bomba: déjalo abierto si has ajustado velocidades en él.", "Steuert auch deine Lüfter oder Pumpe: Lass es offen, wenn du dort Drehzahlen eingestellt hast.", "Também cuida das ventoinhas ou da bomba: deixe aberto se você ajustou velocidades nele."),
    ("Ne plus demander", "Don't ask again", "No volver a preguntar", "Nicht mehr fragen", "Não perguntar de novo"),
    ("Fermeture en cours...", "Closing...", "Cerrando...", "Wird geschlossen...", "Fechando..."),
    ("Fermer en administrateur", "Close as administrator", "Cerrar como administrador", "Als Administrator schließen", "Fechar como administrador"),
    ("Laisser ouvert", "Leave open", "Dejar abierto", "Offen lassen", "Deixar aberto"),
    ("Autres appareils (OpenRGB)", "Other devices (OpenRGB)", "Otros equipos (OpenRGB)", "Andere Geräte (OpenRGB)", "Outros aparelhos (OpenRGB)"),
    ("Téléchargement d'OpenRGB...", "Downloading OpenRGB...", "Descargando OpenRGB...", "OpenRGB wird heruntergeladen...", "Baixando o OpenRGB..."),
    ("Cartes mères MSI, ASUS, ASRock..., cartes graphiques, ventilateurs, souris et autres claviers. Prisme les pilote par OpenRGB, un logiciel libre et gratuit.", "MSI, ASUS, ASRock... motherboards, graphics cards, fans, mice and other keyboards. Prisme controls them through OpenRGB, a free and open source app.", "Placas base MSI, ASUS, ASRock..., tarjetas gráficas, ventiladores, ratones y otros teclados. Prisme los controla con OpenRGB, un programa libre y gratuito.", "Mainboards von MSI, ASUS, ASRock..., Grafikkarten, Lüfter, Mäuse und andere Tastaturen. Prisme steuert sie über OpenRGB, ein freies und kostenloses Programm.", "Placas-mãe MSI, ASUS, ASRock..., placas de vídeo, ventoinhas, mouses e outros teclados. O Prisme controla tudo pelo OpenRGB, um programa livre e gratuito."),
    ("OpenRGB est lancé, mais il ne reconnaît aucun appareil sur ce PC.", "OpenRGB is running, but it recognizes no device on this PC.", "OpenRGB está en marcha, pero no reconoce ningún equipo en este PC.", "OpenRGB läuft, erkennt aber kein Gerät an diesem PC.", "O OpenRGB está aberto, mas não reconhece nenhum aparelho neste PC."),
    ("Installer OpenRGB (22 Mo)", "Install OpenRGB (22 MB)", "Instalar OpenRGB (22 MB)", "OpenRGB installieren (22 MB)", "Instalar o OpenRGB (22 MB)"),
    ("OpenRGB est installé", "OpenRGB is installed", "OpenRGB está instalado", "OpenRGB ist installiert", "OpenRGB instalado"),
    ("OpenRGB est déjà ouvert, mais son serveur est arrêté. Ferme-le pour que Prisme s'en charge, ou clique sur « Start Server » dans son onglet « SDK Server ».", "OpenRGB is already open, but its server is stopped. Close it and Prisme will take care of it, or click “Start Server” in its “SDK Server” tab.", "OpenRGB ya está abierto, pero su servidor está parado. Ciérralo y Prisme se encargará, o haz clic en «Start Server» en su pestaña «SDK Server».", "OpenRGB ist schon geöffnet, aber sein Server ist gestoppt. Schließe es, dann übernimmt Prisme, oder klicke im Tab „SDK Server“ auf „Start Server“.", "O OpenRGB já está aberto, mas o servidor está parado. Feche-o e o Prisme cuida disso, ou clique em “Start Server” na aba “SDK Server”."),
    ("Un autre logiciel RGB est ouvert : OpenRGB risque de ne pas voir ton matériel.", "Another RGB app is open: OpenRGB may not see your hardware.", "Hay otro programa RGB abierto: OpenRGB podría no ver tu hardware.", "Ein anderes RGB-Programm ist geöffnet: OpenRGB findet deine Hardware vielleicht nicht.", "Outro programa RGB está aberto: o OpenRGB pode não ver seu hardware."),
    ("Voir lequel", "See which one", "Ver cuál", "Anzeigen, welches", "Ver qual"),
    ("Lancer quand même", "Start anyway", "Abrir de todos modos", "Trotzdem starten", "Abrir mesmo assim"),
    ("Il manque un composant gratuit de Microsoft (Visual C++). Installe-le, Prisme fera le reste.", "A free Microsoft component is missing (Visual C++). Install it and Prisme will do the rest.", "Falta un componente gratuito de Microsoft (Visual C++). Instálalo y Prisme hará el resto.", "Es fehlt eine kostenlose Komponente von Microsoft (Visual C++). Installiere sie, Prisme erledigt den Rest.", "Falta um componente gratuito da Microsoft (Visual C++). Instale-o e o Prisme faz o resto."),
    ("Télécharger chez Microsoft", "Download from Microsoft", "Descargar de Microsoft", "Bei Microsoft herunterladen", "Baixar da Microsoft"),
    ("OpenRGB s'est arrêté tout seul. Prisme va réessayer.", "OpenRGB stopped by itself. Prisme will try again.", "OpenRGB se ha cerrado solo. Prisme volverá a intentarlo.", "OpenRGB hat sich selbst beendet. Prisme versucht es erneut.", "O OpenRGB parou sozinho. O Prisme vai tentar de novo."),
    ("Un appareil manque ?", "Is a device missing?", "¿Falta algún equipo?", "Fehlt ein Gerät?", "Falta algum aparelho?"),
    ("La mémoire et certaines cartes mères demandent plus de droits : installe PawnIO, ouvre toi-même OpenRGB en administrateur, puis clique sur « Start Server ». Prisme s'y connecte tout seul.", "Memory and some motherboards need more rights: install PawnIO, open OpenRGB yourself as administrator, then click “Start Server”. Prisme connects on its own.", "La memoria y algunas placas base necesitan más permisos: instala PawnIO, abre tú mismo OpenRGB como administrador y haz clic en «Start Server». Prisme se conecta solo.", "Speicher und manche Mainboards brauchen mehr Rechte: Installiere PawnIO, öffne OpenRGB selbst als Administrator und klicke auf „Start Server“. Prisme verbindet sich von allein.", "A memória e algumas placas-mãe exigem mais permissões: instale o PawnIO, abra você mesmo o OpenRGB como administrador e clique em “Start Server”. O Prisme se conecta sozinho."),
    ("OpenRGB ne connaît pas tous les modèles : la liste est sur son site.", "OpenRGB does not know every model: the list is on its website.", "OpenRGB no conoce todos los modelos: la lista está en su sitio.", "OpenRGB kennt nicht jedes Modell: Die Liste steht auf seiner Website.", "O OpenRGB não conhece todos os modelos: a lista está no site dele."),
    ("Site de PawnIO", "PawnIO website", "Sitio de PawnIO", "PawnIO-Website", "Site do PawnIO"),
    ("Impossible d'écrire dans le dossier de Prisme.", "Cannot write to the Prisme folder.", "No se puede escribir en la carpeta de Prisme.", "Der Prisme-Ordner ist nicht beschreibbar.", "Não é possível gravar na pasta do Prisme."),
    ("Le téléchargement n'a pas pu démarrer.", "The download could not start.", "No se pudo iniciar la descarga.", "Der Download konnte nicht starten.", "O download não pôde começar."),
    ("Le téléchargement a échoué. Vérifie ta connexion à Internet.", "The download failed. Check your Internet connection.", "La descarga ha fallado. Comprueba tu conexión a Internet.", "Der Download ist fehlgeschlagen. Prüfe deine Internetverbindung.", "O download falhou. Verifique sua conexão com a Internet."),
    ("Le fichier téléchargé est illisible.", "The downloaded file cannot be read.", "No se puede leer el archivo descargado.", "Die heruntergeladene Datei ist nicht lesbar.", "O arquivo baixado não pode ser lido."),
    ("Le fichier téléchargé n'est pas celui attendu : rien n'a été installé.", "The downloaded file is not the expected one: nothing was installed.", "El archivo descargado no es el esperado: no se ha instalado nada.", "Die heruntergeladene Datei ist nicht die erwartete: Es wurde nichts installiert.", "O arquivo baixado não é o esperado: nada foi instalado."),
    ("OpenRGB n'a pas pu être installé.", "OpenRGB could not be installed.", "No se pudo instalar OpenRGB.", "OpenRGB konnte nicht installiert werden.", "O OpenRGB não pôde ser instalado."),
    ("Retour aux appareils", "Back to devices", "Volver a los equipos", "Zurück zu den Geräten", "Voltar aos aparelhos"),
    ("Réglé pour le profil « {} ».", "Set for the “{}” profile.", "Ajustado para el perfil «{}».", "Gilt für das Profil „{}“.", "Ajustado para o perfil “{}”."),
    ("Touche par touche", "Key by key", "Tecla por tecla", "Taste für Taste", "Tecla por tecla"),
    ("LED par LED", "LED by LED", "LED por LED", "LED für LED", "LED por LED"),
    ("La touche s'allume dans cette couleur quand tu appuies dessus.", "The key lights up in this color when you press it.", "La tecla se enciende en este color cuando la pulsas.", "Die Taste leuchtet in dieser Farbe, wenn du sie drückst.", "A tecla acende nesta cor quando você a pressiona."),
    ("Tout peindre", "Paint all", "Pintar todo", "Alles färben", "Pintar tudo"),
    ("Tout effacer", "Clear all", "Borrar todo", "Alles löschen", "Apagar tudo"),
    ("Peins sur l'appareil, à gauche. Ce que tu ne peins pas suit le profil.", "Paint on the device, on the left. Whatever you don't paint follows the profile.", "Pinta sobre el equipo, a la izquierda. Lo que no pintes sigue el perfil.", "Male links auf dem Gerät. Was du nicht färbst, folgt dem Profil.", "Pinte no aparelho, à esquerda. O que você não pintar segue o perfil."),
    ("Effet de cet appareil", "Effect of this device", "Efecto de este equipo", "Effekt dieses Geräts", "Efeito deste aparelho"),
    ("Un effet rien que pour lui", "Its own effect", "Un efecto solo para él", "Ein eigener Effekt", "Um efeito só para ele"),
    ("Sinon, il suit les effets du profil comme les autres.", "Otherwise it follows the profile's effects like the others.", "Si no, sigue los efectos del perfil como los demás.", "Sonst folgt es den Effekten des Profils wie die anderen.", "Senão, ele segue os efeitos do perfil como os outros."),
    ("Effet", "Effect", "Efecto", "Effekt", "Efeito"),
    ("Site d'OpenRGB", "OpenRGB website", "Sitio de OpenRGB", "OpenRGB-Website", "Site do OpenRGB"),
    ("Pris en charge, mais non détecté", "Supported, but not detected", "Compatible, pero no detectado", "Unterstützt, aber nicht erkannt", "Compatível, mas não detectado"),
    ("Les couleurs sautent ?", "Colors flickering?", "¿Los colores parpadean?", "Farben springen?", "As cores piscam?"),
    ("Hors ligne", "Offline", "Sin conexión", "Offline", "Off-line"),
    ("Retirer", "Remove", "Quitar", "Entfernen", "Remover"),
    ("Luminosité", "Brightness", "Brillo", "Helligkeit", "Brilho"),
    ("Régler", "Adjust", "Ajustar", "Anpassen", "Ajustar"),
    ("Nombre de LED", "Number of LEDs", "Número de LED", "Anzahl der LEDs", "Número de LEDs"),
    ("Sens inversé", "Reversed direction", "Sentido inverso", "Umgekehrte Richtung", "Sentido invertido"),
    ("Disposition", "Layout", "Distribución", "Layout", "Layout"),
    ("Gamma", "Gamma", "Gamma", "Gamma", "Gama"),
    ("Rouge", "Red", "Rojo", "Rot", "Vermelho"),
    ("Vert", "Green", "Verde", "Grün", "Verde"),
    ("Bleu", "Blue", "Azul", "Blau", "Azul"),
    // réglages
    ("Démarrage et énergie", "Startup and power", "Inicio y energía", "Start und Energie", "Inicialização e energia"),
    ("Lancer Prisme avec Windows", "Start Prisme with Windows", "Iniciar Prisme con Windows", "Prisme mit Windows starten", "Iniciar o Prisme com o Windows"),
    ("Éteindre si la session est verrouillée", "Turn off when the session is locked", "Apagar si la sesión está bloqueada", "Ausschalten, wenn die Sitzung gesperrt ist", "Apagar quando a sessão estiver bloqueada"),
    ("Éteindre si le PC est inactif", "Turn off when the PC is idle", "Apagar si el PC está inactivo", "Ausschalten, wenn der PC inaktiv ist", "Apagar quando o PC estiver inativo"),
    ("jamais", "never", "nunca", "nie", "nunca"),
    ("Affichage", "Display", "Visualización", "Anzeige", "Exibição"),
    ("Langue", "Language", "Idioma", "Sprache", "Idioma"),
    ("Automatique", "Automatic", "Automático", "Automatisch", "Automático"),
    ("Images par seconde", "Frames per second", "Imágenes por segundo", "Bilder pro Sekunde", "Quadros por segundo"),
    ("Fondu entre deux profils", "Fade between profiles", "Fundido entre perfiles", "Überblendung zwischen Profilen", "Transição entre perfis"),
    ("Animations de cette fenêtre", "Animations in this window", "Animaciones de esta ventana", "Animationen in diesem Fenster", "Animações desta janela"),
    ("Raccourcis", "Shortcuts", "Atajos", "Tastenkürzel", "Atalhos"),
    ("Raccourcis clavier globaux", "Global keyboard shortcuts", "Atajos de teclado globales", "Globale Tastenkürzel", "Atalhos de teclado globais"),
    ("Ctrl+Alt+Page suiv. ou Page préc. change de profil, Ctrl+Alt+Fin allume ou éteint.", "Ctrl+Alt+Page Down or Page Up switches profile, Ctrl+Alt+End turns the lights on or off.", "Ctrl+Alt+Av Pág o Re Pág cambia de perfil, Ctrl+Alt+Fin enciende o apaga.", "Strg+Alt+Bild ab oder Bild auf wechselt das Profil, Strg+Alt+Ende schaltet ein oder aus.", "Ctrl+Alt+Page Down ou Page Up troca de perfil, Ctrl+Alt+End liga ou desliga."),
    ("Dans cette fenêtre : Ctrl+Z annule, Ctrl+Y rétablit, F2 renomme un profil, Alt+↑ et Alt+↓ déplacent un calque.", "In this window: Ctrl+Z undoes, Ctrl+Y redoes, F2 renames a profile, Alt+↑ and Alt+↓ move a layer.", "En esta ventana: Ctrl+Z deshace, Ctrl+Y rehace, F2 cambia el nombre de un perfil, Alt+↑ y Alt+↓ mueven una capa.", "In diesem Fenster: Strg+Z macht rückgängig, Strg+Y wiederholt, F2 benennt ein Profil um, Alt+↑ und Alt+↓ verschieben eine Ebene.", "Nesta janela: Ctrl+Z desfaz, Ctrl+Y refaz, F2 renomeia um perfil, Alt+↑ e Alt+↓ movem uma camada."),
    ("Profil par application", "Profile per app", "Perfil por aplicación", "Profil pro App", "Perfil por aplicativo"),
    ("Le profil s'active quand l'application passe au premier plan.", "The profile turns on when the app comes to the front.", "El perfil se activa cuando la aplicación pasa a primer plano.", "Das Profil wird aktiv, wenn die App in den Vordergrund kommt.", "O perfil é ativado quando o aplicativo vem para o primeiro plano."),
    ("jeu.exe", "game.exe", "juego.exe", "spiel.exe", "jogo.exe"),
    ("Application", "App", "Aplicación", "App", "Aplicativo"),
    ("Profil de cette application", "Profile for this app", "Perfil de esta aplicación", "Profil dieser App", "Perfil deste aplicativo"),
    ("Retirer cette règle", "Remove this rule", "Quitar esta regla", "Diese Regel entfernen", "Remover esta regra"),
    ("Ajouter une application", "Add an app", "Añadir una aplicación", "App hinzufügen", "Adicionar um aplicativo"),
    ("Saisir un nom...", "Type a name...", "Escribir un nombre...", "Namen eingeben...", "Digitar um nome..."),
    ("À propos", "About", "Acerca de", "Über", "Sobre"),
    ("Prisme {}, logiciel libre (GPL-3.0)", "Prisme {}, free software (GPL-3.0)", "Prisme {}, software libre (GPL-3.0)", "Prisme {}, freie Software (GPL-3.0)", "Prisme {}, software livre (GPL-3.0)"),
    ("Ouvrir le dossier de configuration", "Open the settings folder", "Abrir la carpeta de configuración", "Konfigurationsordner öffnen", "Abrir a pasta de configuração"),
    // galerie et import
    ("Fermer", "Close", "Cerrar", "Schließen", "Fechar"),
    ("Profil vide", "Empty profile", "Perfil vacío", "Leeres Profil", "Perfil vazio"),
    ("Copie du profil actif", "Copy of the active profile", "Copia del perfil activo", "Kopie des aktiven Profils", "Cópia do perfil ativo"),
    ("Coller un profil partagé", "Paste a shared profile", "Pegar un perfil compartido", "Geteiltes Profil einfügen", "Colar um perfil compartilhado"),
    ("Partir d'un modèle", "Start from a template", "Partir de una plantilla", "Mit einer Vorlage beginnen", "Começar de um modelo"),
    ("Colle ici le texte d'un profil copié depuis Prisme.", "Paste the text of a profile copied from Prisme here.", "Pega aquí el texto de un perfil copiado desde Prisme.", "Füge hier den Text eines aus Prisme kopierten Profils ein.", "Cole aqui o texto de um perfil copiado do Prisme."),
    ("Texte du profil", "Profile text", "Texto del perfil", "Profiltext", "Texto do perfil"),
    ("Ajouter ce profil", "Add this profile", "Añadir este perfil", "Dieses Profil hinzufügen", "Adicionar este perfil"),
    ("Ce texte n'est pas un profil valide (ligne {}).", "This text is not a valid profile (line {}).", "Este texto no es un perfil válido (línea {}).", "Dieser Text ist kein gültiges Profil (Zeile {}).", "Este texto não é um perfil válido (linha {})."),
    ("Annuler", "Cancel", "Cancelar", "Abbrechen", "Cancelar"),
    ("Annuler la suppression", "Undo delete", "Deshacer la eliminación", "Löschen rückgängig machen", "Desfazer a exclusão"),
    // écrans
    ("Image", "Picture", "Imagen", "Bild", "Imagem"),
    ("GIF", "GIF", "GIF", "GIF", "GIF"),
    ("Vidéo", "Video", "Vídeo", "Video", "Vídeo"),
    ("{} du {}/{} à {}:{}", "{} from {}/{} at {}:{}", "{} del {}/{} a las {}:{}", "{} vom {}.{}. um {}:{}", "{} de {}/{} às {}:{}"),
    ("Prisme lit les images, les GIF et les vidéos, pas ce type de fichier.", "Prisme reads pictures, GIFs and videos, not this type of file.", "Prisme lee imágenes, GIF y vídeos, no este tipo de archivo.", "Prisme liest Bilder, GIFs und Videos, nicht diesen Dateityp.", "O Prisme lê imagens, GIFs e vídeos, não este tipo de arquivo."),
    ("Aucun écran à configurer", "No screen to set up", "Ninguna pantalla que configurar", "Kein Display zum Einrichten", "Nenhuma tela para configurar"),
    ("Branche un watercooling à écran, un petit écran USB ou un clavier à écran.", "Plug in a liquid cooler with a screen, a small USB screen or a keyboard with a screen.", "Conecta una refrigeración líquida con pantalla, una pantalla USB pequeña o un teclado con pantalla.", "Schließe eine Wasserkühlung mit Display, ein kleines USB-Display oder eine Tastatur mit Display an.", "Conecte um water cooler com tela, uma tela USB pequena ou um teclado com tela."),
    ("Clavier YUNZII AL80, branché en USB", "YUNZII AL80 keyboard, over USB", "Teclado YUNZII AL80, por USB", "Tastatur YUNZII AL80, per USB", "Teclado YUNZII AL80, por USB"),
    ("Écran du clavier", "Keyboard screen", "Pantalla del teclado", "Tastaturdisplay", "Tela do teclado"),
    ("À l'essai : personne ne l'a encore essayé avec Prisme. Ferme d'abord VIA et la page du site YUNZII.", "Experimental: nobody has tried it with Prisme yet. First close VIA and the YUNZII website page.", "En pruebas: nadie lo ha probado aún con Prisme. Cierra antes VIA y la página web de YUNZII.", "Im Test: Noch niemand hat es mit Prisme ausprobiert. Schließe zuerst VIA und die YUNZII-Webseite.", "Em teste: ninguém o experimentou ainda com o Prisme. Feche antes o VIA e a página do site da YUNZII."),
    ("Mon image", "My picture", "Mi imagen", "Mein Bild", "Minha imagem"),
    ("Prisme range l'image dans la mémoire de l'écran, qui s'use un peu à chaque envoi. Les mesures sont donc actualisées toutes les 5 minutes au plus.", "Prisme stores the picture in the screen's memory, which wears a little with each transfer. Readings are therefore updated every 5 minutes at most.", "Prisme guarda la imagen en la memoria de la pantalla, que se desgasta un poco con cada envío. Por eso las medidas se actualizan cada 5 minutos como máximo.", "Prisme speichert das Bild im Speicher des Displays, der sich bei jeder Übertragung etwas abnutzt. Messwerte werden daher höchstens alle 5 Minuten aktualisiert.", "O Prisme guarda a imagem na memória da tela, que se desgasta um pouco a cada envio. Por isso, as medidas são atualizadas no máximo a cada 5 minutos."),
    ("Le clavier dessine lui-même son horloge. Prisme la met à l'heure, sans rien écrire dans sa mémoire d'images.", "The keyboard draws its own clock. Prisme sets the time, without writing anything to its picture memory.", "El teclado dibuja su propio reloj. Prisme lo pone en hora, sin escribir nada en su memoria de imágenes.", "Die Tastatur zeichnet ihre Uhr selbst. Prisme stellt sie, ohne etwas in den Bildspeicher zu schreiben.", "O teclado desenha seu próprio relógio. O Prisme acerta a hora, sem gravar nada na memória de imagens."),
    ("Un GIF ou une vidéo est limité à ses 6 premières secondes, sans mesures par-dessus. L'envoi prend plus d'une minute, puis l'animation joue toute seule.", "A GIF or video is limited to its first 6 seconds, with no readings on top. Sending takes over a minute, then the animation plays by itself.", "Un GIF o un vídeo se limita a sus primeros 6 segundos, sin medidas encima. El envío tarda más de un minuto y luego la animación se reproduce sola.", "Ein GIF oder Video ist auf die ersten 6 Sekunden begrenzt, ohne Messwerte darüber. Die Übertragung dauert über eine Minute, dann läuft die Animation von selbst.", "Um GIF ou vídeo é limitado aos primeiros 6 segundos, sem medidas por cima. O envio leva mais de um minuto e depois a animação roda sozinha."),
    ("Le micrologiciel de ce clavier ne donne pas accès à son écran.", "This keyboard's firmware does not give access to its screen.", "El firmware de este teclado no da acceso a su pantalla.", "Die Firmware dieser Tastatur gibt keinen Zugriff auf ihr Display.", "O firmware deste teclado não dá acesso à tela."),
    ("L'écran du clavier ne répond plus", "The keyboard screen stopped responding", "La pantalla del teclado ha dejado de responder", "Das Tastaturdisplay antwortet nicht mehr", "A tela do teclado parou de responder"),
    ("L'envoi de l'image a échoué. Désactive puis réactive l'écran pour réessayer.", "Sending the picture failed. Turn the screen off and on again to retry.", "El envío de la imagen ha fallado. Desactiva y vuelve a activar la pantalla para reintentarlo.", "Das Bild konnte nicht übertragen werden. Schalte das Display aus und wieder ein, um es erneut zu versuchen.", "O envio da imagem falhou. Desative e reative a tela para tentar de novo."),
    ("L'image sera renvoyée dans une minute.", "The picture will be sent again in a minute.", "La imagen se volverá a enviar en un minuto.", "Das Bild wird in einer Minute erneut gesendet.", "A imagem será reenviada em um minuto."),
    ("Il apparaît ici tout seul.", "It shows up here on its own.", "Aparece aquí automáticamente.", "Es erscheint hier von selbst.", "Ela aparece aqui sozinha."),
    ("Élément supprimé", "Item deleted", "Elemento eliminado", "Element gelöscht", "Elemento excluído"),
    ("Mises en page", "Layouts", "Diseños", "Layouts", "Layouts"),
    ("Horloge", "Clock", "Reloj", "Uhr", "Relógio"),
    ("Mesures", "Readings", "Medidas", "Messwerte", "Medidas"),
    ("Température", "Temperature", "Temperatura", "Temperatur", "Temperatura"),
    ("Complet", "Full", "Completo", "Komplett", "Completo"),
    ("Vide", "Empty", "Vacío", "Leer", "Vazio"),
    ("Glisse un élément sur l'aperçu pour le déplacer ; tire son coin pour l'agrandir. Tu peux aussi déposer une image ou une vidéo dans la fenêtre.", "Drag an item on the preview to move it; pull its corner to resize it. You can also drop a picture or a video into the window.", "Arrastra un elemento en la vista previa para moverlo; tira de su esquina para agrandarlo. También puedes soltar una imagen o un vídeo en la ventana.", "Zieh ein Element in der Vorschau, um es zu verschieben; zieh an der Ecke, um es zu vergrößern. Du kannst auch ein Bild oder Video ins Fenster ziehen.", "Arraste um elemento na prévia para movê-lo; puxe o canto para aumentá-lo. Você também pode soltar uma imagem ou um vídeo na janela."),
    ("Dans la mémoire de l'écran", "In the screen's memory", "En la memoria de la pantalla", "Im Speicher des Displays", "Na memória da tela"),
    ("La liste apparaît dès que l'écran est connecté.", "The list appears once the screen is connected.", "La lista aparece en cuanto se conecta la pantalla.", "Die Liste erscheint, sobald das Display verbunden ist.", "A lista aparece assim que a tela estiver conectada."),
    ("Active cet écran pour voir ses images et ses vidéos, et en choisir une d'un clic.", "Turn this screen on to see its pictures and videos, and pick one with a click.", "Activa esta pantalla para ver sus imágenes y vídeos y elegir uno con un clic.", "Aktiviere dieses Display, um seine Bilder und Videos zu sehen und per Klick auszuwählen.", "Ative esta tela para ver suas imagens e vídeos e escolher com um clique."),
    ("fourni", "built-in", "incluido", "mitgeliefert", "incluído"),
    ("Écrans pris en charge", "Supported screens", "Pantallas compatibles", "Unterstützte Displays", "Telas compatíveis"),
    ("Watercooling TRYX PANORAMA", "TRYX PANORAMA liquid cooler", "Refrigeración líquida TRYX PANORAMA", "Wasserkühlung TRYX PANORAMA", "Watercooler TRYX PANORAMA"),
    ("Watercooling Thermalright, Lian Li et Corsair à écran", "Thermalright, Lian Li and Corsair liquid coolers with a screen", "Refrigeraciones líquidas Thermalright, Lian Li y Corsair con pantalla", "Wasserkühlungen von Thermalright, Lian Li und Corsair mit Display", "Watercoolers Thermalright, Lian Li e Corsair com tela"),
    ("Ventilateurs Lian Li à écran", "Lian Li fans with a screen", "Ventiladores Lian Li con pantalla", "Lian-Li-Lüfter mit Display", "Ventoinhas Lian Li com tela"),
    ("Petits écrans USB Turing, UsbMonitor et XuanFang", "Small USB screens: Turing, UsbMonitor and XuanFang", "Pantallas USB pequeñas Turing, UsbMonitor y XuanFang", "Kleine USB-Displays von Turing, UsbMonitor und XuanFang", "Telas USB pequenas Turing, UsbMonitor e XuanFang"),
    ("Prisme regarde seulement la liste des appareils de Windows. Rien n'est envoyé à un écran tant que tu ne l'actives pas.", "Prisme only looks at the Windows device list. Nothing is sent to a screen until you turn it on.", "Prisme solo mira la lista de dispositivos de Windows. No se envía nada a una pantalla hasta que la actives.", "Prisme liest nur die Geräteliste von Windows. An ein Display wird nichts gesendet, solange du es nicht aktivierst.", "O Prisme só consulta a lista de dispositivos do Windows. Nada é enviado a uma tela até você ativá-la."),
    ("Watercooling", "Liquid cooler", "Refrigeración líquida", "Wasserkühlung", "Watercooler"),
    ("Ventilateur à écran", "Fan with a screen", "Ventilador con pantalla", "Lüfter mit Display", "Ventoinha com tela"),
    ("Petit écran USB", "Small USB screen", "Pantalla USB pequeña", "Kleines USB-Display", "Tela USB pequena"),
    ("{} ou proche", "{} or similar", "{} o similar", "{} oder ähnlich", "{} ou parecido"),
    ("Piloter cet écran", "Control this screen", "Controlar esta pantalla", "Dieses Display steuern", "Controlar esta tela"),
    ("Prisme reconnaît ce modèle mais ne le pilote pas encore : il faudrait écrire dans la mémoire de l'écran à chaque image, ce qui l'userait.", "Prisme recognizes this model but does not control it yet: it would have to write to the screen's memory for every frame, which would wear it out.", "Prisme reconoce este modelo, pero aún no lo controla: habría que escribir en la memoria de la pantalla en cada imagen, y eso la desgastaría.", "Prisme erkennt dieses Modell, steuert es aber noch nicht: Bei jedem Bild müsste in den Speicher des Displays geschrieben werden, was ihn abnutzt.", "O Prisme reconhece este modelo, mas ainda não o controla: seria preciso gravar na memória da tela a cada quadro, o que a desgastaria."),
    ("Modèle à l'essai : son pilote vient de projets libres, mais personne ne l'a encore essayé avec Prisme. Ferme d'abord le logiciel de la marque.", "Experimental model: its driver comes from open source projects, but nobody has tried it with Prisme yet. Close the brand's software first.", "Modelo en pruebas: su controlador viene de proyectos libres, pero nadie lo ha probado aún con Prisme. Cierra antes el programa de la marca.", "Modell im Test: Der Treiber stammt aus freien Projekten, wurde mit Prisme aber noch nie ausprobiert. Schließe zuerst die Software des Herstellers.", "Modelo em teste: o driver vem de projetos livres, mas ninguém o testou com o Prisme ainda. Feche antes o programa da marca."),
    ("Ferme d'abord le logiciel de la marque : un seul programme peut parler à l'écran.", "Close the brand's software first: only one program can talk to the screen.", "Cierra antes el programa de la marca: solo un programa puede comunicarse con la pantalla.", "Schließe zuerst die Software des Herstellers: Nur ein Programm kann mit dem Display sprechen.", "Feche antes o programa da marca: só um programa pode falar com a tela."),
    ("Le moteur est arrêté.", "The engine is stopped.", "El motor está detenido.", "Die Engine ist gestoppt.", "O motor está parado."),
    ("Démarrage…", "Starting…", "Iniciando…", "Startet…", "Iniciando…"),
    ("Choisir une image ou une vidéo", "Choose a picture or a video", "Elegir una imagen o un vídeo", "Bild oder Video auswählen", "Escolher uma imagem ou um vídeo"),
    ("Changer de fichier", "Change file", "Cambiar de archivo", "Andere Datei wählen", "Trocar de arquivo"),
    ("Images, GIF et vidéos", "Pictures, GIFs and videos", "Imágenes, GIF y vídeos", "Bilder, GIFs und Videos", "Imagens, GIFs e vídeos"),
    ("Cadrage", "Framing", "Encuadre", "Ausschnitt", "Ajuste"),
    ("Remplir", "Fill", "Rellenar", "Füllen", "Preencher"),
    ("Tout voir", "Fit", "Ver todo", "Ganz", "Ver tudo"),
    ("Image affichée", "Displayed picture", "Imagen mostrada", "Angezeigtes Bild", "Imagem exibida"),
    ("Prisme convertit le fichier puis le range dans l'écran, sans rien y effacer.", "Prisme converts the file, then stores it in the screen without deleting anything.", "Prisme convierte el archivo y lo guarda en la pantalla sin borrar nada.", "Prisme wandelt die Datei um und legt sie im Display ab, ohne dort etwas zu löschen.", "O Prisme converte o arquivo e o guarda na tela, sem apagar nada."),
    ("Écran", "Screen", "Pantalla", "Display", "Tela"),
    ("Allumé", "On", "Encendida", "Eingeschaltet", "Ligada"),
    ("Infos par-dessus l'image", "Info over the picture", "Datos sobre la imagen", "Infos über dem Bild", "Dados sobre a imagem"),
    ("Couleur", "Color", "Color", "Farbe", "Cor"),
    ("Trois infos au maximum : c'est la limite de l'écran.", "Three items at most: that is the screen's limit.", "Tres datos como máximo: es el límite de la pantalla.", "Höchstens drei Infos: Mehr schafft das Display nicht.", "Três dados no máximo: é o limite da tela."),
    ("Type", "Type", "Tipo", "Art", "Tipo"),
    ("Type de fond", "Background type", "Tipo de fondo", "Art des Hintergrunds", "Tipo de fundo"),
    ("Mes lumières", "My lights", "Mis luces", "Meine Lichter", "Minhas luzes"),
    ("Image, GIF ou vidéo", "Picture, GIF or video", "Imagen, GIF o vídeo", "Bild, GIF oder Video", "Imagem, GIF ou vídeo"),
    ("L'écran prolonge en direct les couleurs de ton clavier et de ton boîtier.", "The screen extends the colors of your keyboard and case, live.", "La pantalla prolonga en directo los colores de tu teclado y tu caja.", "Das Display führt die Farben von Tastatur und Gehäuse live weiter.", "A tela continua, ao vivo, as cores do seu teclado e gabinete."),
    ("Éléments", "Items", "Elementos", "Elemente", "Elementos"),
    ("Ajouter", "Add", "Añadir", "Hinzufügen", "Adicionar"),
    ("Mon PC", "My PC", "Mi PC", "Mein PC", "Meu PC"),
    ("Élément {}", "Item {}", "Elemento {}", "Element {}", "Elemento {}"),
    ("Supprimer cet élément", "Delete this item", "Eliminar este elemento", "Dieses Element löschen", "Excluir este elemento"),
    ("Heure", "Time", "Hora", "Uhrzeit", "Hora"),
    ("Date", "Date", "Fecha", "Datum", "Data"),
    ("Processeur", "Processor", "Procesador", "Prozessor", "Processador"),
    ("Carte graphique", "Graphics card", "Tarjeta gráfica", "Grafikkarte", "Placa de vídeo"),
    ("Texte libre", "Custom text", "Texto libre", "Eigener Text", "Texto livre"),
    ("Texte", "Text", "Texto", "Text", "Texto"),
    ("Forme", "Shape", "Forma", "Form", "Forma"),
    ("Anneau", "Ring", "Anillo", "Ring", "Anel"),
    ("Barre", "Bar", "Barra", "Balken", "Barra"),
    ("Afficher le nom", "Show the name", "Mostrar el nombre", "Name anzeigen", "Mostrar o nome"),
    ("Taille", "Size", "Tamaño", "Größe", "Tamanho"),
    ("Ajoute l'heure, une mesure ou ton propre texte.", "Add the time, a reading or your own text.", "Añade la hora, una medida o tu propio texto.", "Füge die Uhrzeit, einen Messwert oder eigenen Text hinzu.", "Adicione a hora, uma medida ou seu próprio texto."),
    ("La carte graphique n'est mesurée que sur les modèles NVIDIA.", "Graphics readings are only available on NVIDIA cards.", "La tarjeta gráfica solo se mide en modelos NVIDIA.", "Grafikkarten werden nur bei NVIDIA-Modellen gemessen.", "A placa de vídeo só é medida em modelos NVIDIA."),
    ("Sens", "Rotation", "Rotación", "Drehwinkel", "Rotação"),
    ("S'éteint avec les lumières", "Turns off with the lights", "Se apaga con las luces", "Geht mit den Lichtern aus", "Apaga com as luzes"),
    // état des écrans
    ("Écran débranché", "Screen unplugged", "Pantalla desconectada", "Display nicht angeschlossen", "Tela desconectada"),
    ("Connexion…", "Connecting…", "Conectando…", "Verbinden…", "Conectando…"),
    ("Connecté", "Connected", "Conectada", "Verbunden", "Conectada"),
    ("Connecté, micrologiciel {}", "Connected, firmware {}", "Conectada, firmware {}", "Verbunden, Firmware {}", "Conectada, firmware {}"),
    ("Conversion…", "Converting…", "Convirtiendo…", "Umwandeln…", "Convertendo…"),
    ("Envoi à l'écran…", "Sending to the screen…", "Enviando a la pantalla…", "Wird ans Display gesendet…", "Enviando para a tela…"),
    ("Prisme ne sait pas encore piloter ce modèle.", "Prisme cannot control this model yet.", "Prisme aún no puede controlar este modelo.", "Prisme kann dieses Modell noch nicht steuern.", "O Prisme ainda não controla este modelo."),
    ("Écran détecté, mais Windows n'y donne pas accès.", "Screen detected, but Windows does not allow access to it.", "Pantalla detectada, pero Windows no da acceso a ella.", "Display erkannt, aber Windows gibt keinen Zugriff darauf.", "Tela detectada, mas o Windows não dá acesso a ela."),
    ("Cet écran a besoin du pilote WinUSB : installe le logiciel de la marque une fois, ou l'outil Zadig.", "This screen needs the WinUSB driver: install the brand's software once, or the Zadig tool.", "Esta pantalla necesita el controlador WinUSB: instala una vez el programa de la marca o la herramienta Zadig.", "Dieses Display braucht den WinUSB-Treiber: Installiere einmal die Software des Herstellers oder das Tool Zadig.", "Esta tela precisa do driver WinUSB: instale uma vez o programa da marca ou a ferramenta Zadig."),
    ("L'écran ne répond pas ({}). Ferme le logiciel de la marque s'il est ouvert.", "The screen is not responding ({}). Close the brand's software if it is open.", "La pantalla no responde ({}). Cierra el programa de la marca si está abierto.", "Das Display antwortet nicht ({}). Schließe die Software des Herstellers, falls sie offen ist.", "A tela não responde ({}). Feche o programa da marca se estiver aberto."),
    ("L'écran ne répond plus ({}).", "The screen stopped responding ({}).", "La pantalla ha dejado de responder ({}).", "Das Display antwortet nicht mehr ({}).", "A tela parou de responder ({})."),
    ("{} utilise cet écran. Ferme-le pour que Prisme prenne la main.", "{} is using this screen. Close it so Prisme can take over.", "{} está usando esta pantalla. Ciérralo para que Prisme tome el control.", "{} verwendet dieses Display. Schließe es, damit Prisme übernehmen kann.", "{} está usando esta tela. Feche-o para o Prisme assumir."),
    ("la mise à jour de l'écran", "The screen updater", "El actualizador de la pantalla", "Der Display-Updater", "O atualizador da tela"),
    ("Un autre logiciel utilise cet écran. Ferme-le pour laisser la place à Prisme.", "Another program is using this screen. Close it to make room for Prisme.", "Otro programa está usando esta pantalla. Ciérralo para dejar paso a Prisme.", "Ein anderes Programm verwendet dieses Display. Schließe es, um Platz für Prisme zu machen.", "Outro programa está usando esta tela. Feche-o para dar lugar ao Prisme."),
    ("L'écran a refusé d'afficher ces infos.", "The screen refused to show this info.", "La pantalla no ha querido mostrar estos datos.", "Das Display wollte diese Infos nicht anzeigen.", "A tela recusou exibir esses dados."),
    ("L'écran a refusé cette demande.", "The screen refused this request.", "La pantalla ha rechazado esta petición.", "Das Display hat diese Anfrage abgelehnt.", "A tela recusou este pedido."),
    ("Ce média n'est plus sur l'écran. Choisis-en un autre.", "This file is no longer on the screen. Choose another one.", "Este archivo ya no está en la pantalla. Elige otro.", "Diese Datei ist nicht mehr auf dem Display. Wähle eine andere.", "Este arquivo não está mais na tela. Escolha outro."),
    ("Ce fichier n'existe plus. Choisis-en un autre.", "This file no longer exists. Choose another one.", "Este archivo ya no existe. Elige otro.", "Diese Datei gibt es nicht mehr. Wähle eine andere.", "Este arquivo não existe mais. Escolha outro."),
    ("L'envoi de ce fichier a échoué. Désactive puis réactive l'écran pour réessayer.", "Sending this file failed. Turn the screen control off and on to try again.", "No se pudo enviar este archivo. Desactiva y vuelve a activar la pantalla para reintentarlo.", "Das Senden dieser Datei ist fehlgeschlagen. Deaktiviere und aktiviere das Display, um es erneut zu versuchen.", "O envio deste arquivo falhou. Desative e reative a tela para tentar de novo."),
    ("Ce format n'est pas pris en charge.", "This format is not supported.", "Este formato no es compatible.", "Dieses Format wird nicht unterstützt.", "Este formato não é compatível."),
    ("Le dossier de Prisme ne s'ouvre pas : {}.", "Prisme's folder cannot be opened: {}.", "No se puede abrir la carpeta de Prisme: {}.", "Der Prisme-Ordner lässt sich nicht öffnen: {}.", "A pasta do Prisme não abre: {}."),
    ("La conversion a échoué.", "The conversion failed.", "La conversión ha fallado.", "Die Umwandlung ist fehlgeschlagen.", "A conversão falhou."),
    ("Conversion annulée", "Conversion canceled", "Conversión cancelada", "Umwandlung abgebrochen", "Conversão cancelada"),
    ("Conversion annulée.", "Conversion canceled.", "Conversión cancelada.", "Umwandlung abgebrochen.", "Conversão cancelada."),
    ("Le fichier converti est illisible : {}.", "The converted file cannot be read: {}.", "No se puede leer el archivo convertido: {}.", "Die umgewandelte Datei ist nicht lesbar: {}.", "O arquivo convertido não pode ser lido: {}."),
    ("ffmpeg est introuvable. Installe-le avec « winget install ffmpeg », ou pose ffmpeg.exe à côté de Prisme.", "ffmpeg was not found. Install it with “winget install ffmpeg”, or put ffmpeg.exe next to Prisme.", "No se encuentra ffmpeg. Instálalo con «winget install ffmpeg» o pon ffmpeg.exe junto a Prisme.", "ffmpeg wurde nicht gefunden. Installiere es mit „winget install ffmpeg“ oder lege ffmpeg.exe neben Prisme.", "O ffmpeg não foi encontrado. Instale com “winget install ffmpeg” ou coloque ffmpeg.exe ao lado do Prisme."),
    ("Ce fichier ne s'ouvre pas : {}", "This file cannot be opened: {}", "Este archivo no se abre: {}", "Diese Datei lässt sich nicht öffnen: {}", "Este arquivo não abre: {}"),
    ("Ce fichier est illisible ou son format n'est pas pris en charge.", "This file is unreadable or its format is not supported.", "Este archivo no se puede leer o su formato no es compatible.", "Diese Datei ist nicht lesbar oder ihr Format wird nicht unterstützt.", "Este arquivo não pode ser lido ou o formato não é compatível."),
    ("ffmpeg ne démarre pas : {}", "ffmpeg does not start: {}", "ffmpeg no se inicia: {}", "ffmpeg startet nicht: {}", "O ffmpeg não inicia: {}"),
    ("Cette vidéo est trop longue pour l'écran (200 Mo au maximum une fois convertie).", "This video is too long for the screen (200 MB at most once converted).", "Este vídeo es demasiado largo para la pantalla (200 MB como máximo una vez convertido).", "Dieses Video ist zu lang für das Display (höchstens 200 MB nach der Umwandlung).", "Este vídeo é longo demais para a tela (200 MB no máximo depois de convertido)."),
    ("La configuration de l'écran est incomplète : rien n'a été écrit.", "The screen's settings are incomplete: nothing was written.", "La configuración de la pantalla está incompleta: no se ha escrito nada.", "Die Einstellungen des Displays sind unvollständig: Es wurde nichts geschrieben.", "A configuração da tela está incompleta: nada foi gravado."),
    ("Ce nom de média n'est pas valable.", "This file name is not valid.", "Este nombre de archivo no es válido.", "Dieser Dateiname ist ungültig.", "Este nome de arquivo não é válido."),
    ("Ce réglage n'est pas valable : rien n'a été écrit.", "This setting is not valid: nothing was written.", "Este ajuste no es válido: no se ha escrito nada.", "Diese Einstellung ist ungültig: Es wurde nichts geschrieben.", "Este ajuste não é válido: nada foi gravado."),
    ("L'écran n'a pas retenu ce réglage.", "The screen did not keep this setting.", "La pantalla no ha guardado este ajuste.", "Das Display hat diese Einstellung nicht übernommen.", "A tela não guardou este ajuste."),
    ("La mémoire de l'écran est pleine.", "The screen's memory is full.", "La memoria de la pantalla está llena.", "Der Speicher des Displays ist voll.", "A memória da tela está cheia."),
    ("réponse hors protocole", "unexpected reply format", "respuesta fuera de protocolo", "Antwort außerhalb des Protokolls", "resposta fora do protocolo"),
    ("réponse trop longue", "reply too long", "respuesta demasiado larga", "Antwort zu lang", "resposta longa demais"),
    ("réponse illisible", "unreadable reply", "respuesta ilegible", "unlesbare Antwort", "resposta ilegível"),
    ("réponse inattendue ({})", "unexpected reply ({})", "respuesta inesperada ({})", "unerwartete Antwort ({})", "resposta inesperada ({})"),
    ("trop de messages sans rapport", "too many unrelated messages", "demasiados mensajes ajenos", "zu viele fremde Nachrichten", "mensagens demais sem relação"),
    ("fichier refusé avant envoi", "file rejected before sending", "archivo rechazado antes del envío", "Datei vor dem Senden abgelehnt", "arquivo recusado antes do envio"),
    ("ce nom existe déjà sur l'écran", "this name already exists on the screen", "este nombre ya existe en la pantalla", "dieser Name existiert schon auf dem Display", "este nome já existe na tela"),
    ("envoi refusé par l'écran ({})", "transfer refused by the screen ({})", "envío rechazado por la pantalla ({})", "Übertragung vom Display abgelehnt ({})", "envio recusado pela tela ({})"),
    ("l'écran a reçu le fichier mais ne le liste pas", "the screen received the file but does not list it", "la pantalla recibió el archivo, pero no lo muestra en la lista", "das Display hat die Datei erhalten, listet sie aber nicht", "a tela recebeu o arquivo, mas não o lista"),
    ("l'écran ne libère pas l'échange en cours", "the screen does not release the current transfer", "la pantalla no libera el intercambio en curso", "das Display gibt die laufende Übertragung nicht frei", "a tela não libera a troca em andamento"),
    ("l'écran ne répond pas", "the screen is not responding", "la pantalla no responde", "das Display antwortet nicht", "a tela não responde"),
    ("l'écran ne répond plus", "the screen stopped responding", "la pantalla ha dejado de responder", "das Display antwortet nicht mehr", "a tela parou de responder"),
    ("l'écran s'est déconnecté", "the screen disconnected", "la pantalla se ha desconectado", "das Display wurde getrennt", "a tela se desconectou"),
    ("écran débranché", "screen unplugged", "pantalla desenchufada", "Display ausgesteckt", "tela desplugada"),
    ("l'écran n'accepte pas la lecture", "the screen does not allow reading", "la pantalla no permite la lectura", "das Display lässt kein Lesen zu", "a tela não permite leitura"),
    ("envoi incomplet", "incomplete transfer", "envío incompleto", "unvollständige Übertragung", "envio incompleto"),
    // scripts
    ("ligne {} : {}", "line {}: {}", "línea {}: {}", "Zeile {}: {}", "linha {}: {}"),
    ("nombre invalide « {} »", "invalid number “{}”", "número no válido «{}»", "ungültige Zahl „{}“", "número inválido “{}”"),
    ("caractère inattendu « {} »", "unexpected character “{}”", "carácter inesperado «{}»", "unerwartetes Zeichen „{}“", "caractere inesperado “{}”"),
    ("« {} » attendu", "“{}” expected", "se esperaba «{}»", "„{}“ erwartet", "esperava-se “{}”"),
    ("expression trop imbriquée", "expression nested too deeply", "expresión demasiado anidada", "Ausdruck zu tief verschachtelt", "expressão aninhada demais"),
    ("script trop long", "script too long", "script demasiado largo", "Skript zu lang", "script longo demais"),
    ("fonction inconnue « {} »", "unknown function “{}”", "función desconocida «{}»", "unbekannte Funktion „{}“", "função desconhecida “{}”"),
    ("variable inconnue « {} »", "unknown variable “{}”", "variable desconocida «{}»", "unbekannte Variable „{}“", "variável desconhecida “{}”"),
    ("expression attendue", "expression expected", "se esperaba una expresión", "Ausdruck erwartet", "esperava-se uma expressão"),
    ("« {} » est réservé", "“{}” is reserved", "«{}» está reservado", "„{}“ ist reserviert", "“{}” é reservado"),
    ("la dernière ligne doit donner une couleur, par ex. hsv(x, 1, 1)", "the last line must give a color, e.g. hsv(x, 1, 1)", "la última línea debe dar un color, p. ej. hsv(x, 1, 1)", "die letzte Zeile muss eine Farbe liefern, z. B. hsv(x, 1, 1)", "a última linha deve dar uma cor, ex.: hsv(x, 1, 1)"),
    ("fin de script attendue", "end of script expected", "se esperaba el final del script", "Ende des Skripts erwartet", "esperava-se o fim do script"),
    // touches du clavier
    ("Entrée", "Enter", "Intro", "Enter", "Enter"),
    ("Maj", "Shift", "Mayús", "Umsch", "Shift"),
    ("Suppr", "Del", "Supr", "Entf", "Del"),
    ("Inser", "Ins", "Insert", "Einfg", "Ins"),
    ("Début", "Home", "Inicio", "Pos1", "Home"),
    ("Fin", "End", "Fin", "Ende", "End"),
    ("Retour", "Back", "Retr", "Rück", "Back"),
    ("Verr", "Caps", "Bloq", "Fest", "Caps"),
    ("Espace", "Space", "Espacio", "Leertaste", "Espaço"),
    ("Impr", "PrtSc", "ImpPt", "Druck", "PrtSc"),
    ("Ctrl", "Ctrl", "Ctrl", "Strg", "Ctrl"),
    // zone de notification
    ("Cycle de couleurs", "Color cycle", "Ciclo de colores", "Farbwechsel", "Ciclo de cores"),
    ("Couleurs au hasard", "Random colors", "Colores al azar", "Zufallsfarben", "Cores aleatórias"),
    ("Balayage", "Scan", "Barrido", "Abtasten", "Varredura"),
    ("Remplissage", "Cram", "Relleno", "Auffüllen", "Preenchimento"),
    ("Fondu", "Fade", "Fundido", "Überblendung", "Transição"),
    ("Prisme {} est disponible", "Prisme {} is available", "Prisme {} está disponible", "Prisme {} ist verfügbar", "Prisme {} está disponível"),
    ("Prisme est à jour", "Prisme is up to date", "Prisme está actualizado", "Prisme ist auf dem neuesten Stand", "O Prisme está atualizado"),
    ("Mettre à jour", "Update", "Actualizar", "Aktualisieren", "Atualizar"),
    ("Voir les nouveautés", "See what's new", "Ver las novedades", "Neuigkeiten ansehen", "Ver as novidades"),
    ("Chercher une mise à jour", "Check for updates", "Buscar actualizaciones", "Nach Updates suchen", "Procurar atualizações"),
    ("Recherche en cours...", "Checking...", "Buscando...", "Suche läuft...", "Procurando..."),
    ("Chercher à chaque ouverture de cette fenêtre", "Check each time this window opens", "Buscar cada vez que se abra esta ventana", "Bei jedem Öffnen dieses Fensters suchen", "Procurar sempre que esta janela abrir"),
    ("Prisme interroge seulement GitHub, sans rien envoyer sur toi ni sur ton PC.", "Prisme only asks GitHub, and sends nothing about you or your PC.", "Prisme solo consulta GitHub, sin enviar nada sobre ti ni sobre tu PC.", "Prisme fragt nur GitHub ab und sendet nichts über dich oder deinen PC.", "O Prisme consulta apenas o GitHub, sem enviar nada sobre você nem sobre o PC."),
    ("Mise à jour en cours. Prisme va se fermer puis se rouvrir.", "Updating. Prisme will close and reopen.", "Actualizando. Prisme se cerrará y volverá a abrirse.", "Update läuft. Prisme schließt sich und öffnet sich wieder.", "Atualizando. O Prisme vai fechar e abrir de novo."),
    ("La recherche a échoué. Vérifie ta connexion à Internet.", "The check failed. Check your Internet connection.", "La búsqueda ha fallado. Comprueba tu conexión a Internet.", "Die Suche ist fehlgeschlagen. Prüfe deine Internetverbindung.", "A busca falhou. Verifique sua conexão com a Internet."),
    ("La mise à jour n'a pas pu démarrer.", "The update could not start.", "La actualización no ha podido iniciarse.", "Das Update konnte nicht gestartet werden.", "A atualização não pôde ser iniciada."),
    ("Signaler un problème", "Report a problem", "Informar de un problema", "Problem melden", "Relatar um problema"),
    ("Copie ce résumé, puis colle-le dans ton message en expliquant ce qui ne va pas. Il décrit ton matériel, sans ton nom ni tes profils. Rien n'est envoyé tout seul.", "Copy this summary, then paste it into your message and explain what is wrong. It describes your hardware, without your name or profiles. Nothing is sent by itself.", "Copia este resumen y pégalo en tu mensaje explicando qué falla. Describe tu hardware, sin tu nombre ni tus perfiles. No se envía nada automáticamente.", "Kopiere diese Übersicht, füge sie in deine Nachricht ein und erkläre, was nicht stimmt. Sie beschreibt deine Hardware, ohne deinen Namen oder deine Profile. Nichts wird von selbst gesendet.", "Copie este resumo e cole na sua mensagem explicando o que está errado. Ele descreve seu hardware, sem seu nome nem seus perfis. Nada é enviado sozinho."),
    ("Résumé", "Summary", "Resumen", "Übersicht", "Resumo"),
    ("Copier le résumé", "Copy summary", "Copiar el resumen", "Übersicht kopieren", "Copiar o resumo"),
    ("Résumé copié", "Summary copied", "Resumen copiado", "Übersicht kopiert", "Resumo copiado"),
    ("Ouvrir un ticket sur GitHub", "Open an issue on GitHub", "Abrir un ticket en GitHub", "Ticket auf GitHub öffnen", "Abrir um chamado no GitHub"),
    ("Watercooling AORUS", "AORUS liquid cooler", "Refrigeración líquida AORUS", "AORUS-Wasserkühlung", "Watercooler AORUS"),
    ("RAM AORUS", "AORUS memory", "Memoria AORUS", "AORUS-Arbeitsspeicher", "Memória AORUS"),
    ("Watercooling introuvable", "Liquid cooler not found", "Refrigeración líquida no encontrada", "Wasserkühlung nicht gefunden", "Watercooler não encontrado"),
    ("À l'essai : personne ne l'a encore essayé avec Prisme. Une seule couleur pour tous les ventilateurs ; l'écran de la pompe ne change pas.", "Experimental: nobody has tried it with Prisme yet. One color for all the fans; the pump screen does not change.", "En pruebas: nadie lo ha probado aún con Prisme. Un solo color para todos los ventiladores; la pantalla de la bomba no cambia.", "Experimentell: Noch niemand hat es mit Prisme ausprobiert. Eine Farbe für alle Lüfter; der Bildschirm der Pumpe ändert sich nicht.", "Em teste: ninguém o experimentou ainda com o Prisme. Uma só cor para todos os ventiladores; a tela da bomba não muda."),
    ("Garde GIGABYTE Control Center ouvert : il envoie la température qui règle la pompe et les ventilateurs. Mets-y l'éclairage du watercooling en couleur fixe. Prisme ne le fermera pas.", "Keep GIGABYTE Control Center open: it sends the temperature that drives the pump and fans. Set the cooler lighting to a static color there. Prisme will not close it.", "Deja abierto GIGABYTE Control Center: envía la temperatura que regula la bomba y los ventiladores. Pon ahí la iluminación de la refrigeración en color fijo. Prisme no lo cerrará.", "Lass GIGABYTE Control Center geöffnet: Es sendet die Temperatur, die Pumpe und Lüfter steuert. Stelle dort die Beleuchtung der Wasserkühlung auf eine feste Farbe. Prisme schließt es nicht.", "Deixe o GIGABYTE Control Center aberto: ele envia a temperatura que regula a bomba e os ventiladores. Coloque lá a iluminação do watercooler em cor fixa. O Prisme não o fechará."),
    ("RAM AORUS DDR5 repérée. OpenRGB ne connaît pour l'instant que la DDR4 : Prisme ne peut pas encore l'éclairer.", "AORUS DDR5 memory found. OpenRGB only knows the DDR4 version for now: Prisme cannot light it yet.", "Memoria AORUS DDR5 detectada. Por ahora OpenRGB solo conoce la DDR4: Prisme aún no puede iluminarla.", "AORUS-DDR5-Speicher gefunden. OpenRGB kennt bisher nur DDR4: Prisme kann ihn noch nicht beleuchten.", "Memória AORUS DDR5 encontrada. Por enquanto o OpenRGB só conhece a DDR4: o Prisme ainda não pode iluminá-la."),
    ("RAM AORUS repérée. Elle passe par OpenRGB : active-le ici.", "AORUS memory found. It works through OpenRGB: turn it on here.", "Memoria AORUS detectada. Funciona mediante OpenRGB: actívalo aquí.", "AORUS-Speicher gefunden. Er läuft über OpenRGB: Schalte es hier ein.", "Memória AORUS encontrada. Ela funciona pelo OpenRGB: ative-o aqui."),
    ("RAM AORUS repérée. Il lui faut PawnIO et OpenRGB ouvert en administrateur : la marche à suivre est dans « Un appareil manque ? ».", "AORUS memory found. It needs PawnIO and OpenRGB opened as administrator: see “Is a device missing?” for the steps.", "Memoria AORUS detectada. Necesita PawnIO y OpenRGB abierto como administrador: los pasos están en «¿Falta algún equipo?».", "AORUS-Speicher gefunden. Er braucht PawnIO und OpenRGB als Administrator: Die Schritte stehen unter „Fehlt ein Gerät?“.", "Memória AORUS encontrada. Ela precisa do PawnIO e do OpenRGB aberto como administrador: os passos estão em “Falta algum aparelho?”."),
    ("Prisme", "Prism", "Prisma", "Prisma", "Prisma"),
    ("Tourbillon", "Vortex", "Torbellino", "Wirbel", "Redemoinho"),
    ("Kaléidoscope", "Kaleidoscope", "Caleidoscopio", "Kaleidoskop", "Caleidoscópio"),
    ("Galaxie", "Galaxy", "Galaxia", "Galaxie", "Galáxia"),
    ("Lampe à lave", "Lava lamp", "Lámpara de lava", "Lavalampe", "Lâmpada de lava"),
    ("Battement de cœur", "Heartbeat", "Latido", "Herzschlag", "Batimento cardíaco"),
    ("Double hélice", "Double helix", "Doble hélice", "Doppelhelix", "Dupla hélice"),
    ("Feux d'artifice", "Fireworks", "Fuegos artificiales", "Feuerwerk", "Fogos de artifício"),
    ("Lucioles", "Fireflies", "Luciérnagas", "Glühwürmchen", "Vaga-lumes"),
    ("Gyrophare", "Beacon", "Sirena", "Blaulicht", "Giroflex"),
    ("Facettes", "Facets", "Facetas", "Facetten", "Facetas"),
    ("Vagues et mouvements", "Waves and motion", "Ondas y movimiento", "Wellen und Bewegung", "Ondas e movimento"),
    ("Nature", "Nature", "Naturaleza", "Natur", "Natureza"),
    ("Formes hypnotiques", "Hypnotic shapes", "Formas hipnóticas", "Hypnotische Formen", "Formas hipnóticas"),
    ("Synthwave", "Synthwave", "Synthwave", "Synthwave", "Synthwave"),
    ("Barbe à papa", "Cotton candy", "Algodón de azúcar", "Zuckerwatte", "Algodão-doce"),
    ("Tropiques", "Tropics", "Trópico", "Tropen", "Trópicos"),
    ("Menthe", "Mint", "Menta", "Minze", "Menta"),
    ("Or", "Gold", "Oro", "Gold", "Ouro"),
    ("Améthyste", "Amethyst", "Amatista", "Amethyst", "Ametista"),
    ("Automne", "Autumn", "Otoño", "Herbst", "Outono"),
    ("Rubis et saphir", "Ruby and sapphire", "Rubí y zafiro", "Rubin und Saphir", "Rubi e safira"),
    ("Pastel", "Pastel", "Pastel", "Pastell", "Pastel"),
    ("Noir et blanc", "Black and white", "Blanco y negro", "Schwarz-Weiß", "Preto e branco"),
    ("Inventer une palette", "Invent a palette", "Inventar una paleta", "Palette erfinden", "Inventar uma paleta"),
    ("Quoi de neuf ?", "What's new?", "¿Qué hay de nuevo?", "Was ist neu?", "O que há de novo?"),
    ("Quoi de neuf dans Prisme {}", "What's new in Prisme {}", "Novedades de Prisme {}", "Neu in Prisme {}", "Novidades do Prisme {}"),
    ("Revoir la visite", "Replay the tour", "Repetir la visita", "Tour wiederholen", "Rever o tour"),
    ("Version {}", "Version {}", "Versión {}", "Version {}", "Versão {}"),
    ("Compris", "Got it", "Entendido", "Verstanden", "Entendi"),
    ("Bienvenue dans Prisme", "Welcome to Prisme", "Te damos la bienvenida a Prisme", "Willkommen bei Prisme", "Boas-vindas ao Prisme"),
    ("Toutes tes lumières au même endroit, et presque rien dans le processeur. Une minute pour voir l'essentiel ?", "All your lights in one place, with almost no CPU use. Got a minute to see the essentials?", "Todas tus luces en un solo sitio, casi sin usar el procesador. ¿Tienes un minuto para ver lo esencial?", "Alle deine Lichter an einem Ort, fast ohne CPU-Last. Hast du eine Minute für das Wichtigste?", "Todas as suas luzes em um só lugar, quase sem usar o processador. Tem um minuto para ver o essencial?"),
    ("Commencer la visite", "Start the tour", "Empezar la visita", "Tour starten", "Começar o tour"),
    ("Plus tard", "Later", "Más tarde", "Später", "Mais tarde"),
    ("Suivant", "Next", "Siguiente", "Weiter", "Próximo"),
    ("Précédent", "Previous", "Anterior", "Zurück", "Anterior"),
    ("Passer la visite", "Skip the tour", "Saltar la visita", "Tour überspringen", "Pular o tour"),
    ("C'est parti", "Let's go", "Empezar", "Los geht's", "Vamos lá"),
    ("Déjà allumés : {}.", "Already on: {}.", "Ya encendidos: {}.", "Bereits an: {}.", "Já ligados: {}."),
    ("Déjà allumés : {} et {} de plus.", "Already on: {} and {} more.", "Ya encendidos: {} y {} más.", "Bereits an: {} und {} weitere.", "Já ligados: {} e mais {}."),
    ("Choisis ce que tu éclaires", "Choose what to light", "Elige qué iluminar", "Wähle, was leuchten soll", "Escolha o que iluminar"),
    ("Allume ici chaque appareil. S'il en manque un, active « Autres appareils (OpenRGB) » en bas de la liste.", "Turn each device on here. If one is missing, turn on “Other devices (OpenRGB)” at the bottom of the list.", "Enciende aquí cada equipo. Si falta alguno, activa «Otros equipos (OpenRGB)» al final de la lista.", "Schalte hier jedes Gerät ein. Fehlt eines, aktiviere „Andere Geräte (OpenRGB)“ unten in der Liste.", "Ligue aqui cada aparelho. Se faltar algum, ative «Outros aparelhos (OpenRGB)» no fim da lista."),
    ("Place-les comme chez toi", "Lay them out like your desk", "Colócalos como en tu escritorio", "Ordne sie an wie bei dir", "Posicione-os como na sua mesa"),
    ("Glisse chaque appareil à sa vraie place. Les effets passent alors de l'un à l'autre sans coupure.", "Drag each device to its real position. Effects then flow from one to the next without a break.", "Arrastra cada equipo a su sitio real. Así los efectos pasan de uno a otro sin cortes.", "Zieh jedes Gerät an seinen echten Platz. So laufen die Effekte nahtlos vom einen zum anderen.", "Arraste cada aparelho para o seu lugar real. Assim os efeitos passam de um para outro sem cortes."),
    ("Choisis une ambiance", "Pick a mood", "Elige un ambiente", "Wähle eine Stimmung", "Escolha um ambiente"),
    ("Un clic sur un profil change tout l'éclairage. Un clic droit permet de le renommer, le copier ou le supprimer.", "Click a profile to change all the lighting. Right-click to rename, copy or delete it.", "Un clic en un perfil cambia toda la iluminación. Con el clic derecho puedes renombrarlo, copiarlo o eliminarlo.", "Ein Klick auf ein Profil ändert die ganze Beleuchtung. Per Rechtsklick kannst du es umbenennen, kopieren oder löschen.", "Um clique em um perfil muda toda a iluminação. Com o botão direito você pode renomear, copiar ou excluir."),
    ("Crée la tienne", "Create your own", "Crea el tuyo", "Erstelle deine eigene", "Crie o seu"),
    ("Ajoute des effets les uns sur les autres, puis règle leurs couleurs et leur vitesse. Ctrl+Z annule toujours.", "Stack effects on top of each other, then set their colors and speed. Ctrl+Z always undoes.", "Superpón efectos y ajusta sus colores y su velocidad. Ctrl+Z siempre deshace.", "Lege Effekte übereinander und stelle Farben und Tempo ein. Strg+Z macht immer rückgängig.", "Sobreponha efeitos e ajuste as cores e a velocidade. Ctrl+Z desfaz sempre."),
    ("Garde la main", "Stay in control", "Ten el control", "Behalte die Kontrolle", "Mantenha o controle"),
    ("La luminosité et l'interrupteur agissent sur tout. Ferme cette fenêtre quand tu veux : l'éclairage continue, et l'icône près de l'horloge la rouvre.", "Brightness and the switch affect everything. Close this window whenever you like: the lighting keeps going, and the icon near the clock reopens it.", "El brillo y el interruptor afectan a todo. Cierra esta ventana cuando quieras: la iluminación sigue y el icono junto al reloj la vuelve a abrir.", "Helligkeit und Schalter wirken auf alles. Schließ dieses Fenster, wann du willst: Das Licht läuft weiter, und das Symbol neben der Uhr öffnet es wieder.", "O brilho e o interruptor afetam tudo. Feche esta janela quando quiser: a iluminação continua e o ícone ao lado do relógio volta a abri-la."),
    ("Dix nouveaux effets", "Ten new effects", "Diez efectos nuevos", "Zehn neue Effekte", "Dez efeitos novos"),
    ("Clique sur l'un d'eux pour l'essayer dans un nouveau profil.", "Click one to try it in a new profile.", "Haz clic en uno para probarlo en un perfil nuevo.", "Klick auf einen, um ihn in einem neuen Profil zu testen.", "Clique em um deles para testá-lo em um perfil novo."),
    ("Vingt palettes", "Twenty palettes", "Veinte paletas", "Zwanzig Paletten", "Vinte paletas"),
    ("Douze de plus, et un bouton qui en invente une nouvelle à chaque clic.", "Twelve more, plus a button that invents a new one with every click.", "Doce más, y un botón que inventa una nueva con cada clic.", "Zwölf weitere, und ein Knopf, der bei jedem Klick eine neue erfindet.", "Mais doze, e um botão que inventa uma nova a cada clique."),
    ("Une interface éclairée par tes LED", "A window lit by your LEDs", "Una interfaz iluminada por tus LED", "Ein Fenster im Licht deiner LEDs", "Uma interface iluminada pelos seus LEDs"),
    ("Les cartes et le menu prennent la lumière de ton éclairage, et tout bouge plus doucement.", "The cards and the menu pick up the glow of your lighting, and everything moves more smoothly.", "Las tarjetas y el menú reciben la luz de tu iluminación, y todo se mueve con más suavidad.", "Karten und Menü nehmen das Licht deiner Beleuchtung auf, und alles bewegt sich sanfter.", "Os cartões e o menu recebem a luz da sua iluminação, e tudo se move com mais suavidade."),
    ("Une visite guidée", "A guided tour", "Una visita guiada", "Eine Einführungstour", "Um tour guiado"),
    ("Elle se relance quand tu veux depuis Réglages.", "Replay it any time from Settings.", "Puedes repetirla cuando quieras desde Ajustes.", "Du kannst sie jederzeit in den Optionen wiederholen.", "Você pode repeti-lo quando quiser em Ajustes."),
    ("À l'allumage du PC", "When the PC turns on", "Al encender el PC", "Beim Einschalten des PCs", "Ao ligar o PC"),
    ("Une lumière fait le tour des LED", "A light runs around the LEDs", "Una luz recorre los LED", "Ein Licht läuft um die LEDs", "Uma luz dá a volta nos LEDs"),
    ("Puis afficher", "Then show", "Después mostrar", "Danach anzeigen", "Depois mostrar"),
    ("Le dernier profil utilisé", "The last profile used", "El último perfil usado", "Das zuletzt genutzte Profil", "O último perfil usado"),
    ("Une couleur fixe...", "A fixed color...", "Un color fijo...", "Eine feste Farbe...", "Uma cor fixa..."),
    ("Couleur fixe", "Fixed color", "Color fijo", "Feste Farbe", "Cor fixa"),
    ("Voir le tour", "Play it now", "Ver el recorrido", "Jetzt abspielen", "Ver agora"),
    ("Le tour part dès l'ouverture de ta session, au réveil du PC et quand tu rallumes l'éclairage. Avant, c'est la carte mère qui commande les LED.", "It plays when you sign in, when the PC wakes up and when you turn the lighting back on. Before that, the motherboard controls the LEDs.", "Se reproduce al iniciar sesión, al reactivar el PC y al volver a encender la iluminación. Antes, la placa base controla los LED.", "Es läuft bei der Anmeldung, beim Aufwachen des PCs und wenn du die Beleuchtung wieder einschaltest. Davor steuert das Mainboard die LEDs.", "Começa ao entrar na sua sessão, ao reativar o PC e ao religar a iluminação. Antes disso, a placa-mãe controla os LEDs."),
    ("Active « Lancer Prisme avec Windows » pour que le tour parte tout seul à l'ouverture de ta session.", "Turn on “Start Prisme with Windows” so it plays by itself when you sign in.", "Activa «Iniciar Prisme con Windows» para que empiece solo al iniciar sesión.", "Aktiviere „Prisme mit Windows starten“, damit es bei der Anmeldung von selbst läuft.", "Ative «Iniciar o Prisme com o Windows» para que comece sozinho ao entrar na sua sessão."),
    ("Un tour de lumière à l'allumage", "A lap of light at power-on", "Un recorrido de luz al encender", "Eine Lichtrunde beim Einschalten", "Uma volta de luz ao ligar"),
    ("Quand le PC démarre, se réveille ou que tu rallumes l'éclairage, une lumière fait le tour de tes LED puis laisse place à ton profil.", "When the PC starts, wakes up or you turn the lighting back on, a light runs around your LEDs, then your profile takes over.", "Cuando el PC arranca, se reactiva o vuelves a encender la iluminación, una luz recorre tus LED y deja paso a tu perfil.", "Wenn der PC startet, aufwacht oder du die Beleuchtung wieder einschaltest, läuft ein Licht um deine LEDs, dann folgt dein Profil.", "Quando o PC liga, é reativado ou você religa a iluminação, uma luz dá a volta nos seus LEDs e dá lugar ao seu perfil."),
    ("Ta couleur de départ", "Your starting color", "Tu color de inicio", "Deine Startfarbe", "Sua cor inicial"),
    ("Dans Réglages, choisis la couleur fixe ou le profil qui s'affiche après le tour.", "In Settings, choose the fixed color or the profile shown after the lap.", "En Ajustes, elige el color fijo o el perfil que aparece después del recorrido.", "Wähle in den Optionen die feste Farbe oder das Profil, das nach der Runde erscheint.", "Em Ajustes, escolha a cor fixa ou o perfil que aparece depois da volta."),
    ("La mise à jour n'a pas abouti. Réessaie, ou télécharge-la sur la page des versions.", "The update did not complete. Try again, or download it from the releases page.", "La actualización no se ha completado. Inténtalo de nuevo o descárgala desde la página de versiones.", "Das Update wurde nicht abgeschlossen. Versuche es erneut oder lade es von der Versionsseite herunter.", "A atualização não foi concluída. Tente de novo ou baixe-a na página de versões."),
    ("La fenêtre de Prisme ne peut pas s'ouvrir : la carte graphique ne répond pas. Installe ou mets à jour son pilote. L'éclairage, lui, continue.", "The Prisme window cannot open: the graphics card is not responding. Install or update its driver. Your lighting keeps running.", "La ventana de Prisme no se puede abrir: la tarjeta gráfica no responde. Instala o actualiza su controlador. La iluminación sigue funcionando.", "Das Prisme-Fenster lässt sich nicht öffnen: Die Grafikkarte antwortet nicht. Installiere oder aktualisiere ihren Treiber. Die Beleuchtung läuft weiter.", "A janela do Prisme não abre: a placa de vídeo não responde. Instale ou atualize o driver dela. A iluminação continua funcionando."),
    ("La première version complète", "The first complete version", "La primera versión completa", "Die erste vollständige Version", "A primeira versão completa"),
    ("Pas de nouveauté cette fois : tout le code a été relu, et ce qui clochait est corrigé.", "Nothing new this time: all the code was reviewed, and what was wrong is fixed.", "Esta vez no hay novedades: se ha revisado todo el código y se ha corregido lo que fallaba.", "Diesmal nichts Neues: Der gesamte Code wurde durchgesehen und was nicht stimmte, ist behoben.", "Nada de novo desta vez: todo o código foi revisado e o que estava errado foi corrigido."),
    ("Éteint veut dire éteint", "Off means off", "Apagado significa apagado", "Aus heißt aus", "Desligado é desligado"),
    ("Si l'éclairage est coupé quand le PC démarre, les LED s'éteignent vraiment au lieu de garder leur couleur d'usine.", "If the lighting is off when the PC starts, the LEDs really turn off instead of keeping their factory color.", "Si la iluminación está apagada al encender el PC, los LED se apagan de verdad en lugar de conservar su color de fábrica.", "Ist die Beleuchtung beim Start des PCs aus, gehen die LEDs wirklich aus, statt ihre Werksfarbe zu behalten.", "Se a iluminação estiver desligada quando o PC iniciar, os LEDs se apagam de verdade em vez de manter a cor de fábrica."),
    ("Tes réglages sont protégés", "Your settings are protected", "Tus ajustes están protegidos", "Deine Einstellungen sind geschützt", "Seus ajustes estão protegidos"),
    ("Une coupure de courant ou un fichier abîmé ne fait plus perdre tes profils.", "A power cut or a damaged file no longer makes you lose your profiles.", "Un corte de luz o un archivo dañado ya no te hace perder tus perfiles.", "Ein Stromausfall oder eine beschädigte Datei kostet dich keine Profile mehr.", "Uma queda de energia ou um arquivo danificado não faz mais você perder seus perfis."),
    ("À l'aise sur un petit écran", "At home on a small screen", "Cómodo en una pantalla pequeña", "Passt auch auf kleine Bildschirme", "À vontade em telas pequenas"),
    ("La fenêtre peut être bien plus petite, et tout y reste accessible.", "The window can be much smaller, and everything stays within reach.", "La ventana puede ser mucho más pequeña y todo sigue a mano.", "Das Fenster kann viel kleiner sein, und alles bleibt erreichbar.", "A janela pode ser bem menor, e tudo continua ao alcance."),
    ("Ouvrir Prisme", "Open Prisme", "Abrir Prisme", "Prisme öffnen", "Abrir o Prisme"),
    ("Éclairage allumé", "Lights on", "Luces encendidas", "Licht an", "Luzes acesas"),
    ("Quitter", "Quit", "Salir", "Beenden", "Sair"),
];

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Lang; 4] = [Lang::En, Lang::Es, Lang::De, Lang::Pt];

    #[test]
    fn tableau_coherent() {
        let mut keys: Vec<_> = TEXTS.iter().map(|e| e.0).collect();
        keys.sort();
        keys.windows(2).for_each(|w| assert_ne!(w[0], w[1], "clé en double"));
        for e in TEXTS {
            for l in 1..5 {
                let t = pick(e, l);
                assert!(!t.is_empty() && t.matches("{}").count() == e.0.matches("{}").count(), "{} : {t}", e.0);
                // traduire deux fois ne change plus rien
                assert_eq!(find(t).map_or(t, |x| pick(x, l)), t, "{} : {t}", e.0);
            }
            assert!(!pick(e, 1).chars().any(|c| "éèêàâçùûôîœ«»".contains(c)), "anglais : {}", e.1);
        }
    }
    #[test]
    fn messages_composes() {
        set(Lang::En);
        assert_eq!(msg("Connecté, micrologiciel 2.0.6"), "Connected, firmware 2.0.6");
        assert_eq!(msg("TRYX Control utilise cet écran. Ferme-le pour que Prisme prenne la main."), "TRYX Control is using this screen. Close it so Prisme can take over.");
        assert_eq!(msg("L'écran ne répond plus (l'écran s'est déconnecté)."), "The screen stopped responding (the screen disconnected).");
        assert_eq!(msg("ligne 3 : fonction inconnue « sni »"), "line 3: unknown function “sni”");
        assert_eq!(msg("Mon setup à moi"), "Mon setup à moi");
        assert_eq!(tf("Profil « {} » supprimé", &["Musique"]), "Profile “Musique” deleted", "les noms choisis restent tels quels");
        set(Lang::Fr);
        assert_eq!(msg("Connecté, micrologiciel 2.0.6"), "Connecté, micrologiciel 2.0.6");
    }
    #[test]
    fn changer_de_langue_renomme_les_profils_fournis() {
        set(Lang::Fr);
        let mut c = Config::default();
        let start = c.clone();
        c.profiles[2].name = "À moi".into();
        c.rules.push(crate::model::Rule { exe: "jeu.exe".into(), profile: "Aurore".into() });
        let own = c.clone();
        for l in ALL {
            set(l);
            rename_known(&mut c);
            assert_eq!((c.active.as_str(), c.rules[0].profile.as_str()), (tr("Aurore"), tr("Aurore")));
            assert_eq!(c.profiles[2].name, "À moi");
            let mut again = c.clone();
            again.normalize();
            assert!(again == c);
        }
        set(Lang::Fr);
        rename_known(&mut c);
        assert!(c == own, "le retour au français ne perd rien");
        assert!(start.profiles.iter().all(|p| NAMES.contains(&p.name.as_str()) || p.name == "Script"));
    }
    #[test]
    fn premier_lancement_dans_chaque_langue() {
        for l in ALL {
            set(l);
            assert_eq!(crate::model::presets()[1].name, tr("Arc-en-ciel"));
            assert!(date().chars().count() > 5, "{}", date());
        }
        // une configuration d'avant les langues reste en français
        let c: crate::model::Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.lang, Lang::Fr);
    }
}
