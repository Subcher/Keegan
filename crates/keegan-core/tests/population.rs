//! Critères de réussite des étapes 1 et 2.
//!
//! - Étape 1 : une population d'herbivores seuls se stabilise sans s'éteindre ni
//!   exploser, et les traits évoluent en restant bornés.
//! - Étape 2 : sur la carte par défaut, herbivores et carnivores coexistent.
//!   (Le calibrage complet, 5 graines × 200 000 ticks, est trop long pour la CI :
//!   voir `cargo run --release -p keegan-cli -- --seed N --ticks 200000`.)

use keegan_core::genome::Trait;
use keegan_core::params::{ClimateMode, CreatureParams, SimParams, WorldParams};
use keegan_core::{Stats, World};

fn herbivores_only(wrap_x: bool) -> SimParams {
    let mut p = SimParams {
        world: WorldParams {
            width: 64,
            height: 40,
            wrap_x,
            ..WorldParams::default()
        },
        creatures: CreatureParams {
            initial_count: 100,
            initial_carnivore_fraction: 0.0,
            ..CreatureParams::default()
        },
        ..SimParams::default()
    };
    p.climate.mode = ClimateMode::Fixed;
    p
}

fn check_herbivores(seed: u64, wrap_x: bool) {
    let p = herbivores_only(wrap_x);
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
        // Le régime carnivore peut réapparaître par mutation de l'ADN, mais reste
        // marginal sans population de proies établie pour lui.
        assert!(
            s.carnivores * 20 <= s.population,
            "graine {seed} : {} carnivores sur {}",
            s.carnivores,
            s.population
        );
        if checkpoint > 12 {
            late.push(s.population as f64);
        }
    }
    let mean = late.iter().sum::<f64>() / late.len() as f64;
    for &x in &late {
        assert!(
            x > 0.5 * mean && x < 1.5 * mean,
            "graine {seed} : population instable ({x} pour une moyenne de {mean:.0})"
        );
    }
    assert!(
        mean > 200.0,
        "graine {seed} : population trop faible ({mean:.0})"
    );
    let fin = Stats::collect(&world);
    let size0 = initial.trait_summary(Trait::Size).mean;
    let size1 = fin.trait_summary(Trait::Size).mean;
    assert!(
        (size1 - size0).abs() > 0.05,
        "graine {seed} : aucune évolution de la taille"
    );
    assert!(size1 >= cp.size_min && size1 <= cp.size_max);
}

#[test]
fn herbivores_seuls_stables_avec_bouclage() {
    for seed in [1, 2] {
        check_herbivores(seed, true);
    }
}

#[test]
fn herbivores_seuls_stables_sans_bouclage() {
    check_herbivores(3, false);
}

#[test]
fn herbivores_et_carnivores_coexistent() {
    let mut world = World::new(1, SimParams::default()).unwrap();
    world.run(2_000);
    let mut predation = world.counters().deaths_predation;
    for _ in 0..6 {
        world.run(1_000);
        let s = Stats::collect(&world);
        assert!(
            s.herbivores > 50,
            "herbivores : {} au tick {}",
            s.herbivores,
            s.tick
        );
        assert!(
            s.carnivores > 10,
            "carnivores : {} au tick {}",
            s.carnivores,
            s.tick
        );
        let c = world.counters().deaths_predation;
        assert!(
            c > predation,
            "aucune prédation entre deux points de contrôle"
        );
        predation = c;
    }
}
