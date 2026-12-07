//! Test de référence du déterminisme (PLAN.md, section 3.6).
//!
//! Une graine fixe, un nombre fixe de ticks, et le hash de l'état final comparé à
//! une valeur enregistrée. Ce test tourne dans la CI sur Linux, macOS et Windows :
//! s'il échoue sur un OS, c'est un bug de déterminisme à corriger immédiatement.
//!
//! Si le modèle change **volontairement** (nouvelle règle, nouveau paramètre par
//! défaut), mettre à jour `EXPECTED_HASH` avec la valeur affichée par l'échec, et
//! le signaler dans le message de commit.

use keegan_core::params::{CreatureParams, SimParams, WorldParams};
use keegan_core::{StateHash, World};

const SEED: u64 = 20_261_207;
const TICKS: u64 = 1_500;
const EXPECTED_HASH: u64 = 0x1c86_ac87_ccfd_2199;

fn reference_params() -> SimParams {
    SimParams {
        world: WorldParams {
            width: 48,
            height: 32,
            ..WorldParams::default()
        },
        creatures: CreatureParams {
            initial_count: 120,
            ..CreatureParams::default()
        },
        ..SimParams::default()
    }
}

#[test]
fn hash_de_reference() {
    let mut world = World::new(SEED, reference_params()).unwrap();
    world.run(TICKS);
    // Le run de référence doit rester non trivial pour être un bon témoin.
    assert!(
        world.creatures().len() > 50,
        "population de référence trop faible : {}",
        world.creatures().len()
    );
    assert!(world.counters().births > 1_000);
    // Le run de référence exerce la prédation, le climat saisonnier et les espèces.
    assert!(world.counters().deaths_predation > 0);
    assert!(world.climate().computed_at > 0);
    assert!(!world.species().all().is_empty());
    let hash = world.state_hash();
    assert_eq!(
        hash, EXPECTED_HASH,
        "hash de l'état après {TICKS} ticks : 0x{hash:016x} (attendu 0x{EXPECTED_HASH:016x})"
    );
}

#[test]
fn le_hash_change_avec_la_graine() {
    let mut a = World::new(SEED, reference_params()).unwrap();
    let mut b = World::new(SEED + 1, reference_params()).unwrap();
    a.run(50);
    b.run(50);
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn un_run_decoupe_donne_le_meme_etat() {
    let mut a = World::new(SEED, reference_params()).unwrap();
    a.run(300);
    let mut b = World::new(SEED, reference_params()).unwrap();
    for _ in 0..3 {
        b.run(100);
    }
    assert_eq!(a.state_hash(), b.state_hash());
}
