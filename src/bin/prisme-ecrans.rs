//! Pilote les écrans activés. Lancé par le moteur, il s'arrête dès qu'aucun écran n'en a besoin.
#![windows_subsystem = "windows"]
use prisme::inputs::Sensors;
use prisme::ipc::{self, Board, Ipc};
use prisme::{lang, layout};
use prisme::model::*;
use prisme::screens::canvas::light_grid;
use prisme::screens::drive::{run, Hub, Job};
use prisme::screens::*;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::WaitForSingleObject;

fn main() {
    let Some(_one) = ipc::single_instance(ipc::SCREENS_MUTEX) else { return };
    let (Ok(ipc), Ok(board)) = (Ipc::open(), Board::named(&ipc::space())) else { return };
    prisme::report::watch("prisme-ecrans");
    let hub = Arc::new(Hub::default());
    let mut jobs: BTreeMap<String, (Arc<Job>, std::thread::JoinHandle<()>)> = BTreeMap::new();
    let (mut cfg, mut seq, mut leds) = (Config::default(), 0, vec![]);
    let (mut sensors, mut sampled) = (Sensors::default(), None::<Instant>);
    let (mut wanted, mut told, mut last) = (Instant::now(), Instant::now(), States::new());
    let mut frame = vec![];
    loop {
        if ipc.seq() != seq {
            if let Some((s, c)) = ipc.get_config() {
                (seq, cfg) = (s, c);
                lang::set(cfg.lang);
                leds = layout::build(&cfg);
            }
        }
        let on = |id: &str| cfg.screens.get(id).is_some_and(|s| s.on);
        // arrêter d'abord : un écran ne doit jamais avoir deux pilotes
        let gone: Vec<String> = jobs.iter().filter(|(k, j)| !on(k) || j.1.is_finished()).map(|j| j.0.clone()).collect();
        for k in gone {
            let (j, t) = jobs.remove(&k).unwrap();
            j.stop.store(true, Relaxed);
            let _ = t.join();
            hub.states.lock().unwrap().remove(&k);
        }
        for (k, s) in cfg.screens.iter().filter(|s| s.1.on) {
            if let Some((j, _)) = jobs.get(k) {
                let mut c = j.cfg.lock().unwrap();
                if *c != *s {
                    *c = s.clone();
                }
            } else {
                let j = Job::new(k.clone(), s.clone(), hub.clone());
                let w = j.clone();
                jobs.insert(k.clone(), (j, std::thread::spawn(move || run(&w))));
            }
        }
        if !jobs.is_empty() {
            wanted = Instant::now();
            if sampled.is_none_or(|t| t.elapsed() > Duration::from_millis(990)) {
                sampled = Some(Instant::now());
                let mut l = hub.live.lock().unwrap().clone();
                l.sample(&mut sensors, cfg.screens.values().any(|s| s.on && s.needs_gpu()));
                *hub.live.lock().unwrap() = l;
            }
        }
        hub.dark.store(ipc.off() != 0, Relaxed);
        let lights = cfg.screens.values().any(|s| s.on && s.back == Back::Lights);
        if lights && ipc.get_status(&mut frame).is_some() {
            *hub.lights.lock().unwrap() = light_grid(&leds, &frame);
        }
        let now = hub.states.lock().unwrap().clone();
        if now != last || told.elapsed() > Duration::from_secs(1) {
            board.put(&now);
            (last, told) = (now, Instant::now());
        }
        // sans écran, sans moteur ou à la fermeture de Prisme : terminé
        if wanted.elapsed() > Duration::from_secs(2) || !ipc::engine_running() {
            break;
        }
        if unsafe { WaitForSingleObject(ipc.quit, if lights { 50 } else { 200 }) } == WAIT_OBJECT_0 {
            break;
        }
    }
    for (j, _) in jobs.values() {
        j.stop.store(true, Relaxed);
    }
    for (_, (_, t)) in jobs {
        let _ = t.join();
    }
}
