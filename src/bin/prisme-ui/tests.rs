//! Tests de l'interface complète, sans fenêtre, sans moteur et sans toucher à la configuration.
use super::*;
use prisme::rivals::by_id;
use prisme::screens::canvas::bounds;
use prisme::screens::{layouts, Back, Found, Info, Link as ScreenLink, Look, Panel, Phase, Screen, State, Stored, PANEL_INFOS, PANEL_MAX};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use std::sync::atomic::{AtomicU32, Ordering};

type H = Harness<'static, App>;

fn open_with(size: Vec2, edit: impl FnOnce(&mut App)) -> H {
    build(size, false, edit)
}
/// `any_text` : accepte les caractères qu'aucune police ne sait dessiner.
fn build(size: Vec2, any_text: bool, edit: impl FnOnce(&mut App)) -> H {
    build_kept(size, any_text, Default::default(), edit)
}
fn build_kept(size: Vec2, any_text: bool, kept: shots::Textures, edit: impl FnOnce(&mut App)) -> H {
    static N: AtomicU32 = AtomicU32::new(0);
    let name = format!("PrismeTest{}x{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let mut app = App::new(Ipc::named(&name).unwrap(), Board::named(&name).unwrap(), false);
    app.cfg.lang = Lang::Fr;
    edit(&mut app);
    let mut b = Harness::builder().with_size(size).with_step_dt(1.0 / 30.0).with_context_setup(theme::install).renderer(shots::Keep(kept));
    // un Windows réduit (serveur de test) peut ne pas avoir la police d'icônes
    let icons = ["SegoeIcons.ttf", "segmdl2.ttf"].iter().any(|f| std::path::Path::new("C:/Windows/Fonts").join(f).exists());
    if any_text || !icons {
        b = b.allow_missing_glyphs();
    }
    let mut h = b.build_ui_state(
        |ui, app: &mut App| {
            // jouer le rôle du moteur : une image arc-en-ciel et un état « tout est branché »
            let t = ui.input(|i| i.time) as f32;
            let frame: Vec<Rgb> = app.leds.iter().map(|l| expr::hsv(l.x + t * 0.2, 0.9, 1.0).map(|v| (v * 255.0) as u8)).collect();
            app.ipc.put_status(Status { kb: 1, mobo: 1, al80: 2, aio: 1, fps: 30.0, cpu: 0.0003, mem: 2_400_000, ..Default::default() }, &frame);
            app.draw(ui);
        },
        app,
    );
    h.run_steps(8);
    h
}
fn open() -> H {
    open_with(vec2(1280.0, 820.0), |_| {})
}
fn click(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(12);
}
fn names(h: &H) -> Vec<String> {
    h.state().cfg.profiles.iter().map(|p| p.name.clone()).collect()
}
fn layers(h: &H) -> Vec<Effect> {
    let a = h.state();
    a.cfg.profiles[a.cur()].layers.iter().map(|l| l.effect).collect()
}
fn drag(h: &mut H, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run_steps(2);
    h.drag_at(from);
    h.run_steps(2);
    for k in 1..=8 {
        h.hover_at(from + (to - from) * (k as f32 / 8.0));
        h.run_steps(2);
    }
    h.drop_at(to);
    h.run_steps(20);
}
fn check(h: &H) {
    let a = h.state();
    let c = &a.cfg;
    assert!(c.profiles.iter().any(|p| p.name == c.active), "profil actif inexistant");
    let mut n = names(h);
    n.sort();
    n.dedup();
    assert_eq!(n.len(), c.profiles.len(), "deux profils du même nom");
    let mut again = c.clone();
    again.normalize();
    assert!(again == *c, "configuration hors limites");
    let l = c.profiles[a.cur()].layers.len();
    assert!(a.sel == 0 || a.sel < l, "calque {} choisi sur {l}", a.sel);
    let mut ids = a.ids.clone();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), a.ids.len(), "identités de calques en double");
}

#[test]
fn etat_affiche() {
    let mut h = open();
    click(&mut h, "Réglages");
    h.get_by_label("Wooting 80HE connecté");
    h.get_by_label("Carte mère connecté");
    h.get_by_label("Coût du moteur 0,03 %, 2,3 Mo");
    assert!(h.query_by_label("OpenRGB connecté").is_none(), "OpenRGB désactivé ne doit pas apparaître");
}

#[test]
fn changer_de_profil_puis_annuler_et_retablir() {
    let mut h = open();
    let first = h.state().cfg.active.clone();
    click(&mut h, "Braise");
    assert_eq!(h.state().cfg.active, "Braise");
    let (_, sent) = h.state().ipc.get_config().unwrap();
    assert_eq!(sent.active, "Braise", "le moteur doit recevoir le changement");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(4);
    assert_eq!(h.state().cfg.active, first);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run_steps(4);
    assert_eq!(h.state().cfg.active, "Braise");
    click(&mut h, "Annuler (Ctrl+Z)");
    assert_eq!(h.state().cfg.active, first);
    check(&h);
}

#[test]
fn renommer_suit_les_regles_et_evite_les_doublons() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| a.cfg.rules.push(Rule { exe: "jeu.exe".into(), profile: "Braise".into() }));
    click(&mut h, "Braise");
    h.get_by_label("Braise").focus();
    h.run_steps(2);
    h.key_press(Key::F2);
    h.run_steps(4);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    h.get_by_label("Nom du profil").type_text("Aurore");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(6);
    assert_eq!(h.state().cfg.active, "Aurore 2");
    assert_eq!(h.state().cfg.rules[0].profile, "Aurore 2");
    check(&h);
}

#[test]
fn supprimer_un_profil_puis_revenir() {
    let mut h = open();
    let before = names(&h);
    h.get_by_label("Braise").click_secondary();
    h.run_steps(6);
    click(&mut h, "Supprimer");
    assert_eq!(names(&h).len(), before.len() - 1);
    click(&mut h, "Annuler la suppression");
    assert_eq!(names(&h), before);
    check(&h);
}

#[test]
fn la_galerie_propose_chaque_effet_une_fois() {
    let mut all: Vec<_> = panels::FAMILIES.iter().flat_map(|f| f.1.iter().map(|e| e.label())).collect();
    let mut want: Vec<_> = Effect::ALL.iter().map(|e| e.label()).collect();
    all.sort();
    want.sort();
    assert_eq!(all, want);
}

#[test]
fn ajouter_et_changer_un_effet() {
    let mut h = open_with(vec2(1280.0, 1700.0), |_| {});
    let n = layers(&h).len();
    click(&mut h, "Ajouter un effet");
    click(&mut h, Effect::Plasma.label());
    assert_eq!(layers(&h).len(), n + 1);
    assert_eq!(*layers(&h).last().unwrap(), Effect::Plasma);
    assert_eq!(h.state().sel, n);
    assert!(h.state().pick.is_none());
    click(&mut h, "Changer d'effet");
    click(&mut h, Effect::Wave.label());
    assert_eq!(*layers(&h).last().unwrap(), Effect::Wave);
    click(&mut h, "Changer d'effet");
    h.key_press(Key::Escape);
    h.run_steps(6);
    assert!(h.state().pick.is_none(), "Échap ferme la galerie");
    check(&h);
}

#[test]
fn nouveaux_profils() {
    let mut h = open();
    let n = names(&h).len();
    click(&mut h, "Nouveau profil");
    click(&mut h, "Profil vide");
    assert_eq!(h.state().cfg.active, "Mon profil");
    assert!(layers(&h).is_empty());
    h.get_by_label("Ce profil est vide : tes LED restent éteintes. Ajoute un effet pour commencer.");
    click(&mut h, "Nouveau profil");
    click(&mut h, "Copie du profil actif");
    assert_eq!(names(&h).len(), n + 2);
    check(&h);
}

#[test]
fn importer_un_profil() {
    let mut h = open();
    let json = serde_json::to_string(&presets()[2]).unwrap();
    h.state_mut().import = Some((r#"{"name": 3}"#.into(), String::new()));
    h.run_steps(6);
    click(&mut h, "Ajouter ce profil");
    h.get_by_label_contains("n'est pas un profil valide");
    h.state_mut().import = Some((json, String::new()));
    h.run_steps(3);
    click(&mut h, "Ajouter ce profil");
    assert_eq!(h.state().cfg.active, format!("{} 2", presets()[2].name));
    check(&h);
}

fn three_layers() -> H {
    open_with(vec2(1280.0, 820.0), |a| {
        let i = a.cur();
        a.cfg.profiles[i].layers = [Effect::Solid, Effect::Wave, Effect::Fire].map(Layer::new).to_vec();
    })
}

#[test]
fn deplacer_un_calque_a_la_souris() {
    let mut h = three_layers();
    // affichés de haut en bas : Feu, Vague, Uni
    let title = |e: Effect| format!("Calque {}", e.label());
    let a = h.get_by_label(&title(Effect::Fire)).rect();
    let b = h.get_by_label(&title(Effect::Solid)).rect();
    drag(&mut h, a.left_center() + vec2(200.0, 0.0), b.left_center() + vec2(200.0, 4.0));
    assert_eq!(layers(&h), [Effect::Fire, Effect::Solid, Effect::Wave]);
    assert_eq!(h.state().sel, 0, "le calque déplacé reste sélectionné");
    assert!(h.state().lift.is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(4);
    assert_eq!(layers(&h), [Effect::Solid, Effect::Wave, Effect::Fire], "un déplacement s'annule d'un coup");
    check(&h);
}

#[test]
fn calques_au_clavier() {
    let mut h = three_layers();
    let wave = format!("Calque {}", Effect::Wave.label());
    h.get_by_label(&wave).focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    h.run_steps(6);
    assert_eq!(layers(&h), [Effect::Solid, Effect::Fire, Effect::Wave]);
    h.key_press(Key::Delete);
    h.run_steps(6);
    assert_eq!(layers(&h), [Effect::Solid, Effect::Fire]);
    check(&h);
}

#[test]
fn une_reglette_compte_pour_une_seule_annulation() {
    let mut h = open_with(vec2(1280.0, 1600.0), |_| {});
    click(&mut h, "Plus de réglages");
    let steps = h.state().undo.len();
    let r = h.get_by_role_and_label(accesskit::Role::Slider, "Opacité").rect();
    drag(&mut h, r.right_center() - vec2(8.0, 0.0), r.right_center() - vec2(140.0, 0.0));
    let a = h.state();
    let o = a.cfg.profiles[a.cur()].layers[0].opacity;
    assert!((0.1..0.7).contains(&o), "opacité {o}");
    assert_eq!(a.undo.len(), steps + 1);
}

#[test]
fn placer_un_appareil() {
    let mut h = open();
    click(&mut h, "Appareils");
    let z = h.state().cfg.zones["kb"].clone();
    let (o, s) = (h.state().scene.min, h.state().scene.width());
    let c = o + vec2(z.x + z.w / 2.0, z.y + z.h / 2.0) * s;
    drag(&mut h, c, c + vec2(40.0, -20.0));
    let n = &h.state().cfg.zones["kb"];
    assert!((n.x - z.x - 40.0 / s).abs() < 0.02 && (n.y - z.y + 20.0 / s).abs() < 0.02, "{:?} -> {:?}", (z.x, z.y), (n.x, n.y));
    check(&h);
}

#[test]
fn eteindre_toutes_les_zones_ne_rallume_pas_tout() {
    let mut h = open_with(vec2(1280.0, 2400.0), |_| {});
    click(&mut h, "Plus de réglages");
    for n in ["Wooting 80HE", "Bande D_LED1", "Bande D_LED2", "Connecteur LED_C1", "Connecteur LED_C2", "Ventirad LED_CPU"] {
        click(&mut h, n);
    }
    let a = h.state();
    let l = &a.cfg.profiles[a.cur()].layers[0];
    assert!(!l.enabled && l.zones.len() == 1, "{} {:?}", l.enabled, l.zones);
    check(&h);
}

#[test]
fn sans_appareil_la_scene_guide_l_utilisateur() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| {
        a.cfg.zones.values_mut().for_each(|z| z.enabled = false);
        a.leds = layout::build(&a.cfg);
    });
    click(&mut h, "Voir les appareils");
    assert!(h.state().tab == Tab::Devices);
}

#[test]
fn chaque_effet_dans_chaque_onglet_et_chaque_taille() {
    for size in [vec2(SMALLEST[0], SMALLEST[1]), vec2(1280.0, 820.0), vec2(2560.0, 1440.0)] {
        let mut h = open_with(size, |_| {});
        for &e in Effect::ALL {
            let a = h.state_mut();
            let i = a.cur();
            a.cfg.profiles[i].layers = vec![Layer::new(e)];
            a.sel = 0;
            h.run_steps(2);
        }
        for t in [Tab::Devices, Tab::Screens, Tab::Settings] {
            h.state_mut().tab = t;
            h.run_steps(4);
        }
        check(&h);
    }
}

// ---------------------------------------------------------------- Écrans

fn three_screens() -> Vec<Found> {
    let f = |id: &str, name: &str, link, size, supported| Found { id: id.into(), name: name.into(), what: "Écran", link, size, tested: false, supported };
    vec![
        f("tryx", "TRYX PANORAMA", ScreenLink::Tryx, (2240, 1080), true),
        f("usb-0416-5302", "Thermalright 480", ScreenLink::Usb { vid: 0x0416, pid: 0x5302 }, (480, 480), true),
        f("al80", "YUNZII AL80", ScreenLink::Al80, (96, 160), true),
        f("usb-1e71-300c", "NZXT Kraken", ScreenLink::Usb { vid: 0x1e71, pid: 0x300c }, (640, 640), false),
    ]
}
fn on_screen(id: &str) -> H {
    let mut h = open_with(vec2(1280.0, 820.0), |a| {
        a.screens.found = three_screens();
        a.screens.id = id.into();
    });
    click(&mut h, "Écrans");
    h
}
const LCD: &str = "usb-0416-5302";

#[test]
fn sans_ecran_l_onglet_explique() {
    let mut h = open();
    click(&mut h, "Écrans");
    h.get_by_label("Écrans pris en charge");
    assert!(h.state().cfg.screens.is_empty());
}

#[test]
fn regarder_un_ecran_ne_change_rien() {
    let mut h = on_screen("tryx");
    for f in three_screens() {
        h.get_by_role_and_label(accesskit::Role::Tab, &f.name).click();
        h.run_steps(12);
        assert_eq!(h.state().screens.id, f.id);
    }
    assert!(h.state().cfg.screens.is_empty(), "un écran jamais réglé ne doit rien écrire");
    // le modèle non pilotable n'a pas d'interrupteur
    assert!(h.query_by_label("Piloter cet écran").is_none());
}

#[test]
fn activer_et_composer_un_ecran() {
    let mut h = on_screen(LCD);
    click(&mut h, "Piloter cet écran");
    assert!(h.state().cfg.screens[LCD].on);
    for (name, widgets) in layouts() {
        h.get_all_by_label(name).next().unwrap().click();
        h.run_steps(12);
        assert_eq!(h.state().cfg.screens[LCD].widgets, widgets, "{name}");
    }
    let n = h.state().cfg.screens[LCD].widgets.len();
    click(&mut h, "Ajouter");
    click(&mut h, Info::Ram.label());
    let w = &h.state().cfg.screens[LCD].widgets;
    assert_eq!((w.len(), w.last().unwrap().info, h.state().screens.item), (n + 1, Info::Ram, n));
    check(&h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(12);
    assert_eq!(h.state().cfg.screens[LCD].widgets.len(), n, "annuler rend l'état d'avant");
}

#[test]
fn vitesse_douce_dans_les_deux_sens() {
    let mut h = open();
    let i = h.state().cur();
    h.state_mut().cfg.profiles[i].layers = vec![Layer::new(Effect::Wave)];
    h.state_mut().select(0);
    h.run_steps(6);
    let speed = |h: &H| h.state().cfg.profiles[i].layers[0].speed;
    let r = h.get_by_role_and_label(accesskit::Role::Slider, "Vitesse").rect();
    let mut go = |x: f32| {
        let p = pos2(r.left() + r.width() * x, r.center().y);
        drag(&mut h, p + vec2(4.0, 0.0), p);
        speed(&h)
    };
    // à un quart du rail, de chaque côté : la même allure raisonnable, en sens inverse
    let (a, b) = (go(0.25), go(0.75));
    assert!((-0.95..-0.6).contains(&a) && (a + b).abs() < 0.08, "{a} {b}");
    assert!(go(0.45).abs() < 0.06, "tout près du milieu, presque arrêté");
    assert!(go(0.0) < -2.8);
}

fn stick(ddr: u8) -> Vec<prisme::ram::Stick> {
    vec![prisme::ram::Stick { maker: "GIGABYTE".into(), part: "GP-AR36C18S8K2HU416R".into(), ddr }]
}
#[test]
fn watercooling_et_ram_aorus() {
    let mut h = open_with(vec2(1280.0, 2400.0), |_| {});
    assert!(!h.state().cfg.zones[AIO].enabled, "rien n'apparaît chez ceux qui ne l'ont pas");
    h.state_mut().ram = stick(4);
    click(&mut h, "Appareils");
    h.get_by_label_contains("active-le ici");
    click(&mut h, "Watercooling AORUS");
    assert!(h.state().cfg.zones[AIO].enabled);
    h.get_by_label_contains("Garde GIGABYTE Control Center ouvert");
    check(&h);
    h.state_mut().cfg.openrgb = true;
    h.run_steps(6);
    h.get_by_label_contains("Il lui faut PawnIO");
    h.state_mut().ram = stick(5);
    h.run_steps(6);
    h.get_by_label_contains("ne connaît pour l'instant que la DDR4");
}

#[test]
fn signaler_un_probleme() {
    let mut h = open();
    click(&mut h, "Réglages");
    click(&mut h, "Signaler un problème");
    assert!(h.state().report.as_ref().unwrap().contains(env!("CARGO_PKG_VERSION")));
    click(&mut h, "Copier le résumé");
    assert_eq!(h.state().toast.as_ref().unwrap().0, "Résumé copié");
    check(&h);
    h.get_all_by_label("Fermer").last().unwrap().click();
    h.run_steps(12);
    assert!(h.state().report.is_none());
}

#[test]
fn mise_a_jour_proposee_mais_jamais_cherchee_sans_accord() {
    let mut h = open();
    assert!(!h.state().cfg.updates, "Internet seulement si l'utilisateur le veut");
    h.state_mut().updates.found = Some(prisme::update::Release { version: "9.9.9".into(), ..Default::default() });
    h.run_steps(6);
    click(&mut h, "Prisme 9.9.9 est disponible");
    assert!(h.state().tab == Tab::Settings);
    h.get_by_label("Mettre à jour");
    click(&mut h, "Chercher à chaque ouverture de cette fenêtre");
    assert!(h.state().cfg.updates);
    check(&h);
}

#[test]
fn ecran_du_clavier() {
    let mut h = on_screen("al80");
    click(&mut h, "Piloter cet écran");
    // activer seulement : l'horloge, sans image à écrire
    assert!(h.state().cfg.screens["al80"].on && !h.state().cfg.screens["al80"].picture);
    assert!(h.query_by_label("Mises en page").is_none());
    click(&mut h, "Mon image");
    assert!(h.state().cfg.screens["al80"].picture);
    click(&mut h, "Température");
    assert_eq!(h.state().cfg.screens["al80"].widgets[0].info, Info::GpuTemp);
    click(&mut h, "Ajouter");
    assert!(h.query_by_label(Info::Time.label()).is_none() && h.query_by_label(Info::Ram.label()).is_some());
    check(&h);
}

#[test]
fn glisser_et_agrandir_un_element() {
    let mut h = on_screen(LCD);
    h.state_mut().cfg.screens.insert(LCD.into(), Screen {
        widgets: vec![prisme::screens::Widget { info: Info::Cpu, look: Look::Ring, x: 0.5, y: 0.5, size: 0.3, ..Default::default() }],
        ..Default::default()
    });
    h.run_steps(4);
    let r = h.state().screens.at;
    let get = |h: &H| h.state().cfg.screens[LCD].widgets[0].clone();
    drag(&mut h, r.center(), r.center() + vec2(-0.25, 0.2) * r.size());
    let w = get(&h);
    assert!((w.x - 0.25).abs() < 0.04 && (w.y - 0.7).abs() < 0.04, "{w:?}");
    // retour près du milieu : aimanté
    drag(&mut h, r.min + vec2(0.25, 0.7) * r.size(), r.center() + vec2(3.0, 3.0));
    let w = get(&h);
    assert_eq!((w.x, w.y), (0.5, 0.5));
    let b = bounds(&w, 480, 480, 3);
    let corner = r.min + vec2(b[2], b[3]) * (r.width() / 480.0);
    drag(&mut h, corner, corner + vec2(40.0, 40.0));
    assert!(get(&h).size > 0.35, "{:?}", get(&h));
    assert_eq!((get(&h).x, get(&h).y), (0.5, 0.5), "agrandir ne déplace pas");
}

#[test]
fn ecran_tryx() {
    let mut h = on_screen("tryx");
    let name = "2026-12-25_23-01-20-048.png.h264_2240x1080";
    let put = |h: &mut H| {
        let s = State { stored: vec![Stored { name: name.into(), size: 2_500_000, preset: false }], light: Some(70), power: Some(true), ..State::new(Phase::On, "Connecté") };
        h.state().screens.board.put(&[("tryx".to_string(), s)].into());
        std::thread::sleep(Duration::from_millis(220));
        h.run_steps(12);
    };
    put(&mut h);
    click(&mut h, "Piloter cet écran");
    put(&mut h);
    h.get_by_label("Connecté");
    // activer seulement : l'écran garde ses propres réglages
    assert_eq!(h.state().cfg.screens["tryx"].panel, Panel::default());
    click(&mut h, "Image du 25/12 à 23:01");
    assert_eq!(h.state().cfg.screens["tryx"].panel.stored, name);
    let mut n = 0;
    for i in PANEL_INFOS {
        h.get_by_label(i.label()).click();
        h.run_steps(12);
        n += 1;
        assert_eq!(h.state().cfg.screens["tryx"].panel.infos.len(), n.min(PANEL_MAX));
    }
    check(&h);
}

#[test]
fn animations_coupees() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| a.cfg.animations = false);
    assert_eq!(motion(&h.ctx), 0.0);
    click(&mut h, "Braise");
    click(&mut h, "Réglages");
    click(&mut h, "Animations de cette fenêtre");
    assert!(motion(&h.ctx) > 0.0);
}

/// Des milliers de gestes au hasard : rien ne doit planter, se bloquer ni abîmer la configuration.
fn monkey(seed: u32) {
    let (tx, rx) = std::sync::mpsc::channel();
    let t = std::thread::spawn(move || {
        let mut h = build(vec2(1280.0, 820.0), true, |a| {
            a.screens.found = three_screens();
            if seed.is_multiple_of(2) {
                (a.tab, a.screens.id) = (Tab::Screens, "usb-0416-5302".into());
            }
        });
        let mut s = seed;
        let mut rnd = |n: u32| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) % n
        };
        for k in 0..500 {
            let p = pos2(rnd(1280) as f32, rnd(820) as f32);
            match rnd(12) {
                0..=6 => {
                    h.hover_at(p);
                    h.step();
                    h.drag_at(p);
                    h.step();
                    if rnd(3) == 0 {
                        h.hover_at(pos2(rnd(1280) as f32, rnd(820) as f32));
                        h.run_steps(2);
                    }
                    h.drop_at(p);
                }
                7 => {
                    for pressed in [true, false] {
                        h.event(Event::PointerButton { pos: p, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
                    }
                }
                8 => h.key_press([Key::Tab, Key::Escape, Key::Enter, Key::Delete, Key::F2, Key::Space][rnd(6) as usize]),
                9 => h.key_press_modifiers(Modifiers::COMMAND, [Key::Z, Key::Y][rnd(2) as usize]),
                10 => h.event(Event::Text(["a", "é", "9", "#", "😀", "\u{0}"][rnd(6) as usize].into())),
                _ => h.key_press_modifiers(Modifiers::ALT, [Key::ArrowUp, Key::ArrowDown][rnd(2) as usize]),
            }
            h.run_steps(2);
            if k % 10 == 0 {
                check(&h);
            }
        }
        check(&h);
        let _ = tx.send(());
    });
    match rx.recv_timeout(Duration::from_secs(90)) {
        Ok(()) => {}
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("interface bloquée (graine {seed})"),
        Err(_) => std::panic::resume_unwind(t.join().unwrap_err()),
    }
}
#[test]
fn gestes_au_hasard_1() {
    monkey(1);
}
#[test]
fn gestes_au_hasard_2() {
    monkey(2026);
}
#[test]
fn gestes_au_hasard_3() {
    monkey(777);
}
#[test]
fn gestes_au_hasard_4() {
    monkey(90_210);
}

/// Captures à regarder : `PRISME_CAPTURES` donne le dossier, `PRISME_CAPTURES_REEL` lit les vrais écrans (lecture seule).
#[test]
fn captures() {
    let Ok(dir) = std::env::var("PRISME_CAPTURES") else { return };
    let real = std::env::var("PRISME_CAPTURES_REEL").is_ok();
    let shot = |name: &str, id: &str, size: Vec2, hover: bool, edit: &dyn Fn(&mut App)| {
        let kept = shots::Textures::default();
        let mut h = build_kept(size, true, kept.clone(), |a| {
            if let Some(l) = std::env::var("PRISME_LANGUE").ok().and_then(|l| Lang::ALL.iter().find(|x| format!("{x:?}") == l)) {
                a.cfg.lang = *l;
                lang::set(*l);
                lang::rename_known(&mut a.cfg);
            }
            a.screens.found = three_screens();
            (a.tab, a.screens.id) = (Tab::Screens, id.into());
            a.screens.live = prisme::screens::Live { cpu: 0.23, ram: 0.41, gpu: Some(0.62), temp: Some(58.0), time: "21:47".into(), date: "samedi 26 décembre".into() };
            // la lumière est déjà installée
            a.born = Instant::now().checked_sub(Duration::from_secs(9)).unwrap();
            edit(a);
        });
        if hover {
            let r = h.state().screens.at;
            h.hover_at(r.center());
        }
        h.run_steps(30);
        let img = shots::draw(&h.ctx, h.output().shapes.clone(), &kept, h.ctx.pixels_per_point());
        img.save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    };
    let std = vec2(1280.0, 820.0);
    let layout = |n: usize, back| Screen { on: true, back, widgets: layouts()[n].1.clone(), ..Default::default() };
    std::thread::scope(|s| {
        for (n, t) in [("effet", Tab::Layer), ("appareils", Tab::Devices), ("reglages", Tab::Settings)] {
            s.spawn(move || shot(n, "", std, false, &|a| a.tab = t));
        }
        s.spawn(|| shot("aorus", "", vec2(1280.0, 1300.0), false, &|a| {
            a.tab = Tab::Devices;
            a.ram = stick(4);
            a.cfg.zones.iter_mut().for_each(|(k, z)| z.enabled = matches!(k.as_str(), "kb" | AIO));
            a.leds = layout::build(&a.cfg);
        }));
        s.spawn(|| shot("signalement", "", std, false, &|a| {
            a.tab = Tab::Settings;
            a.make_report();
        }));
        s.spawn(|| shot("maj", "", std, false, &|a| {
            a.tab = Tab::Settings;
            a.updates.found = Some(prisme::update::Release { version: "9.9.9".into(), ..Default::default() });
        }));
        s.spawn(|| shot("arc", "", std, false, &|a| {
            a.tab = Tab::Layer;
            a.add_profile(Profile { name: "Mon profil".into(), layers: presets()[2].layers.clone(), ..Default::default() });
        }));
        for n in 0..=5 {
            s.spawn(move || shot(&format!("visite{n}"), "", std, false, &|a| (a.tab, a.tour) = (Tab::Layer, Some(n))));
        }
        s.spawn(|| shot("visite-petit", "", vec2(1020.0, 660.0), false, &|a| (a.tab, a.tour) = (Tab::Layer, Some(4))));
        s.spawn(|| shot("nouveau", "", std, false, &|a| {
            a.tab = Tab::Layer;
            (a.cfg.seen, a.news) = ("0.8.0".into(), true);
        }));
        s.spawn(|| shot("nouveau-petit", "", vec2(1020.0, 660.0), false, &|a| {
            a.tab = Tab::Layer;
            (a.cfg.seen, a.news) = ("0.8.0".into(), true);
        }));
        let small = vec2(SMALLEST[0], SMALLEST[1]);
        for (n, t) in [("mini-effet", Tab::Layer), ("mini-appareils", Tab::Devices), ("mini-reglages", Tab::Settings)] {
            s.spawn(move || shot(n, "", small, false, &|a| a.tab = t));
        }
        for n in [0, 1, 3, 4, 5] {
            s.spawn(move || shot(&format!("mini-visite{n}"), "", small, false, &|a| (a.tab, a.tour) = (Tab::Layer, Some(n))));
        }
        s.spawn(move || shot("mini-nouveau", "", small, false, &|a| (a.tab, a.cfg.seen, a.news) = (Tab::Layer, "0.8.0".into(), true)));
        s.spawn(move || shot("mini-galerie", "", small, false, &|a| (a.tab, a.pick) = (Tab::Layer, Some(Pick::Add))));
        s.spawn(move || shot("mini-lcd", LCD, small, true, &|a| { a.cfg.screens.insert(LCD.into(), layout(0, Back::Gradient)); }));
        s.spawn(move || shot("mini-signalement", "", small, false, &|a| {
            a.tab = Tab::Settings;
            a.make_report();
        }));
        s.spawn(move || shot("mini-autres", "", small, false, &|a| {
            a.tab = Tab::Layer;
            a.others.propose(["msi", "razer", "corsair"].into_iter().filter_map(by_id).collect(), &Config::default());
        }));
        s.spawn(|| shot("galerie-longue", "", vec2(1280.0, 1700.0), false, &|a| (a.tab, a.pick) = (Tab::Layer, Some(Pick::Add))));
        s.spawn(|| shot("allumage", "", std, false, &|a| {
            (a.tab, a.autostart) = (Tab::Settings, true);
            a.cfg.start_on = "Blanc fixe".into();
        }));
        s.spawn(|| shot("petit", "", vec2(1020.0, 660.0), false, &|a| a.tab = Tab::Layer));
        s.spawn(|| shot("galerie", "", std, false, &|a| (a.tab, a.pick) = (Tab::Layer, Some(Pick::Add))));
        s.spawn(|| shot("aucun", "", std, false, &|a| a.screens.found.clear()));
        s.spawn(|| shot("sans-appareil", "", vec2(1020.0, 660.0), false, &|a| {
            a.tab = Tab::Devices;
            a.found = Default::default();
            a.cfg.zones.values_mut().for_each(|z| z.enabled = false);
            a.cfg.openrgb = true;
            a.leds.clear();
        }));
        s.spawn(|| shot("autres", "", std, false, &|a| {
            a.tab = Tab::Layer;
            a.others.propose(["msi", "razer", "corsair"].into_iter().filter_map(by_id).collect(), &Config::default());
        }));
        s.spawn(|| shot("touches", "", std, false, &|a| {
            a.tab = Tab::Devices;
            a.brush = [255, 42, 26];
            a.open_solo("kb");
            let i = a.cur();
            let o = a.cfg.profiles[i].own.entry("kb".into()).or_default();
            for k in ["2:2", "3:1", "3:2", "3:3"] {
                o.leds.insert(format!("kb:{k}"), OwnLed { color: [255, 42, 26], mode: LedMode::Fixed });
            }
        }));
        s.spawn(|| shot("al80", "", std, false, &|a| {
            a.tab = Tab::Devices;
            a.cfg.zones.get_mut("kb").unwrap().enabled = false;
            a.cfg.zones.get_mut(AL80).unwrap().enabled = true;
            a.leds = layout::build(&a.cfg);
        }));
        s.spawn(|| shot("bande", "", vec2(1020.0, 660.0), false, &|a| {
            a.tab = Tab::Devices;
            a.open_solo("dled1");
            let i = a.cur();
            a.cfg.profiles[i].own.insert("dled1".into(), Own { alone: true, effect: Some(Layer::new(Effect::Fire)), ..Default::default() });
        }));
        s.spawn(|| shot("prise", "", std, false, &|a| {
            a.tab = Tab::Devices;
            a.found = Default::default();
            a.cfg.zones.values_mut().for_each(|z| z.enabled = false);
            a.cfg.openrgb = true;
            a.cfg.zones.insert("orgb:C:0".into(), header(0));
            a.cfg.zones.insert("orgb:C:1".into(), ZoneCfg { y: 0.2, ..header(24) });
            a.leds = layout::build(&a.cfg);
        }));
        s.spawn(|| shot("lcd", LCD, std, true, &|a| { a.cfg.screens.insert(LCD.into(), layout(0, Back::Gradient)); }));
        s.spawn(|| shot("clavier-horloge", "al80", vec2(1020.0, 660.0), false, &|_| {}));
        s.spawn(|| shot("clavier-image", "al80", std, true, &|a| {
            a.cfg.screens.insert("al80".into(), Screen { on: true, picture: true, ..prisme::screens::keyboard::first("YUNZII AL80") });
        }));
        s.spawn(|| shot("nzxt", "usb-1e71-300c", std, false, &|_| {}));
        s.spawn(|| shot("tryx", "tryx", std, false, &|a| {
            a.live = real;
            let mut all: Vec<Stored> = vec![Stored { name: "2026-12-25_23-01-20-048.png.h264_2240x1080".into(), size: 2_500_000, preset: false }];
            if let (true, Some(d)) = (real, std::env::var_os("LOCALAPPDATA")) {
                let d = std::path::PathBuf::from(d).join("TryxControl").join("thumbs");
                all = std::fs::read_dir(d).unwrap().flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".jpg").map(String::from)).map(|n| Stored { name: format!("{n}.h264_2240x1080"), size: 2_500_000, preset: false }).collect();
            }
            let st = State { playing: all[0].name.clone(), stored: all, light: Some(70), power: Some(true), ..State::new(Phase::On, "Connecté, micrologiciel 2.0.6") };
            a.screens.board.put(&[("tryx".to_string(), st)].into());
            a.cfg.screens.insert("tryx".into(), Screen { on: true, panel: Panel { infos: vec![Info::Cpu, Info::GpuTemp, Info::Time], ..Default::default() }, ..Default::default() });
        }));
    });
}

/// Prise ARGB d'une carte mère vue par OpenRGB.
fn header(leds: u32) -> ZoneCfg {
    let ext = Ext { device: "MSI MAG B650".into(), zone: "JRAINBOW1".into(), range: (0, 240), size: leds, ..Default::default() };
    ZoneCfg { x: 0.05, y: 0.05, w: 0.4, h: 0.05, leds, ext: Some(ext), ..Default::default() }
}
/// Centre d'une LED à l'écran.
fn spot(h: &H, id: &str) -> Pos2 {
    let a = h.state();
    let l = a.leds.iter().find(|l| l.id == id).unwrap();
    a.scene.min + vec2(l.x, l.y) * a.scene.width()
}
#[test]
fn peindre_touche_par_touche() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| a.tab = Tab::Devices);
    let wide = h.state().scene.width();
    h.query_all_by_label("Personnaliser").next().unwrap().click();
    h.run_steps(30);
    assert_eq!(h.state().solo.as_deref(), Some("kb"));
    assert!(h.state().scene.width() > wide, "la scène s'approche de l'appareil");
    click(&mut h, "#00d5ff");
    click(&mut h, "À la frappe");
    let own = |h: &H| { let a = h.state(); a.cfg.profiles[a.cur()].own.get("kb").cloned().unwrap_or_default() };
    // un geste rapide de A à P ne saute aucune touche
    let (from, to) = (spot(&h, "kb:2:1"), spot(&h, "kb:2:10"));
    drag(&mut h, from, to);
    for c in 1..=10 {
        assert_eq!(own(&h).leds.get(&format!("kb:2:{c}")), Some(&OwnLed { color: [0, 0xd5, 255], mode: LedMode::Press }), "touche {c}");
    }
    assert_eq!(own(&h).leds.len(), 10);
    let (_, sent) = h.state().ipc.get_config().unwrap();
    assert!(sent.profiles.iter().any(|p| p.own.contains_key("kb")), "le moteur reçoit les touches");
    check(&h);
    // tout effacer ne laisse pas de réglage vide derrière lui
    click(&mut h, "Tout effacer");
    assert!(!h.state().cfg.profiles[h.state().cur()].own.contains_key("kb"));
    click(&mut h, "Un effet rien que pour lui");
    assert!(own(&h).alone && own(&h).effect.is_some());
    click(&mut h, "Retour aux appareils");
    h.run_steps(30);
    assert!(h.state().solo.is_none() && (h.state().scene.width() - wide).abs() < 1.0);
    check(&h);
}
#[test]
fn quitter_un_appareil_eteint() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| {
        a.tab = Tab::Devices;
        a.open_solo("kb");
    });
    assert!(h.state().solo.is_some());
    h.state_mut().cfg.zones.get_mut("kb").unwrap().enabled = false;
    h.run_steps(6);
    assert!(h.state().solo.is_none());
    h.get_by_label("Autres appareils (OpenRGB)");
}
#[test]
fn autres_logiciels_proposes_puis_fermes() {
    let list: Vec<_> = ["razer", "msi"].into_iter().filter_map(by_id).collect();
    let l = list.clone();
    let mut h = open_with(vec2(1280.0, 820.0), move |a| a.others.propose(l, &Config::default()));
    h.get_by_label("D'autres logiciels RGB sont ouverts");
    let a = &h.state().others.ask;
    assert!(a[0].1 && !a[1].1, "un logiciel qui règle des ventilateurs n'est jamais coché d'office");
    // droits insuffisants : une seconde demande, en administrateur
    h.state_mut().closed(&list[..1], vec![list[0]], false);
    h.run_steps(6);
    h.get_by_label("Fermer en administrateur");
    h.state_mut().closed(&list[..1], vec![], true);
    h.run_steps(6);
    assert!(h.query_by_label("Fermer en administrateur").is_none());
    h.get_by_label("Razer Synapse est fermé");
    // « ne plus demander » puis laisser ouvert : le choix est retenu
    h.state_mut().others.propose(list.clone(), &Config::default());
    h.run_steps(6);
    click(&mut h, "MSI Center");
    click(&mut h, "Ne plus demander");
    click(&mut h, "Fermer");
    let c = h.state().cfg.clone();
    assert!(c.others == prisme::model::Others::Close && list[1].safe(&c) && !by_id("nzxt").unwrap().safe(&c), "accord retenu pour lui seul");
    h.state_mut().others.quiet = false;
    h.state_mut().others.propose(list, &Config::default());
    h.run_steps(6);
    click(&mut h, "Ne plus demander");
    click(&mut h, "Laisser ouvert");
    assert!(h.state().cfg.others == prisme::model::Others::Keep && h.state().others.ask.is_empty());
}
#[test]
fn prise_argb_vide_puis_reglee() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| {
        a.tab = Tab::Devices;
        a.cfg.openrgb = true;
        a.cfg.zones.insert("orgb:C:0".into(), header(0));
        a.leds = layout::build(&a.cfg);
    });
    assert!(!h.state().cfg.resized() && !h.state().leds.iter().any(|l| &*l.zid == "orgb:C:0"));
    h.state_mut().cfg.zones.get_mut("orgb:C:0").unwrap().leds = 9999;
    h.state_mut().send();
    h.run_steps(4);
    assert_eq!(h.state().cfg.sizes(), [("orgb:C:0".to_string(), 240, true)], "borné, puis demandé à OpenRGB");
    assert_eq!(h.state().leds.iter().filter(|l| &*l.zid == "orgb:C:0").count(), 240);
    check(&h);
}

/// Tous les textes peints à l'écran.
fn painted(h: &H) -> Vec<String> {
    fn walk(s: &Shape, out: &mut Vec<String>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Text(t) => out.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut out = vec![];
    h.output().shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}
/// Chaque page, dans chaque langue : aucun texte français oublié.
#[test]
fn tout_est_traduit() {
    let effects = [Effect::Fire, Effect::Script, Effect::Paint, Effect::Gauge, Effect::Comet, Effect::Radial];
    let pages = |lang: Lang| {
        let view = |edit: &dyn Fn(&mut App)| {
            let mut h = build(vec2(1500.0, 5000.0), true, |a| {
                a.cfg.lang = lang;
                a.cfg.animations = false;
                lang::set(lang);
                lang::rename_known(&mut a.cfg);
                a.screens.found = three_screens();
                a.cfg.openrgb = true;
                edit(a);
            });
            // déplier tout ce qui est replié
            for t in ["Plus de réglages", "Aide du langage", "Régler", "Les couleurs sautent ?", "Un appareil manque ?", "Pris en charge, mais non détecté"] {
                // une fenêtre posée par-dessus se fermerait au premier clic à côté
                let n = if h.state().others.ask.is_empty() { h.query_all_by_label(tr(t)).count() } else { 0 };
                for k in 0..n {
                    let Some(b) = h.query_all_by_label(tr(t)).nth(k) else { break };
                    b.click();
                    h.run_steps(3);
                }
            }
            painted(&h)
        };
        let mut all = vec![];
        for e in effects {
            all.extend(view(&|a| {
                a.add_profile(Profile { name: "X1".into(), layers: vec![Layer { signal: Signal::Bass, opacity: 0.5, ..Layer::new(e) }], ..Default::default() });
                if e == Effect::Script {
                    a.cfg.profiles.last_mut().unwrap().layers[0].script = "sni(x)".into();
                }
            }));
        }
        all.extend(view(&|a| a.add_profile(Profile { name: "X2".into(), ..Default::default() })));
        all.extend(view(&|a| a.tab = Tab::Devices));
        all.extend(view(&|a| a.tab = Tab::Settings));
        all.extend(view(&|a| {
            (a.tab, a.autostart) = (Tab::Settings, true);
            a.cfg.start_on = a.cfg.profiles.iter().find(|p| p.layers[0].effect == Effect::Solid && p.layers.len() == 1).unwrap().name.clone();
        }));
        for (ddr, on) in [(4, false), (4, true), (5, true)] {
            all.extend(view(&|a| {
                a.tab = Tab::Devices;
                a.ram = stick(ddr);
                a.cfg.openrgb = on;
                a.cfg.zones.get_mut(AIO).unwrap().enabled = true;
            }));
        }
        all.extend(view(&|a| {
            a.tab = Tab::Settings;
            a.updates.found = Some(prisme::update::Release { version: "9.9.9".into(), ..Default::default() });
            // le résumé lui-même s'adresse aux développeurs : il reste en français
            a.report = Some("X".into());
        }));
        all.extend(view(&|a| {
            a.others.propose(["msi", "razer", "corsair"].into_iter().filter_map(by_id).collect(), &Config::default());
        }));
        all.extend(view(&|a| {
            a.others.propose(vec![by_id("msi").unwrap()], &Config::default());
            a.others.admin = true;
        }));
        all.extend(view(&|a| {
            a.tab = Tab::Devices;
            a.cfg.zones.insert("orgb:C:0".into(), header(0));
        }));
        for zone in ["kb", "dled1"] {
            all.extend(view(&|a| {
                a.tab = Tab::Devices;
                a.brush_mode = LedMode::Press;
                a.open_solo(zone);
                a.cfg.zones.get_mut("kb").unwrap().enabled = true;
                let i = a.cur();
                a.cfg.profiles[i].own.insert("kb".into(), Own { alone: true, effect: Some(Layer::new(Effect::Wave)), ..Default::default() });
            }));
        }
        for n in 0..=5 {
            all.extend(view(&|a| a.tour = Some(n)));
        }
        all.extend(view(&|a| (a.cfg.seen, a.news) = (String::new(), true)));
        for (n, _) in widgets::palettes() {
            all.push(lang::tr(n).to_string());
        }
        all.extend(view(&|a| a.pick = Some(Pick::Add)));
        all.extend(view(&|a| a.pick = Some(Pick::Profile)));
        all.extend(view(&|a| a.import = Some((String::new(), String::new()))));
        all.extend(view(&|a| a.cfg.zones.values_mut().for_each(|z| z.enabled = false)));
        all.extend(view(&|a| {
            a.tab = Tab::Screens;
            a.screens.found.clear();
        }));
        for (id, on, back) in [(LCD, false, Back::Color), (LCD, true, Back::Lights), ("al80", false, Back::Media), ("al80", true, Back::Color), ("tryx", true, Back::Gradient), ("tryx", false, Back::Gradient), ("usb-1e71-300c", false, Back::Color)] {
            all.extend(view(&|a| {
                (a.tab, a.screens.id) = (Tab::Screens, id.into());
                a.cfg.screens.insert(id.into(), Screen { on, back, picture: on || back == Back::Media, ..Default::default() });
                let stored = vec![Stored { name: "2026-12-25_23-01-20-048.png.h264_2240x1080".into(), size: 2_500_000, preset: false }];
                a.screens.board.put(&[("tryx".to_string(), State { stored, ..State::new(Phase::On, "Connecté, micrologiciel 2.0.6") })].into());
            }));
        }
        all.sort();
        all.dedup();
        all
    };
    std::thread::scope(|s| {
        let runs: Vec<_> = [Lang::Fr, Lang::En, Lang::Es, Lang::De, Lang::Pt].into_iter().map(|l| (l, s.spawn(move || pages(l)))).collect();
        let runs: Vec<_> = runs.into_iter().map(|(l, r)| (l, r.join().unwrap())).collect();
        let french = &runs[0].1;
        assert!(french.len() > 150, "{}", french.len());
        // un texte identique au français n'est normal que si le tableau le dit, ou si c'est un nom propre
        let proper = ["MSI", "Razer", "iCUE", "YUNZII", "Prisme", "Wooting", "OpenRGB", "TRYX", "D_LED", "LED_", "ISO", "ANSI", "X1", "X2", "sni", "http", "Français", " ms", "AZERTY", "NZXT", "Kraken", "Thermalright 480", "Petit écran", "Alt", "Esc", "Mode", "Pause", "Tab", "Win"];
        let mut bad = vec![];
        for (l, texts) in &runs[1..] {
            lang::set(*l);
            for t in texts.iter().filter(|t| french.contains(t)) {
                let word = t.chars().filter(|c| c.is_alphabetic()).count() > 2;
                if word && lang::msg(t) == **t && !lang::known(t) && !proper.iter().any(|p| t.contains(p)) {
                    bad.push(format!("{l:?} : {t}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    });
}
#[test]
fn visite_au_premier_lancement() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| {
        a.cfg.welcomed = false;
        a.greeted = false;
    });
    h.get_by_label("Bienvenue dans Prisme");
    click(&mut h, "Commencer la visite");
    h.get_by_label("Choisis ce que tu éclaires");
    assert!(h.state().tab == Tab::Devices);
    for t in ["Place-les comme chez toi", "Choisis une ambiance", "Crée la tienne"] {
        click(&mut h, "Suivant");
        h.get_by_label(t);
    }
    // dans la lumière on essaie pour de vrai, autour rien ne répond
    click(&mut h, "Précédent");
    h.run_steps(20);
    click(&mut h, "Braise");
    assert_eq!(h.state().cfg.active, "Braise");
    click(&mut h, "Réglages");
    assert!(h.state().tab == Tab::Layer && h.state().tour == Some(3));
    h.key_press(Key::ArrowRight);
    h.run_steps(4);
    h.key_press(Key::ArrowRight);
    h.run_steps(4);
    click(&mut h, "C'est parti");
    assert!(h.state().tour.is_none() && h.state().cfg.welcomed && !h.state().news);
    assert!(h.state().ipc.get_config().unwrap().1.welcomed, "à retenir pour la prochaine fois");
    // annuler revient sur le profil, pas sur la visite
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(6);
    assert!(h.state().cfg.welcomed && h.state().cfg.active != "Braise");
    // elle se passe d'une touche, et se rejoue depuis Réglages
    click(&mut h, "Réglages");
    click(&mut h, "Revoir la visite");
    click(&mut h, "Commencer la visite");
    h.key_press(Key::Escape);
    h.run_steps(6);
    assert!(h.state().tour.is_none());
    check(&h);
}
#[test]
fn nouveautes_une_seule_fois_par_version() {
    assert_eq!(welcome::NEWS[0].0, welcome::VERSION, "décrire la nouvelle version dans NEWS");
    assert!(welcome::NEWS.windows(2).all(|w| w[0].0 != w[1].0));
    // une configuration de la 0.8.0 ne connaît ni la visite, ni les nouveautés
    let mut old = serde_json::to_value(Config::default()).unwrap();
    old.as_object_mut().unwrap().retain(|k, _| k != "welcomed" && k != "seen");
    let old: Config = serde_json::from_value(old).unwrap();
    assert!(old.welcomed && welcome::unseen(&old.seen).count() == welcome::NEWS.len());
    assert!(!Config::default().welcomed && welcome::unseen(&Config::default().seen).next().is_none());
    assert_eq!(welcome::unseen("99.0.0").count(), 0);
    let title = format!("Quoi de neuf dans Prisme {}", welcome::VERSION);
    let mut h = open_with(vec2(1280.0, 1700.0), |a| {
        (a.cfg.welcomed, a.cfg.seen, a.greeted) = (true, "0.8.0".into(), false);
    });
    h.get_by_label(&title);
    let before = names(&h).len();
    click(&mut h, "Galaxie");
    assert_eq!((names(&h).len(), h.state().cfg.active.as_str()), (before + 1, "Galaxie"));
    assert!(!h.state().news && h.state().cfg.seen == welcome::VERSION);
    h.state_mut().greeted = false;
    h.run_steps(6);
    assert!(h.query_by_label(&title).is_none());
    click(&mut h, "Réglages");
    click(&mut h, "Quoi de neuf ?");
    h.get_by_label(&title);
    click(&mut h, "Compris");
    assert!(h.query_by_label(&title).is_none());
    check(&h);
}
#[test]
fn couleur_fixe_a_l_allumage() {
    let mut h = open_with(vec2(1280.0, 1200.0), |a| a.tab = Tab::Settings);
    let active = h.state().cfg.active.clone();
    h.get_by_role_and_label(accesskit::Role::ComboBox, "Puis afficher").click();
    h.run_steps(6);
    click(&mut h, "Une couleur fixe...");
    let c = h.state().cfg.clone();
    assert_eq!((c.start_on.as_str(), &c.active), ("Couleur fixe", &active), "l'éclairage en cours ne bouge pas");
    h.get_by_role_and_label(accesskit::Role::ColorWell, "Couleur");
    let mut next = h.state().ipc.get_config().unwrap().1;
    assert!(next.begin() && next.active == "Couleur fixe" && !next.begin());
    assert!(next.profiles.last().unwrap().layers[0].effect == Effect::Solid);
    // profil supprimé : retour au dernier utilisé
    next.profiles.pop();
    next.active = active.clone();
    next.normalize();
    assert!(next.start_on.is_empty() && !next.begin() && next.active == active);
    // une configuration d'avant reçoit le tour, sans changer de profil
    let old: Config = serde_json::from_str("{}").unwrap();
    assert!(old.intro && old.start_on.is_empty());
    check(&h);
}
/// Une fenêtre qui attend une réponse passe avant la visite.
#[test]
fn la_visite_attend_son_tour() {
    let list = vec![by_id("msi").unwrap()];
    let mut h = open_with(vec2(1280.0, 820.0), move |a| {
        (a.cfg.welcomed, a.greeted) = (false, false);
        a.others.propose(list, &Config::default());
    });
    assert!(h.query_by_label("Bienvenue dans Prisme").is_none());
    click(&mut h, "Laisser ouvert");
    h.get_by_label("Bienvenue dans Prisme");
    click(&mut h, "Plus tard");
    assert!(h.state().cfg.welcomed && h.query_by_label("Bienvenue dans Prisme").is_none());
}
#[test]
fn palettes_inventees() {
    assert_eq!(widgets::palettes().len(), 20);
    for seed in 0..500 {
        let p = widgets::surprise(seed * 7919);
        assert!((3..=5).contains(&p.len()) && p[0].pos == 0.0 && p.last().unwrap().pos == 1.0);
        assert!(p.iter().all(|s| s.color.iter().max().unwrap() > &100), "{p:?}");
    }
    let mut h = open_with(vec2(1280.0, 2400.0), |a| a.tab = Tab::Layer);
    click(&mut h, "Braise");
    let pal = |h: &H| { let a = h.state(); a.cfg.profiles[a.cur()].layers[a.sel].palette.clone() };
    let before = pal(&h);
    h.state_mut().step = true;
    click(&mut h, "Inventer une palette");
    assert!(pal(&h) != before);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(6);
    assert!(pal(&h) == before);
    check(&h);
}
#[test]
fn changer_de_langue_en_direct() {
    let mut h = open_with(vec2(1280.0, 820.0), |a| a.tab = Tab::Settings);
    h.get_by_role_and_label(accesskit::Role::ComboBox, "Langue").click();
    h.run_steps(6);
    click(&mut h, "Deutsch");
    assert_eq!(h.state().cfg.lang, Lang::De);
    click(&mut h, "Licht");
    h.get_by_label("Glut");
    h.get_by_label("Effekt hinzufügen");
    assert_eq!(h.state().ipc.get_config().unwrap().1.lang, Lang::De, "le moteur doit suivre");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(8);
    h.get_by_label("Braise");
    h.get_by_label("Ajouter un effet");
    check(&h);
}

/// Ce qu'on copie pour partager doit revenir entier, réglages par appareil compris.
#[test]
fn profil_partage_sans_rien_perdre() {
    let mut p = presets()[0].clone();
    p.own.insert("kb".into(), Own { alone: true, effect: Some(Layer::new(Effect::Fire)), ..Default::default() });
    let text = serde_json::to_string_pretty(&p).unwrap();
    let mut h = open_with(vec2(1280.0, 820.0), |a| a.import = Some(("{}".into(), String::new())));
    click(&mut h, "Ajouter ce profil");
    assert!(h.state().import.as_ref().is_some_and(|i| !i.1.is_empty()), "un texte vide n'est pas un profil");
    h.state_mut().import = Some((text, String::new()));
    h.run_steps(3);
    click(&mut h, "Ajouter ce profil");
    let a = h.state();
    let got = &a.cfg.profiles[a.cur()];
    assert!(a.import.is_none() && got.name != p.name);
    assert_eq!((&got.layers, &got.own), (&p.layers, &p.own));
}
/// Un déplacement lent, avec des pauses, s'annule quand même d'un coup.
#[test]
fn un_geste_lent_s_annule_d_un_coup() {
    let mut h = three_layers();
    let at = |h: &H, e: Effect| h.get_by_label(&format!("Calque {}", e.label())).rect().left_center() + vec2(200.0, 3.0);
    let (from, to) = (at(&h, Effect::Fire), at(&h, Effect::Solid));
    h.hover_at(from);
    h.run_steps(2);
    h.drag_at(from);
    h.run_steps(2);
    for k in 1..=8 {
        // comme si plusieurs secondes passaient entre deux mouvements
        h.state_mut().changed_at = Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
        h.hover_at(from + (to - from) * (k as f32 / 8.0));
        h.run_steps(2);
    }
    h.drop_at(to);
    h.run_steps(20);
    assert_eq!(layers(&h), [Effect::Fire, Effect::Solid, Effect::Wave]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(4);
    assert_eq!(layers(&h), [Effect::Solid, Effect::Wave, Effect::Fire]);
}
/// Une virgule se tape comme un point.
#[test]
fn nombres_a_virgule() {
    let h = open_with(vec2(1280.0, 820.0), |_| {});
    lang::set(Lang::Fr);
    let i = h.state().cur();
    h.state().cfg.profiles[i].layers.iter().for_each(|l| assert!(l.speed.is_finite()));
    assert_eq!(h.ctx.global_style().number_formatter.format(0.25, 0..=2), "0,25");
    lang::set(Lang::En);
    assert_eq!(h.ctx.global_style().number_formatter.format(0.25, 0..=2), "0.25");
    lang::set(Lang::Fr);
}
