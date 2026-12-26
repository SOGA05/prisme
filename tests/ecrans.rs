//! Lance le vrai programme des écrans, isolé, avec un écran qui n'existe pas.
use prisme::ipc::{self, Board, Ipc};
use prisme::model::Config;
use prisme::screens::{Phase, Screen};
use std::process::Command;
use std::time::{Duration, Instant};

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn vie_du_programme_des_ecrans() {
    let space = format!("PrismeEssai{}", std::process::id());
    // seul test de ce fichier : aucun autre fil ne lit l'environnement
    unsafe { std::env::set_var("PRISME_ESPACE", &space) };
    let start = || Command::new(env!("CARGO_BIN_EXE_prisme-ecrans")).spawn().unwrap();
    let ipc = Ipc::open().unwrap();
    let board = Board::named(&space).unwrap();
    let id = "usb-ffff-ffff";
    let mut cfg = Config::default();
    cfg.screens.insert(id.into(), Screen { on: true, ..Default::default() });
    ipc.put_config(&cfg, true);

    // sans moteur, il ne reste pas
    let mut p = start();
    wait("arrêt sans moteur", || p.try_wait().unwrap().is_some());

    let _engine = ipc::single_instance(ipc::ENGINE_MUTEX).unwrap();
    let mut p = start();
    wait("état publié", || board.get().is_some_and(|s| s.get(id).is_some_and(|s| s.phase == Phase::Problem && s.text == "Écran débranché")));
    // un second exemplaire s'efface
    let mut twin = start();
    wait("un seul exemplaire", || twin.try_wait().unwrap().is_some());
    assert!(p.try_wait().unwrap().is_none());
    // plus d'écran activé : il se ferme seul
    cfg.screens.get_mut(id).unwrap().on = false;
    ipc.put_config(&cfg, true);
    wait("arrêt sans écran", || p.try_wait().unwrap().is_some());
}
