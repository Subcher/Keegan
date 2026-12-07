//! Moteur de simulation Keegan.
//!
//! Ce crate ne dépend d'aucune bibliothèque graphique. Toute la logique de
//! simulation y est déterministe : voir la section 3 de `PLAN.md`.
//!
//! Point d'entrée : [`World`], créé à partir d'une graine et de [`SimParams`],
//! puis avancé tick par tick avec [`World::step`].

pub mod behavior;
pub mod biome;
pub mod climate;
pub mod codec;
pub mod creature;
pub mod export;
pub mod genome;
pub mod hash;
pub mod hex;
pub mod history;
pub mod noise;
pub mod params;
pub mod planet;
pub mod plants;
pub mod rng;
pub mod run_dir;
pub mod save;
pub mod species;
pub mod stats;
pub mod world;

pub use hash::StateHash;
pub use params::SimParams;
pub use stats::Stats;
pub use world::World;
