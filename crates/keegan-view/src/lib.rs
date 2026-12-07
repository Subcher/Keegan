//! Pont entre le cœur de simulation et l'interface : fil de simulation,
//! instantanés binaires et passerelle HTTP de développement.
//!
//! Ce crate ne dépend d'aucune bibliothèque d'interface : l'application Tauri
//! (`app/src-tauri`) et le serveur `keegan-serve` l'utilisent de la même façon.

pub mod analysis;
pub mod api;
pub mod controller;
pub mod docs;
pub mod inspect;
pub mod presets;
pub mod snapshot;

pub use controller::{Command, Simulation, Status};
