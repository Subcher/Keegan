//! Critère de réussite de l'étape 1 : une population d'herbivores se stabilise
//! sans s'éteindre ni exploser, et les traits dérivent en restant bornés.

use keegan_core::genome::Trait;
use keegan_core::params::{CreatureParams, SimParams, WorldParams};
use keegan_core::{Stats, World};

fn params(wrap_x: bool) -> SimParams {
    SimParams {
        world: WorldParams {
            width: 64,
            height: 40,
            wrap_x,
            ..WorldParams::default()
        },
        creatures: CreatureParams {
            initial_count: 100,
            ..CreatureParams::default()
        },
        ..SimParams::default()
    }
}

fn run_and_check(seed: u64, wrap_x: bool) {
    let p = params(wrap_x);
    let cp = p.creatures.clone();
    let mut world = World::new(seed, p).unwrap();
    let initial = Stats::collect(&world);
    let mut late = Vec::new();
    for checkpoint in 1..=24 {
        world.run(250);
        let s = Stats::collect(&world);
        assert!(
            s.population > 0,
            "graine {seed} : extinction au tick {}",
            s.tick
        );
        assert!(
            s.population < cp.max_population as usize / 4,
            "graine {seed} : explosion ({} individus au tick {})",
            s.population,
            s.tick
        );
        for t in Trait::ALL {
            let ts = s.trait_summary(t);
            assert!(ts.mean.is_finite() && ts.std.is_finite());
        }
        if checkpoint > 12 {
            late.push(s.population as f64);
        }
    }
    // Stabilité : sur la seconde moitié du run, la population reste dans une bande
    // raisonnable autour de sa moyenne.
    let mean = late.iter().sum::<f64>() / late.len() as f64;
    for &x in &late {
        assert!(
            x > 0.5 * mean && x < 1.5 * mean,
            "graine {seed} : population instable ({x} pour une moyenne de {mean:.0})"
        );
    }
    // La population initiale (100) a crû jusqu'à la capacité du milieu.
    assert!(
        mean > 200.0,
        "graine {seed} : population moyenne trop faible ({mean:.0})"
    );
    // Les traits ont évolué (la sélection agit) tout en restant dans leurs bornes.
    let fin = Stats::collect(&world);
    let size0 = initial.trait_summary(Trait::Size).mean;
    let size1 = fin.trait_summary(Trait::Size).mean;
    assert!(
        (size1 - size0).abs() > 0.05,
        "graine {seed} : aucune évolution de la taille"
    );
    assert!(size1 >= cp.size_min && size1 <= cp.size_max);
    let temp = fin.trait_summary(Trait::TemperaturePref);
    assert!(temp.min >= cp.temp_pref_min && temp.max <= cp.temp_pref_max);
}

#[test]
fn population_stable_avec_bouclage() {
    for seed in [1, 2] {
        run_and_check(seed, true);
    }
}

#[test]
fn population_stable_sans_bouclage() {
    run_and_check(3, false);
}
