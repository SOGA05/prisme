//! Ce que Prisme fait à la place de l'utilisateur : fermer les autres logiciels RGB, installer et lancer OpenRGB.
use crate::theme::*;
use crate::widgets::*;
use crate::App;
use eframe::egui::*;
use prisme::lang::{msg, tf, tr};
use prisme::model::{Config, Others as Policy};
use prisme::rivals::{self, Also, Rival};
use prisme::report::{self, Facts};
use prisme::server::{self, Phase};
use prisme::update::{self, Release};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

type List = Vec<&'static Rival>;
type Done = Result<(), String>;
type News = Result<Option<Release>, String>;

/// Recherche et fermeture des autres logiciels RGB, hors du fil de la fenêtre.
#[derive(Default)]
pub struct Others {
    search: Option<(Receiver<List>, bool)>,
    closing: Option<(Receiver<List>, List, bool)>,
    /// Logiciels proposés : (logiciel, à fermer).
    pub ask: Vec<(&'static Rival, bool)>,
    /// Le dernier essai a échoué faute de droits.
    pub admin: bool,
    pub quiet: bool,
    begun: bool,
}
impl Others {
    /// `asked` : l'utilisateur l'a demandé, il faut donc répondre même s'il n'y a rien.
    pub fn look(&mut self, c: &Config, asked: bool, live: bool) {
        if self.search.is_some() || self.closing.is_some() || !live {
            return;
        }
        let (tx, rx) = channel();
        let c = c.clone();
        std::thread::spawn(move || tx.send(rivals::running(&c)));
        self.search = Some((rx, asked));
    }
    pub fn close(&mut self, list: List, admin: bool) {
        let (tx, rx) = channel();
        let l = list.clone();
        std::thread::spawn(move || tx.send(if admin { rivals::close_elevated(&l) } else { rivals::close(&l) }));
        self.closing = Some((rx, list, admin));
    }
    pub fn propose(&mut self, list: List, c: &Config) {
        self.admin = false;
        self.ask = list.into_iter().map(|r| (r, r.safe(c))).collect();
    }
}

/// Téléchargement d'OpenRGB.
#[derive(Default)]
pub struct Install {
    job: Option<(Receiver<Done>, Arc<AtomicU32>)>,
    pub error: String,
}

/// Recherche et installation d'une nouvelle version de Prisme.
#[derive(Default)]
pub struct Updates {
    search: Option<(Receiver<News>, bool)>,
    pub found: Option<Release>,
    job: Option<(Receiver<Done>, Arc<AtomicU32>)>,
    /// L'installateur est lancé : il ferme cette fenêtre, sauf si quelque chose l'en empêche.
    launched: Option<Instant>,
    pub error: String,
    begun: bool,
}
impl Updates {
    pub fn look(&mut self, asked: bool, live: bool) {
        if self.search.is_some() || self.job.is_some() || !live {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(update::check()));
        self.error.clear();
        self.search = Some((rx, asked));
    }
}
fn bar(ui: &mut Ui, id: &str, p: &AtomicU32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, RAISED);
    let w = glide(ui.ctx(), Id::unique(id), r.width() * p.load(Relaxed) as f32 / 100.0);
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, 6.0)), 3.0, accent(ui.ctx()));
}

fn names(l: &[&Rival]) -> String {
    l.iter().map(|r| r.name).collect::<Vec<_>>().join(", ")
}

impl App {
    fn poll_updates(&mut self) {
        if !std::mem::replace(&mut self.updates.begun, true) && self.cfg.updates {
            self.updates.look(false, self.live);
        }
        if let Some((rx, asked)) = &self.updates.search {
            let asked = *asked;
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                r => {
                    self.updates.search = None;
                    match r.unwrap_or_else(|_| Err("La recherche a échoué. Vérifie ta connexion à Internet.".into())) {
                        Ok(None) if asked => self.say(tr("Prisme est à jour").into(), false),
                        Ok(r) => self.updates.found = r,
                        // hors connexion, une recherche automatique se tait
                        Err(e) if asked => self.updates.error = e,
                        Err(_) => {}
                    }
                }
            }
        }
        if let Some((rx, _)) = &self.updates.job {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Err(e)) => (self.updates.job, self.updates.error) = (None, e),
                // réussite : l'installateur ferme cette fenêtre puis la rouvre
                _ if self.updates.launched.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(90) => {}
                _ => {
                    (self.updates.job, self.updates.launched) = (None, None);
                    self.updates.error = "La mise à jour n'a pas abouti. Réessaie, ou télécharge-la sur la page des versions.".into();
                }
            }
        }
    }
    /// Carte « À propos » : version, recherche et installation.
    pub fn about_updates(&mut self, ui: &mut Ui) {
        if let Some((_, p)) = &self.updates.job {
            hint(ui, "Mise à jour en cours. Prisme va se fermer puis se rouvrir.");
            bar(ui, "mise à jour", p);
            return;
        }
        if let Some(r) = self.updates.found.clone() {
            ui.label(RichText::new(tf("Prisme {} est disponible", &[&r.version])).font(bold(14.5)));
            ui.horizontal(|ui| {
                // la version portable se remplace à la main
                let can = update::installed() || !self.live;
                if can && primary(ui, tr("Mettre à jour")).clicked() && self.live {
                    let (tx, rx) = channel();
                    let p = Arc::new(AtomicU32::new(0));
                    let q = p.clone();
                    self.updates.error.clear();
                    std::thread::spawn(move || tx.send(update::install(&r, &q)));
                    self.updates.job = Some((rx, p));
                }
                if btn(ui, tr("Voir les nouveautés")).clicked() {
                    self.browse(update::PAGE);
                }
            });
        } else if self.updates.search.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(tr("Recherche en cours...")).color(DIM).size(13.0));
            });
        } else if btn(ui, tr("Chercher une mise à jour")).clicked() {
            self.updates.look(true, self.live);
        }
        if !self.updates.error.is_empty() {
            ui.label(RichText::new(msg(&self.updates.error)).color(WARN).size(13.0));
        }
        toggle(ui, &mut self.cfg.updates, "Chercher à chaque ouverture de cette fenêtre");
        hint(ui, "Prisme interroge seulement GitHub, sans rien envoyer sur toi ni sur ton PC.");
    }

    pub fn make_report(&mut self) {
        let live = self.live;
        let screens = if live { prisme::screens::detect() } else { vec![] };
        let states = self.screens.board.get().unwrap_or_default();
        self.report = Some(report::text(&Facts {
            cfg: &self.cfg, status: self.status, found: self.found, screens: &screens, states: &states,
            others: if live { rivals::running(&self.cfg).iter().map(|r| r.name).collect() } else { vec![] },
            usb: if live { prisme::screens::detect::usb().into_iter().collect() } else { vec![] },
            ram: &self.ram,
        }));
    }
    pub fn report_window(&mut self, ctx: &Context) {
        let Some(text) = self.report.clone() else { return };
        let mut keep = true;
        let r = modal(ctx, "signalement", 560.0, |ui| {
            ui.heading(tr("Signaler un problème"));
            hint(ui, "Copie ce résumé, puis colle-le dans ton message en expliquant ce qui ne va pas. Il décrit ton matériel, sans ton nom ni tes profils. Rien n'est envoyé tout seul.");
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                let e = ui.add(TextEdit::multiline(&mut text.as_str()).code_editor().desired_width(f32::INFINITY));
                e.widget_info(|| WidgetInfo::labeled(accesskit::Role::MultilineTextInput, true, tr("Résumé")));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary(ui, tr("Copier le résumé")).clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.say(tr("Résumé copié").into(), false);
                }
                if btn(ui, tr("Ouvrir un ticket sur GitHub")).clicked() {
                    self.browse("https://github.com/SOGA05/prisme/issues/new/choose");
                }
                if btn(ui, tr("Fermer")).clicked() {
                    keep = false;
                }
            });
        });
        if !keep || r.should_close() {
            self.report = None;
        }
    }

    pub fn poll_helpers(&mut self) {
        self.poll_updates();
        if !std::mem::replace(&mut self.others.begun, true) && self.cfg.others != Policy::Keep {
            self.others.look(&self.cfg, false, self.live);
        }
        if let Some((rx, asked)) = &self.others.search {
            let asked = *asked;
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                r => {
                    self.others.search = None;
                    let list = r.unwrap_or_default();
                    if list.is_empty() {
                        if asked {
                            self.say(tr("Aucun autre logiciel RGB n'est ouvert").into(), false);
                        }
                    } else if self.cfg.others == Policy::Close && list.iter().all(|r| r.safe(&self.cfg)) {
                        self.others.close(list, false);
                    } else {
                        self.others.propose(list, &self.cfg);
                    }
                }
            }
        }
        if let Some((rx, list, admin)) = &self.others.closing {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                r => {
                    let left = r.unwrap_or_else(|_| list.clone());
                    let (list, admin) = (list.clone(), *admin);
                    self.others.closing = None;
                    self.closed(&list, left, admin);
                }
            }
        }
        if let Some((rx, _)) = &self.install.job {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                r => {
                    self.install.job = None;
                    match r.unwrap_or_else(|_| Err("OpenRGB n'a pas pu être installé.".into())) {
                        Ok(()) => {
                            self.install.error.clear();
                            self.cfg.openrgb = true;
                            self.say(tr("OpenRGB est installé").into(), false);
                            // réveille le moteur, qui le lance aussitôt
                            self.send();
                            self.others.look(&self.cfg, false, self.live);
                        }
                        Err(e) => self.install.error = e,
                    }
                }
            }
        }
    }
    /// Suite d'une fermeture : `left` tourne encore.
    pub fn closed(&mut self, list: &[&'static Rival], left: List, admin: bool) {
        if left.is_empty() {
            self.others.ask.clear();
            self.say(tf(if list.len() > 1 { "Fermés : {}" } else { "{} est fermé" }, &[&names(list)]), false);
            self.send();
        } else {
            self.others.ask = left.into_iter().map(|r| (r, true)).collect();
            self.others.admin = true;
            if admin {
                self.say(tr("Toujours ouvert : quitte-le par son icône près de l'horloge").into(), false);
            }
        }
    }

    pub fn others_window(&mut self, ctx: &Context) {
        if self.others.ask.is_empty() {
            return;
        }
        let busy = self.others.closing.is_some();
        let (mut close, mut keep) = (false, false);
        let high = ctx.content_rect().height();
        let r = modal(ctx, "autres logiciels", 430.0, |ui| {
            let many = self.others.ask.len() > 1;
            ui.heading(tr(if many { "D'autres logiciels RGB sont ouverts" } else { "Un autre logiciel RGB est ouvert" }));
            hint(ui, if self.others.admin {
                "Windows demande ton accord pour fermer ce qui reste. Rien n'est désinstallé : tout revient au prochain démarrage du PC."
            } else {
                "À plusieurs sur les mêmes LED, les couleurs se battent et des appareils peuvent rester introuvables. Rien n'est désinstallé."
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(!busy, |ui| {
                ScrollArea::vertical().max_height((high - 330.0).max(120.0)).show(ui, |ui| {
                    for (r, on) in &mut self.others.ask {
                        toggle(ui, on, r.name);
                        match r.also {
                            Also::Nothing => {}
                            Also::Buttons => hint(ui, "Gère aussi tes macros et tes boutons : ils s'arrêtent avec lui."),
                            Also::Cooling => hint(ui, "Gère aussi tes ventilateurs ou ta pompe : garde-le ouvert si tu y as réglé des vitesses."),
                        }
                    }
                });
                ui.separator();
                toggle(ui, &mut self.others.quiet, "Ne plus demander");
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                if busy {
                    ui.spinner();
                    ui.label(tr("Fermeture en cours..."));
                    return;
                }
                let any = self.others.ask.iter().any(|a| a.1);
                close = ui.add_enabled(any, Button::new(RichText::new(tr(if self.others.admin { "Fermer en administrateur" } else { "Fermer" })).font(bold(14.0)))).clicked();
                keep = btn(ui, tr("Laisser ouvert")).clicked();
            });
        });
        if busy {
            return;
        }
        if close {
            let list: List = self.others.ask.iter().filter(|a| a.1).map(|a| a.0).collect();
            if self.others.quiet {
                self.cfg.others = Policy::Close;
                for r in list.iter().filter(|r| r.also == Also::Cooling) {
                    if !r.safe(&self.cfg) {
                        self.cfg.may_close.push(r.id.into());
                    }
                }
            }
            let admin = self.others.admin;
            if self.live {
                self.others.close(list, admin);
            }
        } else if keep || r.should_close() {
            if self.others.quiet {
                self.cfg.others = Policy::Keep;
            }
            self.others.ask.clear();
        }
    }

    /// Carte « OpenRGB » de la page Appareils : dit où on en est, et propose la seule action utile.
    pub fn bridge(&mut self, ui: &mut Ui, online: bool) {
        let was = self.cfg.openrgb;
        toggle_with(ui, &mut self.cfg.openrgb, "Autres appareils (OpenRGB)", bold(15.0));
        if self.cfg.openrgb && !was {
            self.others.look(&self.cfg, false, self.live);
        }
        let say = |ui: &mut Ui, t: &str, c: Color32| {
            ui.label(RichText::new(tr(t)).color(c).size(13.0));
        };
        let lit = self.cfg.zones.values().any(|z| z.ext.as_ref().is_some_and(|e| e.device == prisme::model::AORUS_RAM));
        if let Some(s) = self.ram.iter().find(|s| s.aorus()).filter(|_| !lit) {
            say(ui, match (s.ddr, self.cfg.openrgb) {
                (5, _) => "RAM AORUS DDR5 repérée. OpenRGB ne connaît pour l'instant que la DDR4 : Prisme ne peut pas encore l'éclairer.",
                (_, false) => "RAM AORUS repérée. Elle passe par OpenRGB : active-le ici.",
                _ => "RAM AORUS repérée. Il lui faut PawnIO et OpenRGB ouvert en administrateur : la marche à suivre est dans « Un appareil manque ? ».",
            }, TEXT);
        }
        if let Some((_, p)) = &self.install.job {
            say(ui, "Téléchargement d'OpenRGB...", DIM);
            bar(ui, "téléchargement", p);
            return;
        }
        if !self.cfg.openrgb {
            say(ui, "Cartes mères MSI, ASUS, ASRock..., cartes graphiques, ventilateurs, souris et autres claviers. Prisme les pilote par OpenRGB, un logiciel libre et gratuit.", DIM);
            return;
        }
        let any = self.cfg.zones.values().any(|z| z.ext.is_some());
        let phase = Phase::from(self.status.map_or(0, |s| s.server));
        match (online, phase) {
            (true, _) if any => say(ui, "Connecté. Choisis ce que tu veux éclairer ci-dessus.", DIM),
            (true, _) => say(ui, "OpenRGB est lancé, mais il ne reconnaît aucun appareil sur ce PC.", WARN),
            (_, Phase::Missing) => {
                say(ui, "Cartes mères MSI, ASUS, ASRock..., cartes graphiques, ventilateurs, souris et autres claviers. Prisme les pilote par OpenRGB, un logiciel libre et gratuit.", DIM);
                if primary(ui, tr("Installer OpenRGB (22 Mo)")).clicked() {
                    self.install_bridge();
                }
                if !self.install.error.is_empty() {
                    ui.label(RichText::new(msg(&self.install.error)).color(WARN).size(13.0));
                }
            }
            (_, Phase::Closed) => say(ui, "OpenRGB est déjà ouvert, mais son serveur est arrêté. Ferme-le pour que Prisme s'en charge, ou clique sur « Start Server » dans son onglet « SDK Server ».", WARN),
            (_, Phase::Blocked) => {
                say(ui, "Un autre logiciel RGB est ouvert : OpenRGB risque de ne pas voir ton matériel.", WARN);
                if btn(ui, tr("Voir lequel")).clicked() {
                    self.others.look(&self.cfg, true, self.live);
                }
                if btn(ui, tr("Lancer quand même")).clicked() {
                    self.cfg.others = Policy::Keep;
                }
            }
            (_, Phase::Runtime) => {
                say(ui, "Il manque un composant gratuit de Microsoft (Visual C++). Installe-le, Prisme fera le reste.", WARN);
                if btn(ui, tr("Télécharger chez Microsoft")).clicked() {
                    self.browse("https://aka.ms/vs/17/release/vc_redist.x64.exe");
                }
            }
            (_, Phase::Failed) => say(ui, "OpenRGB s'est arrêté tout seul. Prisme va réessayer.", WARN),
            _ => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("Recherche de ton matériel...")).color(DIM).size(13.0));
                });
            }
        }
        fold(ui, "Un appareil manque ?", |ui| {
            hint(ui, "La mémoire et certaines cartes mères demandent plus de droits : installe PawnIO, ouvre toi-même OpenRGB en administrateur, puis clique sur « Start Server ». Prisme s'y connecte tout seul.");
            hint(ui, "OpenRGB ne connaît pas tous les modèles : la liste est sur son site.");
            ui.horizontal(|ui| {
                if btn(ui, tr("Site d'OpenRGB")).clicked() {
                    self.browse("https://openrgb.org");
                }
                if btn(ui, tr("Site de PawnIO")).clicked() {
                    self.browse("https://pawnio.eu");
                }
                if btn(ui, tr("Signaler un problème")).clicked() {
                    self.make_report();
                }
            });
        });
    }
    fn install_bridge(&mut self) {
        if !self.live {
            return;
        }
        let (tx, rx) = channel();
        let p = Arc::new(AtomicU32::new(0));
        let q = p.clone();
        self.install.error.clear();
        std::thread::spawn(move || tx.send(server::install(&q)));
        self.install.job = Some((rx, p));
    }
}
