//! Statistiques instantanées d'un monde (pour le CLI et, plus tard, l'interface).

use crate::genome::{Trait, GENE_COUNT};
use crate::world::{Counters, World};

/// Résumé d'un trait sur la population, en valeurs physiques (phénotype).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TraitSummary {
    pub mean: f64,
    pub std: f64,
    pub min: f64,
    pub max: f64,
}

/// Instantané des statistiques à un tick donné.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub tick: u64,
    pub population: usize,
    pub counters: Counters,
    /// Biomasse végétale totale et capacité totale, en E.
    pub biomass: f64,
    pub biomass_capacity: f64,
    /// Résumé de chaque trait, dans l'ordre de [`Trait::ALL`].
    pub traits: [TraitSummary; GENE_COUNT],
    /// Énergie moyenne en fraction de la réserve maximale.
    pub mean_energy_fraction: f64,
    /// Âge moyen, en ticks.
    pub mean_age: f64,
    /// Nombre d'hexagones occupés par au moins une créature.
    pub occupied_hexes: usize,
}

impl Stats {
    pub fn collect(world: &World) -> Stats {
        let creatures = world.creatures();
        let n = creatures.len();
        let mut traits = [TraitSummary::default(); GENE_COUNT];
        let mut mean_energy_fraction = 0.0;
        let mut mean_age = 0.0;
        if n > 0 {
            let mut sum = [0.0; GENE_COUNT];
            let mut sum2 = [0.0; GENE_COUNT];
            let mut min = [f64::INFINITY; GENE_COUNT];
            let mut max = [f64::NEG_INFINITY; GENE_COUNT];
            for c in creatures {
                for t in Trait::ALL {
                    let k = t as usize;
                    let v = c.phenotype.trait_value(t);
                    sum[k] += v;
                    sum2[k] += v * v;
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
                mean_energy_fraction += c.energy / c.phenotype.energy_capacity;
                mean_age += c.age as f64;
            }
            let nf = n as f64;
            for k in 0..GENE_COUNT {
                let mean = sum[k] / nf;
                let var = (sum2[k] / nf - mean * mean).max(0.0);
                traits[k] = TraitSummary {
                    mean,
                    std: var.sqrt(),
                    min: min[k],
                    max: max[k],
                };
            }
            mean_energy_fraction /= nf;
            mean_age /= nf;
        }
        let planet = world.planet();
        let occupied_hexes = (0..planet.len() as u32)
            .filter(|&i| world.occupancy(i) > 0)
            .count();
        Stats {
            tick: world.tick(),
            population: n,
            counters: world.counters(),
            biomass: world.plants().total(),
            biomass_capacity: world.plants().total_capacity(),
            traits,
            mean_energy_fraction,
            mean_age,
            occupied_hexes,
        }
    }

    pub fn trait_summary(&self, t: Trait) -> TraitSummary {
        self.traits[t as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{CreatureParams, SimParams, WorldParams};

    #[test]
    fn statistiques_coherentes() {
        let p = SimParams {
            world: WorldParams {
                width: 32,
                height: 20,
                ..WorldParams::default()
            },
            creatures: CreatureParams {
                initial_count: 50,
                ..CreatureParams::default()
            },
            ..SimParams::default()
        };
        let mut w = World::new(2, p).unwrap();
        w.run(20);
        let s = Stats::collect(&w);
        assert_eq!(s.tick, 20);
        assert_eq!(s.population, w.creatures().len());
        assert!(s.biomass > 0.0 && s.biomass <= s.biomass_capacity);
        assert!(s.occupied_hexes <= s.population && s.occupied_hexes > 0);
        for t in Trait::ALL {
            let ts = s.trait_summary(t);
            assert!(ts.min <= ts.mean && ts.mean <= ts.max);
            assert!(ts.std >= 0.0);
        }
        assert!(s.mean_energy_fraction > 0.0 && s.mean_energy_fraction <= 1.0);
    }

    #[test]
    fn population_vide() {
        let p = SimParams {
            world: WorldParams {
                width: 32,
                height: 20,
                ..WorldParams::default()
            },
            creatures: CreatureParams {
                initial_count: 0,
                ..CreatureParams::default()
            },
            ..SimParams::default()
        };
        let w = World::new(2, p).unwrap();
        let s = Stats::collect(&w);
        assert_eq!(s.population, 0);
        assert_eq!(s.mean_age, 0.0);
    }
}
