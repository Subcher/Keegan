//! Dossier de run : un run enregistré sur disque, que l'on peut interrompre,
//! reprendre et analyser.
//!
//! - `state.kgs` : dernière sauvegarde complète (format [`crate::save`]), écrite
//!   de façon atomique (fichier temporaire puis renommage) ;
//! - `history.kgh` : historique (format [`crate::history`]), complété au fil du run.
//!
//! Ces entrées-sorties ne participent pas à la simulation (elles ne font que lire
//! l'état) et peuvent donc se faire depuis un autre fil que celui de la simulation.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::history::{read_history, read_history_header, History, RecordSettings, Recorder};
use crate::world::World;

pub const STATE_FILE: &str = "state.kgs";
pub const HISTORY_FILE: &str = "history.kgh";

/// Un dossier de run ouvert en écriture.
pub struct RunDir {
    path: PathBuf,
    recorder: Recorder,
    history: File,
}

fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

impl RunDir {
    /// Crée un nouveau dossier de run (le dossier peut exister mais ne doit pas déjà
    /// contenir de run) et y écrit l'état initial et le premier échantillon.
    pub fn create(path: &Path, world: &World, settings: RecordSettings) -> io::Result<RunDir> {
        fs::create_dir_all(path)?;
        if path.join(HISTORY_FILE).exists() || path.join(STATE_FILE).exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} contient déjà un run", path.display()),
            ));
        }
        let recorder = Recorder::new(settings);
        let mut history = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(path.join(HISTORY_FILE))?;
        history.write_all(&recorder.header(world))?;
        let mut dir = RunDir {
            path: path.to_path_buf(),
            recorder,
            history,
        };
        if dir.recorder.due(world) {
            dir.append(&dir.recorder.sample(world))?;
        }
        dir.checkpoint(world)?;
        Ok(dir)
    }

    /// Rouvre un dossier de run : renvoie le dossier et le monde rechargé depuis la
    /// dernière sauvegarde.
    pub fn open(path: &Path) -> io::Result<(RunDir, World)> {
        let state = fs::read(path.join(STATE_FILE))?;
        let world = World::load(&state).map_err(invalid)?;
        let head = fs::read(path.join(HISTORY_FILE))?;
        let (_, _, settings) = read_history_header(&head).map_err(invalid)?;
        let history = OpenOptions::new()
            .append(true)
            .open(path.join(HISTORY_FILE))?;
        Ok((
            RunDir {
                path: path.to_path_buf(),
                recorder: Recorder::new(settings),
                history,
            },
            world,
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn settings(&self) -> RecordSettings {
        self.recorder.settings
    }

    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.history.write_all(bytes)
    }

    /// À appeler après chaque tick : ajoute un échantillon s'il est dû.
    pub fn after_step(&mut self, world: &World) -> io::Result<()> {
        if self.recorder.due(world) {
            let bytes = self.recorder.sample(world);
            self.append(&bytes)?;
        }
        Ok(())
    }

    /// Point de sauvegarde : écrit l'état complet et l'arbre des espèces.
    pub fn checkpoint(&mut self, world: &World) -> io::Result<()> {
        let bytes = self.recorder.species_snapshot(world);
        self.append(&bytes)?;
        self.history.flush()?;
        let tmp = self.path.join(format!("{STATE_FILE}.tmp"));
        {
            let mut f = File::create(&tmp)?;
            f.write_all(&world.save())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, self.path.join(STATE_FILE))?;
        Ok(())
    }
}

/// Lit l'historique d'un dossier de run (analyse après coup).
pub fn load_history(path: &Path) -> io::Result<History> {
    let data = fs::read(path.join(HISTORY_FILE))?;
    read_history(&data).map_err(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::StateHash;
    use crate::params::{CreatureParams, SimParams, WorldParams};

    fn params() -> SimParams {
        SimParams {
            world: WorldParams {
                width: 40,
                height: 24,
                ..WorldParams::default()
            },
            creatures: CreatureParams {
                initial_count: 80,
                ..CreatureParams::default()
            },
            ..SimParams::default()
        }
    }

    #[test]
    fn fermer_rouvrir_analyser() {
        let dir = std::env::temp_dir().join(format!("keegan-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut world = World::new(8, params()).unwrap();
        let mut run = RunDir::create(&dir, &world, RecordSettings::default()).unwrap();
        for _ in 0..450 {
            world.step();
            run.after_step(&world).unwrap();
        }
        run.checkpoint(&world).unwrap();
        drop(run);
        assert!(RunDir::create(&dir, &world, RecordSettings::default()).is_err());

        let (mut run, mut resumed) = RunDir::open(&dir).unwrap();
        assert_eq!(resumed.state_hash(), world.state_hash());
        for _ in 0..300 {
            resumed.step();
            run.after_step(&resumed).unwrap();
        }
        run.checkpoint(&resumed).unwrap();
        let h = load_history(&dir).unwrap();
        let ticks: Vec<u64> = h.samples.iter().map(|s| s.tick).collect();
        assert_eq!(ticks, (0..=7).map(|k| k * 100).collect::<Vec<_>>());
        assert_eq!(h.species, *resumed.species());
        fs::remove_dir_all(&dir).unwrap();
    }
}
