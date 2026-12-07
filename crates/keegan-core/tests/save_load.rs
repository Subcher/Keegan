//! Critère de l'étape 3 : reprendre un run rechargé donne exactement la même suite
//! que ne pas l'avoir interrompu.

use keegan_core::params::{ClimateMode, CreatureParams, SimParams, WorldParams};
use keegan_core::{StateHash, World};

fn params(mode: ClimateMode) -> SimParams {
    let mut p = SimParams {
        world: WorldParams {
            width: 56,
            height: 36,
            ..WorldParams::default()
        },
        creatures: CreatureParams {
            initial_count: 150,
            ..CreatureParams::default()
        },
        ..SimParams::default()
    };
    p.climate.mode = mode;
    p
}

fn check(mode: ClimateMode, seed: u64, split: u64, rest: u64) {
    let mut straight = World::new(seed, params(mode)).unwrap();
    straight.run(split + rest);

    let mut first = World::new(seed, params(mode)).unwrap();
    first.run(split);
    let bytes = first.save();
    drop(first);
    let mut resumed = World::load(&bytes).unwrap();
    resumed.run(rest);

    assert_eq!(resumed.tick(), straight.tick());
    assert_eq!(resumed.creatures().len(), straight.creatures().len());
    assert_eq!(resumed.state_hash(), straight.state_hash());
}

#[test]
fn reprise_identique_climat_saisonnier() {
    // Coupure en dehors d'un multiple de l'intervalle du climat et du recensement.
    check(ClimateMode::Seasonal, 11, 437, 600);
}

#[test]
fn reprise_identique_derive() {
    check(ClimateMode::Drift, 12, 500, 500);
}

#[test]
fn reprise_identique_climat_fixe() {
    check(ClimateMode::Fixed, 13, 1, 300);
}

#[test]
fn reprise_apres_evenements() {
    let p = params(ClimateMode::Seasonal);
    let mut straight = World::new(5, p.clone()).unwrap();
    straight.run(213);
    straight.set_global_temperature_offset(-3.5);
    straight.run(100);
    straight.catastrophe(0.3);
    let bytes = straight.save();
    let mut resumed = World::load(&bytes).unwrap();
    straight.run(400);
    resumed.run(400);
    assert_eq!(resumed.state_hash(), straight.state_hash());
}
