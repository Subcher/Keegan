//! Le monde simulé : planète, végétation, créatures, et la boucle de simulation.
//!
//! # Déroulement d'un tick
//!
//! 1. Repousse des plantes sur toute la carte.
//! 2. Chaque créature présente au début du tick agit, **dans l'ordre du tableau** :
//!    vieillir, percevoir, décider, se déplacer, brouter, payer son entretien,
//!    mourir (faim ou vieillesse) ou éventuellement se reproduire.
//!    Les nouveau-nés sont ajoutés en fin de tableau et n'agissent qu'au tick suivant.
//! 3. Les morts sont retirés en conservant l'ordre des survivants.
//!
//! Tout se passe sur un seul thread, avec un seul générateur aléatoire.

use crate::behavior::{Action, CellView, DecisionPolicy, Perception, RuleBased};
use crate::creature::{normalize, Creature, CreatureId, DeathCause, Phenotype};
use crate::genome::{Genome, Trait, GENE_COUNT};
use crate::hash::{StateHash, StateHasher};
use crate::hex::{HexIndex, NO_HEX};
use crate::params::{CreatureParams, ParamError, SimParams};
use crate::planet::{Planet, Terrain};
use crate::plants::Vegetation;
use crate::rng::Rng;

/// Flux aléatoire de la simulation (distinct de celui de la planète).
const STREAM_SIMULATION: u64 = 100;

/// Écart-type des gènes des créatures initiales autour de 0.5.
const INITIAL_GENE_SPREAD: f64 = 0.05;

/// Compteurs cumulés depuis le début du run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub births: u64,
    pub deaths_starvation: u64,
    pub deaths_old_age: u64,
}

/// État complet d'un run.
#[derive(Clone, Debug)]
pub struct World {
    seed: u64,
    params: SimParams,
    planet: Planet,
    plants: Vegetation,
    creatures: Vec<Creature>,
    /// Nombre de créatures sur chaque hexagone (dérivé de `creatures`).
    occupancy: Vec<u32>,
    rng: Rng,
    tick: u64,
    next_id: CreatureId,
    counters: Counters,
    policy: RuleBased,
    // Tampons de travail, réutilisés d'un tick à l'autre (pas d'état).
    disk_buf: Vec<(HexIndex, u32)>,
    cell_buf: Vec<CellView>,
    dead_buf: Vec<bool>,
}

impl World {
    /// Crée un monde : génère la planète et place les créatures initiales.
    pub fn new(seed: u64, params: SimParams) -> Result<World, ParamError> {
        params.validate()?;
        let planet = Planet::generate(seed, &params.world);
        let plants = Vegetation::new(&planet, &params.plants);
        let mut rng = Rng::derive(seed, STREAM_SIMULATION);
        let policy = RuleBased::new(params.behavior.clone());

        // Hexagones de départ : terre assez fertile, à défaut toute la terre.
        let mut spawn: Vec<HexIndex> = (0..planet.len() as HexIndex)
            .filter(|&i| planet.is_passable(i) && planet.fertility[i as usize] >= 0.2)
            .collect();
        if spawn.is_empty() {
            spawn = (0..planet.len() as HexIndex)
                .filter(|&i| planet.is_passable(i))
                .collect();
        }
        if spawn.is_empty() {
            return Err(ParamError("la planète n'a aucune terre".into()));
        }

        let cp = &params.creatures;
        let mut creatures = Vec::with_capacity(cp.initial_count as usize);
        let mut occupancy = vec![0u32; planet.len()];
        for id in 0..cp.initial_count as u64 {
            let hex = spawn[rng.below(spawn.len() as u64) as usize];
            let mut genes = [0.5; GENE_COUNT];
            for g in &mut genes {
                *g = (0.5 + INITIAL_GENE_SPREAD * rng.normal_approx()).clamp(0.0, 1.0);
            }
            let mut genome = Genome::from_genes(genes);
            // Les fondateurs sont adaptés au climat de leur hexagone de départ.
            genome.set(
                Trait::TemperaturePref,
                normalize(
                    cp.temp_pref_min,
                    cp.temp_pref_max,
                    planet.temperature[hex as usize],
                ),
            );
            let phenotype = Phenotype::express(&genome, cp);
            let max_age = phenotype.draw_max_age(cp, &mut rng);
            let age = rng.below(max_age as u64 / 2 + 1) as u32;
            creatures.push(Creature {
                id,
                parent: None,
                birth_tick: 0,
                hex,
                energy: cp.initial_energy_fraction * phenotype.energy_capacity,
                age,
                max_age,
                move_points: 0.0,
                genome,
                phenotype,
            });
            occupancy[hex as usize] += 1;
        }

        Ok(World {
            seed,
            next_id: cp.initial_count as u64,
            params,
            planet,
            plants,
            creatures,
            occupancy,
            rng,
            tick: 0,
            counters: Counters::default(),
            policy,
            disk_buf: Vec::new(),
            cell_buf: Vec::new(),
            dead_buf: Vec::new(),
        })
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn params(&self) -> &SimParams {
        &self.params
    }

    pub fn planet(&self) -> &Planet {
        &self.planet
    }

    pub fn plants(&self) -> &Vegetation {
        &self.plants
    }

    pub fn creatures(&self) -> &[Creature] {
        &self.creatures
    }

    /// Nombre de ticks déjà simulés.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// Nombre de créatures sur un hexagone.
    pub fn occupancy(&self, i: HexIndex) -> u32 {
        self.occupancy[i as usize]
    }

    /// Simule `n` ticks.
    pub fn run(&mut self, n: u64) {
        for _ in 0..n {
            self.step();
        }
    }

    /// Simule un tick.
    pub fn step(&mut self) {
        let World {
            params,
            planet,
            plants,
            creatures,
            occupancy,
            rng,
            tick,
            next_id,
            counters,
            policy,
            disk_buf,
            cell_buf,
            dead_buf,
            ..
        } = self;
        let cp = &params.creatures;

        plants.grow(&params.plants);

        let n0 = creatures.len();
        dead_buf.clear();
        dead_buf.resize(n0, false);
        let mut alive = n0;

        for i in 0..n0 {
            let mut c = creatures[i];
            let ph = c.phenotype;
            c.age += 1;

            // Perception : hexagones de terre dans le rayon de vision.
            planet.grid.disk(c.hex, ph.vision_radius, disk_buf);
            cell_buf.clear();
            for &(h, d) in disk_buf.iter() {
                if planet.is_passable(h) {
                    let mut occupants = occupancy[h as usize];
                    if h == c.hex {
                        occupants -= 1;
                    }
                    cell_buf.push(CellView {
                        hex: h,
                        distance: d,
                        biomass: plants.biomass(h),
                        occupants,
                    });
                }
            }
            let perception = Perception {
                here: c.hex,
                energy: c.energy,
                energy_capacity: ph.energy_capacity,
                cells: cell_buf,
            };
            let action = policy.decide(&perception, rng);

            // Déplacement pas à pas, limité par les points de mouvement.
            let max_points = ph.speed.max(cp.mountain_move_cost);
            c.move_points = (c.move_points + ph.speed).min(max_points);
            if let Action::MoveToward(target) = action {
                while c.hex != target {
                    let Some(next) = step_toward(planet, c.hex, target) else {
                        break;
                    };
                    let factor = terrain_factor(planet.terrain[next as usize], cp);
                    if c.move_points < factor {
                        break;
                    }
                    c.move_points -= factor;
                    c.energy -= ph.move_cost(factor, cp);
                    occupancy[c.hex as usize] -= 1;
                    occupancy[next as usize] += 1;
                    c.hex = next;
                }
            }

            // Broutage : jamais plus que ce que la réserve peut accueillir.
            if cp.plant_digestion > 0.0 {
                let room = (ph.energy_capacity - c.energy).max(0.0);
                let want = ph.bite(cp).min(room / cp.plant_digestion);
                c.energy += plants.graze(c.hex, want) * cp.plant_digestion;
            }

            // Entretien.
            c.energy -= ph.upkeep(planet.temperature[c.hex as usize], cp);

            // Mort.
            let death = if c.energy <= 0.0 {
                Some(DeathCause::Starvation)
            } else if c.age >= c.max_age {
                Some(DeathCause::OldAge)
            } else {
                None
            };
            if let Some(cause) = death {
                match cause {
                    DeathCause::Starvation => counters.deaths_starvation += 1,
                    DeathCause::OldAge => counters.deaths_old_age += 1,
                }
                dead_buf[i] = true;
                occupancy[c.hex as usize] -= 1;
                alive -= 1;
                creatures[i] = c;
                continue;
            }

            // Reproduction asexuée.
            if alive < cp.max_population as usize && c.energy >= ph.repro_threshold(cp) {
                let transfer = ph.repro_transfer();
                c.energy -= transfer * (1.0 + cp.birth_overhead);
                let genome = c.genome.mutated(rng, cp.mutation_sigma);
                let child_ph = Phenotype::express(&genome, cp);
                let hex = random_land_neighbor(planet, c.hex, rng).unwrap_or(c.hex);
                let max_age = child_ph.draw_max_age(cp, rng);
                creatures.push(Creature {
                    id: *next_id,
                    parent: Some(c.id),
                    birth_tick: *tick,
                    hex,
                    energy: transfer.min(child_ph.energy_capacity),
                    age: 0,
                    max_age,
                    move_points: 0.0,
                    genome,
                    phenotype: child_ph,
                });
                dead_buf.push(false);
                *next_id += 1;
                occupancy[hex as usize] += 1;
                alive += 1;
                counters.births += 1;
            }
            creatures[i] = c;
        }

        // Retrait des morts, ordre des survivants conservé.
        let mut k = 0;
        creatures.retain(|_| {
            let keep = !dead_buf[k];
            k += 1;
            keep
        });
        *tick += 1;
    }
}

/// Multiplicateur de coût (points de mouvement et énergie) pour entrer sur un terrain.
fn terrain_factor(t: Terrain, cp: &CreatureParams) -> f64 {
    match t {
        Terrain::Mountain => cp.mountain_move_cost,
        _ => 1.0,
    }
}

/// Voisin de terre qui rapproche le plus de `target` (le premier dans l'ordre des
/// directions en cas d'égalité), ou `None` si aucun ne rapproche.
fn step_toward(planet: &Planet, from: HexIndex, target: HexIndex) -> Option<HexIndex> {
    let grid = &planet.grid;
    let mut best = None;
    let mut best_d = grid.distance(from, target);
    for &n in grid.neighbors(from) {
        if n != NO_HEX && planet.is_passable(n) {
            let d = grid.distance(n, target);
            if d < best_d {
                best_d = d;
                best = Some(n);
            }
        }
    }
    best
}

/// Voisin de terre tiré au hasard, ou `None` si l'hexagone est isolé.
fn random_land_neighbor(planet: &Planet, from: HexIndex, rng: &mut Rng) -> Option<HexIndex> {
    let neighbors = planet.grid.neighbors(from);
    let count = neighbors
        .iter()
        .filter(|&&n| n != NO_HEX && planet.is_passable(n))
        .count();
    if count == 0 {
        return None;
    }
    let k = rng.below(count as u64) as usize;
    neighbors
        .iter()
        .copied()
        .filter(|&n| n != NO_HEX && planet.is_passable(n))
        .nth(k)
}

impl StateHash for World {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_u64(self.seed);
        h.write_u64(self.tick);
        h.write_u64(self.next_id);
        for s in self.rng.state() {
            h.write_u64(s);
        }
        h.write_u64(self.counters.births);
        h.write_u64(self.counters.deaths_starvation);
        h.write_u64(self.counters.deaths_old_age);
        self.planet.hash_state(h);
        self.plants.hash_state(h);
        h.write_u64(self.creatures.len() as u64);
        for c in &self.creatures {
            c.hash_state(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;

    fn small_params() -> SimParams {
        SimParams {
            world: WorldParams {
                width: 40,
                height: 24,
                ..WorldParams::default()
            },
            creatures: CreatureParams {
                initial_count: 60,
                ..CreatureParams::default()
            },
            ..SimParams::default()
        }
    }

    fn check_invariants(w: &World) {
        let mut occ = vec![0u32; w.planet.len()];
        let mut prev_id = None;
        for c in &w.creatures {
            assert!(w.planet.is_passable(c.hex), "créature dans l'océan");
            assert!(c.energy > 0.0);
            assert!(c.energy <= c.phenotype.energy_capacity + 1e-9);
            assert!(c.age < c.max_age);
            assert_eq!(
                c.phenotype,
                Phenotype::express(&c.genome, &w.params.creatures)
            );
            occ[c.hex as usize] += 1;
            // Les identifiants restent croissants dans le tableau.
            if let Some(p) = prev_id {
                assert!(c.id > p);
            }
            prev_id = Some(c.id);
        }
        assert_eq!(occ, w.occupancy);
    }

    #[test]
    fn invariants_au_fil_des_ticks() {
        let mut w = World::new(1, small_params()).unwrap();
        check_invariants(&w);
        for _ in 0..300 {
            w.step();
            check_invariants(&w);
        }
        assert_eq!(w.tick(), 300);
        let c = w.counters();
        assert_eq!(
            60 + c.births - c.deaths_starvation - c.deaths_old_age,
            w.creatures().len() as u64
        );
    }

    #[test]
    fn meme_graine_meme_histoire() {
        let mut a = World::new(7, small_params()).unwrap();
        let mut b = World::new(7, small_params()).unwrap();
        for _ in 0..100 {
            a.step();
            b.step();
            assert_eq!(a.state_hash(), b.state_hash());
        }
        let mut c = World::new(8, small_params()).unwrap();
        c.run(100);
        assert_ne!(a.state_hash(), c.state_hash());
    }

    #[test]
    fn plafond_de_population() {
        let mut p = small_params();
        p.creatures.max_population = 80;
        let mut w = World::new(3, p).unwrap();
        for _ in 0..300 {
            w.step();
            assert!(w.creatures().len() <= 80);
        }
    }

    #[test]
    fn sans_nourriture_tout_le_monde_meurt_de_faim() {
        let mut p = small_params();
        p.plants.max_biomass = 1e-6;
        let mut w = World::new(4, p).unwrap();
        w.run(400);
        assert!(w.creatures().is_empty());
        assert_eq!(w.counters().births, 0);
        assert!(w.counters().deaths_starvation > 0);
    }

    #[test]
    fn mort_de_vieillesse() {
        let mut p = small_params();
        p.creatures.lifespan_base = 20.0;
        p.creatures.lifespan_variation = 0.0;
        p.creatures.lifespan_size_effect = 0.0;
        let mut w = World::new(5, p).unwrap();
        w.run(21);
        // Aucun fondateur ne survit au-delà de 20 ticks ; la plupart meurent de vieillesse.
        assert!(w.creatures().iter().all(|c| c.parent.is_some()));
        let c = w.counters();
        assert!(c.deaths_old_age + c.deaths_starvation >= 60);
        assert!(c.deaths_old_age >= 50);
    }

    #[test]
    fn les_enfants_naissent_a_cote_de_leur_parent() {
        let mut w = World::new(6, small_params()).unwrap();
        let before: Vec<(CreatureId, HexIndex)> =
            w.creatures().iter().map(|c| (c.id, c.hex)).collect();
        // Juste après un tick, un enfant est à distance ≤ 1 + vitesse max (le parent
        // s'est déplacé avant de se reproduire) de la position initiale du parent.
        w.step();
        let max_step = 1 + w
            .params
            .creatures
            .speed_max
            .max(w.params.creatures.mountain_move_cost) as u32;
        for c in w.creatures() {
            if let Some(pid) = c.parent {
                let (_, phex) = before.iter().find(|(id, _)| *id == pid).unwrap();
                assert!(w.planet.grid.distance(*phex, c.hex) <= max_step);
                assert_eq!(c.age, 0);
            }
        }
    }
}
