//! Simulation pilotée dans un fil dédié.
//!
//! L'interface envoie des [`Command`] et lit, sans bloquer la simulation, la
//! dernière image encodée ([`crate::snapshot`]). La simulation elle-même reste
//! mono-fil : le fil dédié sert seulement à ne pas bloquer l'interface.
//!
//! Rythme : à la vitesse `speed` (ticks par seconde, 0 = aussi vite que possible),
//! le fil avance par tranches d'au plus [`SLICE`] puis publie une image si la
//! précédente date de plus de [`FRAME_PERIOD`] (≈ 30 images par seconde).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use keegan_core::history::RecordSettings;
use keegan_core::run_dir::RunDir;
use keegan_core::{SimParams, World};
use serde::Serialize;

use crate::inspect::{inspect, Inspection};
use crate::snapshot::{encode_frame, encode_planet};

/// Durée maximale d'une tranche de calcul entre deux lectures de commandes.
pub const SLICE: Duration = Duration::from_millis(15);
/// Intervalle minimal entre deux images publiées.
pub const FRAME_PERIOD: Duration = Duration::from_millis(33);
/// Intervalle entre deux sauvegardes complètes d'un run enregistré, en ticks.
pub const CHECKPOINT_EVERY: u64 = 5000;

/// Commandes acceptées par le fil de simulation.
#[derive(Debug)]
pub enum Command {
    /// Nouvelle planète : graine et paramètres complets. La simulation est mise en pause.
    New {
        seed: u64,
        params: Box<SimParams>,
    },
    Play,
    Pause,
    /// Avance de `n` ticks (en pause).
    Step(u64),
    /// Vitesse cible en ticks par seconde (0 = maximum).
    SetSpeed(f64),
    /// Écart global de température (°C), événement déclenché.
    SetTemperatureOffset(f64),
    /// Catastrophe : fraction de la population et de la biomasse détruite.
    Catastrophe(f64),
    /// Commence à enregistrer le run courant dans un dossier.
    Record {
        dir: PathBuf,
        settings: RecordSettings,
    },
    /// Arrête l'enregistrement (après une dernière sauvegarde).
    StopRecord,
    /// Rouvre un run enregistré et continue à l'enregistrer.
    Open(PathBuf),
    /// Écrit une sauvegarde ponctuelle du monde dans un fichier.
    SaveTo(PathBuf),
    /// Fiche d'un individu (ADN, gènes), renvoyée sur le canal donné.
    Inspect(u64, Sender<Option<Inspection>>),
    Shutdown,
}

/// État visible par l'interface.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Status {
    /// Incrémenté à chaque nouveau monde (nouvelle planète ou ouverture).
    pub generation: u32,
    pub has_world: bool,
    pub seed: u64,
    pub tick: u64,
    pub playing: bool,
    /// Vitesse cible (ticks/s, 0 = maximum).
    pub speed: f64,
    /// Vitesse mesurée sur la dernière seconde.
    pub measured_tps: f64,
    pub population: usize,
    /// Dossier d'enregistrement courant.
    pub recording: Option<String>,
    /// Paramètres du monde courant, en JSON.
    pub params: Option<SimParams>,
    /// Dernière erreur d'enregistrement (les erreurs de commande sont renvoyées
    /// directement à l'appelant).
    pub error: Option<String>,
}

#[derive(Default)]
struct Shared {
    status: Status,
    planet: Arc<Vec<u8>>,
    frame: Arc<Vec<u8>>,
    /// Numéro de l'image publiée (croissant).
    frame_seq: u64,
}

type Reply = Sender<Result<(), String>>;

/// Poignée vers le fil de simulation.
pub struct Simulation {
    tx: Sender<(Command, Reply)>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl Default for Simulation {
    fn default() -> Self {
        Self::spawn()
    }
}

impl Simulation {
    /// Démarre le fil de simulation (sans monde).
    pub fn spawn() -> Simulation {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let worker_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("keegan-sim".into())
            .spawn(move || Worker::new(rx, worker_shared).run())
            .expect("création du fil de simulation");
        Simulation {
            tx,
            shared,
            thread: Some(thread),
        }
    }

    /// Envoie une commande et attend sa prise en compte.
    pub fn send(&self, cmd: Command) -> Result<(), String> {
        let (rtx, rrx) = mpsc::channel();
        self.tx
            .send((cmd, rtx))
            .map_err(|_| "le fil de simulation est arrêté".to_string())?;
        rrx.recv()
            .map_err(|_| "le fil de simulation est arrêté".to_string())?
    }

    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status.clone()
    }

    /// Planète encodée du monde courant (vide sans monde).
    /// Fiche d'un individu vivant du monde courant.
    pub fn inspect(&self, id: u64) -> Result<Option<Inspection>, String> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Inspect(id, tx))?;
        rx.recv()
            .map_err(|_| "le fil de simulation est arrêté".to_string())
    }

    pub fn planet(&self) -> Arc<Vec<u8>> {
        Arc::clone(&self.shared.lock().unwrap().planet)
    }

    /// Dernière image si elle est plus récente que `seen` ; renvoie aussi son numéro.
    pub fn frame_after(&self, seen: u64) -> Option<(u64, Arc<Vec<u8>>)> {
        let s = self.shared.lock().unwrap();
        (s.frame_seq > seen && !s.frame.is_empty()).then(|| (s.frame_seq, Arc::clone(&s.frame)))
    }
}

impl Drop for Simulation {
    fn drop(&mut self) {
        let _ = self.send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Worker {
    rx: Receiver<(Command, Reply)>,
    shared: Arc<Mutex<Shared>>,
    world: Option<World>,
    run_dir: Option<RunDir>,
    generation: u32,
    playing: bool,
    speed: f64,
    /// Repère de cadence : instant et tick au dernier changement de vitesse ou de lecture.
    anchor: (Instant, u64),
    last_frame: Instant,
    dirty: bool,
    tps_window: (Instant, u64),
    measured_tps: f64,
    last_checkpoint: u64,
    error: Option<String>,
}

impl Worker {
    fn new(rx: Receiver<(Command, Reply)>, shared: Arc<Mutex<Shared>>) -> Worker {
        let now = Instant::now();
        Worker {
            rx,
            shared,
            world: None,
            run_dir: None,
            generation: 0,
            playing: false,
            speed: 60.0,
            anchor: (now, 0),
            last_frame: now,
            dirty: false,
            tps_window: (now, 0),
            measured_tps: 0.0,
            last_checkpoint: 0,
            error: None,
        }
    }

    fn run(mut self) {
        loop {
            // Lecture des commandes : bloquante en pause, sinon non bloquante.
            let wait = if self.playing && self.world.is_some() {
                self.idle_time()
            } else {
                Duration::from_millis(100)
            };
            let first = if wait.is_zero() {
                self.rx.try_recv().ok()
            } else {
                match self.rx.recv_timeout(wait) {
                    Ok(m) => Some(m),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            let mut pending = first.into_iter().collect::<Vec<_>>();
            while let Ok(m) = self.rx.try_recv() {
                pending.push(m);
            }
            for (cmd, reply) in pending {
                if matches!(cmd, Command::Shutdown) {
                    self.finish_recording();
                    let _ = reply.send(Ok(()));
                    return;
                }
                let r = self.handle(cmd);
                // L'état publié reflète la commande avant que l'appelant ne reprenne la main.
                self.publish(false);
                let _ = reply.send(r);
            }
            if self.playing {
                self.advance();
            }
            self.publish(false);
        }
    }

    /// Temps à attendre avant le prochain tick dû, à la vitesse cible.
    fn idle_time(&self) -> Duration {
        if self.speed <= 0.0 {
            return Duration::ZERO;
        }
        let tick = self.world.as_ref().map_or(0, |w| w.tick());
        let done = tick.saturating_sub(self.anchor.1) as f64;
        let due_at = self.anchor.0 + Duration::from_secs_f64((done + 1.0) / self.speed);
        due_at
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(50))
    }

    fn reset_anchor(&mut self) {
        let tick = self.world.as_ref().map_or(0, |w| w.tick());
        self.anchor = (Instant::now(), tick);
    }

    fn handle(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::New { seed, params } => {
                let world = World::new(seed, *params).map_err(|e| e.to_string())?;
                self.finish_recording();
                self.install(world, None);
            }
            Command::Play => {
                self.require_world()?;
                self.playing = true;
                self.reset_anchor();
            }
            Command::Pause => {
                self.playing = false;
                self.checkpoint();
            }
            Command::Step(n) => {
                self.require_world()?;
                for _ in 0..n {
                    self.step_once();
                }
                self.publish(true);
            }
            Command::SetSpeed(s) => {
                if !s.is_finite() || s < 0.0 {
                    return Err(format!("vitesse invalide : {s}"));
                }
                self.speed = s;
                self.reset_anchor();
            }
            Command::SetTemperatureOffset(o) => {
                if !o.is_finite() {
                    return Err("écart de température invalide".into());
                }
                self.world_mut()?.set_global_temperature_offset(o);
                self.publish(true);
            }
            Command::Catastrophe(f) => {
                if !(0.0..=1.0).contains(&f) {
                    return Err(format!("fraction invalide : {f}"));
                }
                self.world_mut()?.catastrophe(f);
                self.publish(true);
            }
            Command::Record { dir, settings } => {
                self.require_world()?;
                if settings.interval == 0 || settings.bins == 0 {
                    return Err("réglages d'enregistrement invalides".into());
                }
                self.finish_recording();
                let world = self.world.as_ref().ok_or("aucun monde")?;
                let rd = RunDir::create(&dir, world, settings).map_err(|e| e.to_string())?;
                self.last_checkpoint = world.tick();
                self.run_dir = Some(rd);
                self.error = None;
            }
            Command::StopRecord => self.finish_recording(),
            Command::Open(dir) => {
                let (rd, world) = RunDir::open(&dir).map_err(|e| e.to_string())?;
                self.finish_recording();
                self.install(world, Some(rd));
            }
            Command::SaveTo(path) => {
                let bytes = self.world.as_ref().ok_or("aucun monde")?.save();
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            }
            Command::Inspect(id, out) => {
                let fiche = inspect(self.world.as_ref().ok_or("aucun monde")?, id);
                let _ = out.send(fiche);
            }
            Command::Shutdown => unreachable!(),
        }
        Ok(())
    }

    fn require_world(&self) -> Result<(), String> {
        self.world.as_ref().map(|_| ()).ok_or("aucun monde".into())
    }

    fn world_mut(&mut self) -> Result<&mut World, String> {
        self.world.as_mut().ok_or("aucun monde".into())
    }

    fn install(&mut self, world: World, run_dir: Option<RunDir>) {
        self.generation += 1;
        self.playing = false;
        self.last_checkpoint = world.tick();
        let planet = Arc::new(encode_planet(&world, self.generation));
        self.world = Some(world);
        self.run_dir = run_dir;
        self.error = None;
        self.reset_anchor();
        self.tps_window = (Instant::now(), self.anchor.1);
        self.measured_tps = 0.0;
        self.shared.lock().unwrap().planet = planet;
        self.publish(true);
    }

    fn step_once(&mut self) {
        let Some(world) = self.world.as_mut() else {
            return;
        };
        world.step();
        self.dirty = true;
        if let Some(rd) = self.run_dir.as_mut() {
            if let Err(e) = rd.after_step(world) {
                self.error = Some(format!("enregistrement : {e}"));
                self.run_dir = None;
                return;
            }
            if world.tick() - self.last_checkpoint >= CHECKPOINT_EVERY {
                self.checkpoint();
            }
        }
    }

    /// Avance selon la vitesse cible, pendant au plus une tranche.
    fn advance(&mut self) {
        let start = Instant::now();
        loop {
            let Some(world) = self.world.as_ref() else {
                return;
            };
            if self.speed > 0.0 {
                let elapsed = self.anchor.0.elapsed().as_secs_f64();
                let target = self.anchor.1 + (elapsed * self.speed) as u64;
                if world.tick() >= target {
                    break;
                }
                // Retard trop important (machine trop lente) : on rattrape sans accumuler.
                if target - world.tick() > (self.speed as u64).max(1) {
                    self.anchor = (Instant::now(), world.tick());
                }
            }
            self.step_once();
            if start.elapsed() >= SLICE {
                break;
            }
        }
    }

    fn checkpoint(&mut self) {
        let (Some(world), Some(rd)) = (self.world.as_ref(), self.run_dir.as_mut()) else {
            return;
        };
        if let Err(e) = rd.checkpoint(world) {
            self.error = Some(format!("sauvegarde : {e}"));
            self.run_dir = None;
        } else {
            self.last_checkpoint = world.tick();
        }
    }

    fn finish_recording(&mut self) {
        self.checkpoint();
        self.run_dir = None;
    }

    /// Publie l'état et, si nécessaire, une nouvelle image.
    fn publish(&mut self, force: bool) {
        let now = Instant::now();
        let tick = self.world.as_ref().map_or(0, |w| w.tick());
        let window = now.duration_since(self.tps_window.0);
        if window >= Duration::from_secs(1) {
            self.measured_tps =
                tick.saturating_sub(self.tps_window.1) as f64 / window.as_secs_f64();
            self.tps_window = (now, tick);
        }
        if !self.playing {
            self.measured_tps = 0.0;
        }
        let frame = if (self.dirty && now.duration_since(self.last_frame) >= FRAME_PERIOD) || force
        {
            self.world.as_ref().map(|w| {
                self.dirty = false;
                self.last_frame = now;
                Arc::new(encode_frame(w, self.generation))
            })
        } else {
            None
        };
        let mut s = self.shared.lock().unwrap();
        s.status = Status {
            generation: self.generation,
            has_world: self.world.is_some(),
            seed: self.world.as_ref().map_or(0, |w| w.seed()),
            tick,
            playing: self.playing,
            speed: self.speed,
            measured_tps: self.measured_tps,
            population: self.world.as_ref().map_or(0, |w| w.creatures().len()),
            recording: self
                .run_dir
                .as_ref()
                .map(|r| r.path().display().to_string()),
            params: if force || s.status.params.is_none() {
                self.world.as_ref().map(|w| w.params().clone())
            } else {
                s.status.params.clone()
            },
            error: self.error.clone(),
        };
        if let Some(f) = frame {
            s.frame = f;
            s.frame_seq += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keegan_core::params::{CreatureParams, WorldParams};
    use keegan_core::StateHash;

    fn params() -> SimParams {
        SimParams {
            world: WorldParams {
                width: 32,
                height: 20,
                ..WorldParams::default()
            },
            creatures: CreatureParams {
                initial_count: 60,
                ..CreatureParams::default()
            },
            ..SimParams::default()
        }
    }

    fn wait_until(sim: &Simulation, f: impl Fn(&Status) -> bool) -> Status {
        let start = Instant::now();
        loop {
            let s = sim.status();
            if f(&s) {
                return s;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "délai dépassé");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn commandes_de_base() {
        let sim = Simulation::spawn();
        assert!(sim.send(Command::Play).is_err());
        sim.send(Command::New {
            seed: 3,
            params: Box::new(params()),
        })
        .unwrap();
        let s = sim.status();
        assert_eq!(s.generation, 1);
        assert_eq!(s.tick, 0);
        assert!(!sim.planet().is_empty());
        let (seq, _) = sim.frame_after(0).unwrap();
        sim.send(Command::Step(10)).unwrap();
        assert_eq!(sim.status().tick, 10);
        let (seq2, _) = sim.frame_after(seq).unwrap();
        assert!(seq2 > seq);
        assert!(sim.frame_after(seq2).is_none());
        sim.send(Command::SetSpeed(0.0)).unwrap();
        sim.send(Command::Play).unwrap();
        wait_until(&sim, |s| s.tick >= 200);
        sim.send(Command::Pause).unwrap();
        assert!(!sim.status().playing);
        assert!(sim.send(Command::Catastrophe(2.0)).is_err());
        sim.send(Command::Catastrophe(0.5)).unwrap();
    }

    /// Le fil ne change pas la simulation : même état qu'un run direct.
    #[test]
    fn determinisme_preserve() {
        let sim = Simulation::spawn();
        sim.send(Command::New {
            seed: 9,
            params: Box::new(params()),
        })
        .unwrap();
        sim.send(Command::SetSpeed(0.0)).unwrap();
        sim.send(Command::Play).unwrap();
        wait_until(&sim, |s| s.tick >= 150);
        sim.send(Command::Pause).unwrap();
        let tick = sim.status().tick;
        let dir = std::env::temp_dir().join(format!("keegan-view-det-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.kgs");
        sim.send(Command::SaveTo(file.clone())).unwrap();
        let saved = World::load(&std::fs::read(&file).unwrap()).unwrap();
        let mut direct = World::new(9, params()).unwrap();
        direct.run(tick);
        assert_eq!(saved.state_hash(), direct.state_hash());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn enregistrement_et_reouverture() {
        let dir = std::env::temp_dir().join(format!("keegan-view-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sim = Simulation::spawn();
        sim.send(Command::New {
            seed: 4,
            params: Box::new(params()),
        })
        .unwrap();
        sim.send(Command::Record {
            dir: dir.clone(),
            settings: RecordSettings::default(),
        })
        .unwrap();
        assert!(sim.status().recording.is_some());
        sim.send(Command::Step(250)).unwrap();
        sim.send(Command::StopRecord).unwrap();
        assert!(sim.status().recording.is_none());
        sim.send(Command::Open(dir.clone())).unwrap();
        let s = sim.status();
        assert_eq!(s.generation, 2);
        assert_eq!(s.tick, 250);
        assert!(s.recording.is_some());
        let h = keegan_core::run_dir::load_history(&dir).unwrap();
        assert_eq!(h.samples.last().unwrap().tick, 200);
        drop(sim);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
