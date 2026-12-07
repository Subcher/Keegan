//! Le monde simulé : planète, climat, végétation, créatures, et la boucle de simulation.
//!
//! # Déroulement d'un tick
//!
//! 1. Si le climat doit être recalculé (mode saisonnier ou dérive), mise à jour des
//!    températures, de la fertilité et de la capacité des plantes.
//! 2. Repousse des plantes sur toute la carte.
//! 3. Chaque créature vivante présente au début du tick agit, **dans l'ordre du
//!    tableau** : vieillir, percevoir (hexagones et créatures repérées malgré leur
//!    camouflage), décider, se déplacer, attaquer éventuellement, brouter, payer son
//!    entretien, mourir (faim ou vieillesse) ou éventuellement se reproduire.
//!    Une créature tuée avant son tour n'agit pas. Les nouveau-nés sont ajoutés en
//!    fin de tableau et n'agissent qu'au tick suivant.
//! 4. Les morts sont retirés en conservant l'ordre des survivants.
//! 5. Recensement des espèces tous les `species.census_interval` ticks.
//!
//! Tout se passe sur un seul thread, avec un seul générateur aléatoire.

use crate::behavior::{
    Action, CellView, CreatureView, DecisionPolicy, Perception, RuleBased, SelfView,
};
use crate::climate::Climate;
use crate::creature::{normalize, Creature, CreatureId, DeathCause, Phenotype};
use crate::genome::{Genome, Trait, GENE_COUNT};
use crate::hash::{StateHash, StateHasher};
use crate::hex::{sorted_disk_offsets, HexIndex, NO_HEX};
use crate::params::{CreatureParams, ParamError, SimParams};
use crate::planet::{Planet, Terrain};
use crate::plants::Vegetation;
use crate::rng::Rng;
use crate::species::SpeciesRegistry;

/// Flux aléatoire de la simulation (distinct de celui de la planète).
const STREAM_SIMULATION: u64 = 100;

/// Compteurs cumulés depuis le début du run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub births: u64,
    pub deaths_starvation: u64,
    pub deaths_old_age: u64,
    pub deaths_predation: u64,
    /// Morts dues à une catastrophe déclenchée.
    pub deaths_catastrophe: u64,
    /// Attaques tentées (proie à portée).
    pub attacks: u64,
}

impl Counters {
    pub fn deaths(&self) -> u64 {
        self.deaths_starvation
            + self.deaths_old_age
            + self.deaths_predation
            + self.deaths_catastrophe
    }
}

/// État complet d'un run.
#[derive(Clone, Debug)]
pub struct World {
    pub(crate) seed: u64,
    pub(crate) params: SimParams,
    pub(crate) planet: Planet,
    pub(crate) climate: Climate,
    pub(crate) plants: Vegetation,
    pub(crate) creatures: Vec<Creature>,
    /// Emplacements des créatures présentes sur chaque hexagone (dérivé de
    /// `creatures` ; reconstruit à la fin de chaque tick dans l'ordre du tableau).
    pub(crate) members: Vec<Vec<u32>>,
    pub(crate) rng: Rng,
    pub(crate) tick: u64,
    pub(crate) next_id: CreatureId,
    pub(crate) counters: Counters,
    pub(crate) species: SpeciesRegistry,
    pub(crate) policy: RuleBased,
    // Tampons de travail, réutilisés d'un tick à l'autre (pas d'état).
    disk_buf: Vec<(HexIndex, u32)>,
    /// Décalages des disques de vision triés par distance, par rayon (cache).
    disk_offsets: Vec<Vec<(i32, i32, u32)>>,
    cell_buf: Vec<CellView>,
    other_buf: Vec<CreatureView>,
    dead_buf: Vec<bool>,
}

impl World {
    /// Crée un monde : génère la planète et place les créatures initiales.
    pub fn new(seed: u64, params: SimParams) -> Result<World, ParamError> {
        params.validate()?;
        let planet = Planet::generate(seed, &params.world);
        let climate = Climate::compute(seed, &planet, &params.world, &params.climate, 0);
        let plants = Vegetation::with_fertility(&climate.fertility, &params.plants);
        let mut rng = Rng::derive(seed, STREAM_SIMULATION);

        // Hexagones de départ : terre assez fertile, à défaut toute la terre.
        let mut spawn: Vec<HexIndex> = (0..planet.len() as HexIndex)
            .filter(|&i| planet.is_passable(i) && climate.fertility[i as usize] >= 0.2)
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
        for id in 0..cp.initial_count as u64 {
            let hex = spawn[rng.below(spawn.len() as u64) as usize];
            let mut genes = [0.5; GENE_COUNT];
            for g in &mut genes {
                *g = (0.5 + cp.initial_gene_spread * rng.normal_approx()).clamp(0.0, 1.0);
            }
            let mut genome = Genome::from_genes(genes);
            let diet = if rng.chance(cp.initial_carnivore_fraction) {
                rng.range_f64(0.8, 1.0)
            } else {
                rng.range_f64(0.0, 0.2)
            };
            genome.set(Trait::Diet, diet);
            // Les fondateurs sont adaptés au climat de leur hexagone de départ.
            genome.set(
                Trait::TemperaturePref,
                normalize(
                    cp.temp_pref_min,
                    cp.temp_pref_max,
                    climate.temperature[hex as usize],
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
                species: 0,
                phenotype,
            });
        }

        let mut world = World {
            seed,
            next_id: cp.initial_count as u64,
            policy: RuleBased::new(params.behavior.clone()),
            members: vec![Vec::new(); planet.len()],
            params,
            planet,
            climate,
            plants,
            creatures,
            rng,
            tick: 0,
            counters: Counters::default(),
            species: SpeciesRegistry::default(),
            disk_buf: Vec::new(),
            disk_offsets: Vec::new(),
            cell_buf: Vec::new(),
            other_buf: Vec::new(),
            dead_buf: Vec::new(),
        };
        world.rebuild_members();
        world.census();
        Ok(world)
    }

    /// Reconstruit un monde à partir de son état (chargement d'une sauvegarde) :
    /// la planète est régénérée depuis la graine, le reste est fourni.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_state(
        seed: u64,
        params: SimParams,
        climate_tick: u64,
        plants: Vegetation,
        creatures: Vec<Creature>,
        rng: Rng,
        tick: u64,
        next_id: CreatureId,
        counters: Counters,
        species: SpeciesRegistry,
    ) -> Result<World, ParamError> {
        params.validate()?;
        let planet = Planet::generate(seed, &params.world);
        // Le climat ne dépend que de la graine, des paramètres et du tick de calcul.
        let climate = Climate::compute(seed, &planet, &params.world, &params.climate, climate_tick);
        if plants.biomass_slice().len() != planet.len() {
            return Err(ParamError(
                "sauvegarde incohérente : taille de carte".into(),
            ));
        }
        for c in &creatures {
            if c.hex as usize >= planet.len() || !planet.is_passable(c.hex) {
                return Err(ParamError("sauvegarde incohérente : position".into()));
            }
        }
        let mut world = World {
            seed,
            policy: RuleBased::new(params.behavior.clone()),
            members: vec![Vec::new(); planet.len()],
            params,
            planet,
            climate,
            plants,
            creatures,
            rng,
            tick,
            next_id,
            counters,
            species,
            disk_buf: Vec::new(),
            disk_offsets: Vec::new(),
            cell_buf: Vec::new(),
            other_buf: Vec::new(),
            dead_buf: Vec::new(),
        };
        world.rebuild_members();
        Ok(world)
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

    pub fn climate(&self) -> &Climate {
        &self.climate
    }

    pub fn plants(&self) -> &Vegetation {
        &self.plants
    }

    pub fn creatures(&self) -> &[Creature] {
        &self.creatures
    }

    pub fn species(&self) -> &SpeciesRegistry {
        &self.species
    }

    /// Nombre de ticks déjà simulés.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// État du générateur aléatoire (sauvegarde).
    pub fn rng_state(&self) -> [u64; 4] {
        self.rng.state()
    }

    pub fn next_id(&self) -> CreatureId {
        self.next_id
    }

    /// Nombre de créatures sur un hexagone.
    pub fn occupancy(&self, i: HexIndex) -> u32 {
        self.members[i as usize].len() as u32
    }

    /// Modifie l'écart global de température (événement déclenché). Le climat est
    /// recalculé immédiatement, y compris en mode fixe.
    pub fn set_global_temperature_offset(&mut self, offset: f64) {
        self.params.climate.global_offset = offset;
        self.recompute_climate(self.tick);
    }

    /// Catastrophe : tue chaque créature avec la probabilité `fraction` et détruit la
    /// même fraction de la biomasse végétale. Déterministe (générateur du monde).
    pub fn catastrophe(&mut self, fraction: f64) {
        let f = fraction.clamp(0.0, 1.0);
        let mut killed = 0u64;
        let rng = &mut self.rng;
        self.creatures.retain(|_| {
            let dies = rng.chance(f);
            if dies {
                killed += 1;
            }
            !dies
        });
        self.counters.deaths_catastrophe += killed;
        let n = self.planet.len() as HexIndex;
        for i in 0..n {
            let b = self.plants.biomass(i);
            self.plants.graze(i, b * f);
        }
        self.rebuild_members();
    }

    fn recompute_climate(&mut self, tick: u64) {
        self.climate = Climate::compute(
            self.seed,
            &self.planet,
            &self.params.world,
            &self.params.climate,
            tick,
        );
        self.plants
            .set_fertility(&self.climate.fertility, &self.params.plants);
    }

    fn rebuild_members(&mut self) {
        for m in &mut self.members {
            m.clear();
        }
        for (slot, c) in self.creatures.iter().enumerate() {
            self.members[c.hex as usize].push(slot as u32);
        }
    }

    fn census(&mut self) {
        self.species
            .census(&mut self.creatures, &self.params.species, self.tick);
    }

    /// Simule `n` ticks.
    pub fn run(&mut self, n: u64) {
        for _ in 0..n {
            self.step();
        }
    }

    /// Simule un tick.
    pub fn step(&mut self) {
        if self.tick > 0 && Climate::due(&self.params.climate, self.tick) {
            self.recompute_climate(self.tick);
        }
        self.plants.grow(&self.params.plants);
        self.act_all();
        let dead = &self.dead_buf;
        let mut k = 0;
        self.creatures.retain(|_| {
            let keep = !dead[k];
            k += 1;
            keep
        });
        self.rebuild_members();
        self.tick += 1;
        if self
            .tick
            .is_multiple_of(self.params.species.census_interval as u64)
        {
            self.census();
        }
    }

    fn act_all(&mut self) {
        let World {
            params,
            planet,
            climate,
            plants,
            creatures,
            members,
            rng,
            tick,
            next_id,
            counters,
            policy,
            disk_buf,
            disk_offsets,
            cell_buf,
            other_buf,
            dead_buf,
            ..
        } = self;
        let cp = &params.creatures;
        let max_perceived = params.behavior.max_perceived as usize;
        let threat_threshold = params.behavior.threat_threshold;
        let grid = &planet.grid;

        let n0 = creatures.len();
        dead_buf.clear();
        dead_buf.resize(n0, false);
        let mut alive = n0;

        for i in 0..n0 {
            if dead_buf[i] {
                continue; // tuée plus tôt dans ce tick
            }
            let mut c = creatures[i].clone();
            let ph = c.phenotype;
            c.age += 1;
            let room = (ph.energy_capacity - c.energy).max(0.0);

            // Perception : hexagones de terre dans le rayon de vision, par distance.
            // Ordre : distance croissante, puis ordre fixe de `HexGrid::disk`.
            let radius = ph.vision_radius as usize;
            while disk_offsets.len() <= radius {
                disk_offsets.push(sorted_disk_offsets(disk_offsets.len() as u32));
            }
            grid.disk_sorted(c.hex, ph.vision_radius, &disk_offsets[radius], disk_buf);
            cell_buf.clear();
            other_buf.clear();
            for &(h, d) in disk_buf.iter() {
                if !planet.is_passable(h) {
                    continue;
                }
                let here = &members[h as usize];
                let mut occupants = here.len() as u32;
                if h == c.hex {
                    occupants -= 1;
                }
                cell_buf.push(CellView {
                    hex: h,
                    distance: d,
                    biomass: plants.biomass(h),
                    occupants,
                });
                for &slot in here {
                    if other_buf.len() >= max_perceived {
                        break;
                    }
                    let s = slot as usize;
                    if s == i {
                        continue;
                    }
                    let o = &creatures[s];
                    if !rng.chance(o.phenotype.detection_chance(cp)) {
                        continue; // non repérée (camouflage)
                    }
                    let kin = c.genome.distance(&o.genome) < cp.kin_distance;
                    let their_success = o.phenotype.hunt_success(&ph, cp);
                    let threat =
                        !kin && o.phenotype.is_carnivorous() && their_success >= threat_threshold;
                    let gain =
                        (o.phenotype.carcass_value(o.energy, cp) * ph.meat_efficiency).min(room);
                    other_buf.push(CreatureView {
                        slot,
                        hex: h,
                        distance: d,
                        kin,
                        threat,
                        hunt_success: ph.hunt_success(&o.phenotype, cp),
                        gain,
                    });
                }
            }
            let perception = Perception {
                here: c.hex,
                me: SelfView {
                    energy: c.energy,
                    energy_capacity: ph.energy_capacity,
                    plant_efficiency: ph.plant_efficiency,
                    prudence: 1.0 - ph.aggression,
                    attack_cost: ph.attack_cost(cp),
                },
                cells: cell_buf,
                others: other_buf,
            };
            let action = policy.decide(&perception, rng);

            // Points de mouvement de ce tick.
            let max_points = ph.speed.max(cp.mountain_move_cost);
            c.move_points = (c.move_points + ph.speed).min(max_points);

            match action {
                Action::Stay => {}
                Action::MoveToward(target) => {
                    walk(&mut c, i, planet, members, cp, |from| {
                        step_toward(planet, from, target)
                    });
                }
                Action::Flee(threat) => {
                    walk(&mut c, i, planet, members, cp, |from| {
                        step_away(planet, from, threat)
                    });
                }
                Action::Hunt(t) => {
                    let t = t as usize;
                    if t < creatures.len() && t != i && !dead_buf[t] {
                        let target = creatures[t].hex;
                        walk(&mut c, i, planet, members, cp, |from| {
                            step_toward(planet, from, target)
                        });
                        let prey = &creatures[t];
                        let (prey_hex, prey_ph, prey_energy) =
                            (prey.hex, prey.phenotype, prey.energy);
                        if grid.distance(c.hex, prey_hex) <= cp.attack_range {
                            counters.attacks += 1;
                            c.energy -= ph.attack_cost(cp);
                            if rng.chance(ph.hunt_success(&prey_ph, cp)) {
                                dead_buf[t] = true;
                                remove_member(members, prey_hex, t);
                                alive -= 1;
                                counters.deaths_predation += 1;
                                let room = (ph.energy_capacity - c.energy).max(0.0);
                                let gain =
                                    prey_ph.carcass_value(prey_energy, cp) * ph.meat_efficiency;
                                c.energy += gain.min(room);
                            }
                        }
                    }
                }
            }

            // Broutage : jamais plus que ce que la réserve peut accueillir.
            if ph.plant_efficiency > 0.0 {
                let room = (ph.energy_capacity - c.energy).max(0.0);
                let want = ph.bite(cp).min(room / ph.plant_efficiency);
                c.energy += plants.graze(c.hex, want) * ph.plant_efficiency;
            }

            // Entretien.
            c.energy -= ph.upkeep(climate.temperature[c.hex as usize], cp);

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
                    DeathCause::Predation => counters.deaths_predation += 1,
                }
                dead_buf[i] = true;
                remove_member(members, c.hex, i);
                alive -= 1;
                creatures[i] = c;
                continue;
            }

            // Reproduction asexuée.
            if alive < cp.max_population as usize && c.energy >= ph.repro_threshold(cp) {
                let transfer = ph.repro_transfer();
                c.energy -= transfer * (1.0 + cp.birth_overhead);
                let genome = c.genome.mutated(rng, &cp.mutation_rates());
                let child_ph = Phenotype::express(&genome, cp);
                let hex = random_land_neighbor(planet, c.hex, rng).unwrap_or(c.hex);
                let max_age = child_ph.draw_max_age(cp, rng);
                let slot = creatures.len() as u32;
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
                    species: c.species,
                    phenotype: child_ph,
                });
                dead_buf.push(false);
                members[hex as usize].push(slot);
                *next_id += 1;
                alive += 1;
                counters.births += 1;
            }
            creatures[i] = c;
        }
    }
}

/// Retire l'emplacement `slot` de la liste de l'hexagone `hex`.
fn remove_member(members: &mut [Vec<u32>], hex: HexIndex, slot: usize) {
    let list = &mut members[hex as usize];
    if let Some(pos) = list.iter().position(|&s| s as usize == slot) {
        list.remove(pos);
    }
}

/// Déplace la créature pas à pas tant que `next` propose un hexagone et que les
/// points de mouvement suffisent.
fn walk(
    c: &mut Creature,
    slot: usize,
    planet: &Planet,
    members: &mut [Vec<u32>],
    cp: &CreatureParams,
    mut next: impl FnMut(HexIndex) -> Option<HexIndex>,
) {
    // Garde-fou : jamais plus de pas que de points possibles.
    for _ in 0..16 {
        let Some(to) = next(c.hex) else {
            return;
        };
        let factor = terrain_factor(planet.terrain[to as usize], cp);
        if c.move_points < factor {
            return;
        }
        c.move_points -= factor;
        c.energy -= c.phenotype.move_cost(factor, cp);
        remove_member(members, c.hex, slot);
        members[to as usize].push(slot as u32);
        c.hex = to;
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

/// Voisin de terre qui éloigne le plus de `threat`, ou `None` si aucun n'éloigne.
fn step_away(planet: &Planet, from: HexIndex, threat: HexIndex) -> Option<HexIndex> {
    let grid = &planet.grid;
    let mut best = None;
    let mut best_d = grid.distance(from, threat);
    for &n in grid.neighbors(from) {
        if n != NO_HEX && planet.is_passable(n) {
            let d = grid.distance(n, threat);
            if d > best_d {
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
        let c = &self.counters;
        for v in [
            c.births,
            c.deaths_starvation,
            c.deaths_old_age,
            c.deaths_predation,
            c.deaths_catastrophe,
            c.attacks,
        ] {
            h.write_u64(v);
        }
        self.planet.hash_state(h);
        self.climate.hash_state(h);
        self.plants.hash_state(h);
        h.write_u64(self.creatures.len() as u64);
        for c in &self.creatures {
            c.hash_state(h);
        }
        self.species.hash_state(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{ClimateMode, WorldParams};

    pub(crate) fn small_params() -> SimParams {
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

    fn check_invariants(w: &World) {
        let mut prev_id = None;
        for (slot, c) in w.creatures.iter().enumerate() {
            assert!(w.planet.is_passable(c.hex), "créature dans l'océan");
            assert!(c.energy > 0.0);
            assert!(c.energy <= c.phenotype.energy_capacity + 1e-9);
            assert!(c.age < c.max_age);
            assert_eq!(
                c.phenotype,
                Phenotype::express(&c.genome, &w.params.creatures)
            );
            assert!(w.members[c.hex as usize].contains(&(slot as u32)));
            if let Some(p) = prev_id {
                assert!(c.id > p, "les identifiants restent croissants");
            }
            prev_id = Some(c.id);
            assert!(w.species.get(c.species).is_some(), "espèce inconnue");
        }
        let total: usize = w.members.iter().map(|m| m.len()).sum();
        assert_eq!(total, w.creatures.len());
    }

    #[test]
    fn invariants_au_fil_des_ticks() {
        let mut w = World::new(1, small_params()).unwrap();
        check_invariants(&w);
        for _ in 0..400 {
            w.step();
            check_invariants(&w);
        }
        assert_eq!(w.tick(), 400);
        let c = w.counters();
        assert_eq!(80 + c.births - c.deaths(), w.creatures().len() as u64);
    }

    #[test]
    fn meme_graine_meme_histoire() {
        let mut a = World::new(7, small_params()).unwrap();
        let mut b = World::new(7, small_params()).unwrap();
        for _ in 0..150 {
            a.step();
            b.step();
            assert_eq!(a.state_hash(), b.state_hash());
        }
        let mut c = World::new(8, small_params()).unwrap();
        c.run(150);
        assert_ne!(a.state_hash(), c.state_hash());
    }

    #[test]
    fn la_predation_existe() {
        let mut w = World::new(2, small_params()).unwrap();
        w.run(600);
        let c = w.counters();
        assert!(c.attacks > 0);
        assert!(c.deaths_predation > 0);
        assert!(c.deaths_predation <= c.attacks);
    }

    #[test]
    fn plafond_de_population() {
        let mut p = small_params();
        p.creatures.max_population = 90;
        let mut w = World::new(3, p).unwrap();
        for _ in 0..300 {
            w.step();
            assert!(w.creatures().len() <= 90);
        }
    }

    #[test]
    fn sans_nourriture_tout_le_monde_meurt() {
        let mut p = small_params();
        p.plants.max_biomass = 1e-6;
        let mut w = World::new(4, p).unwrap();
        w.run(500);
        assert!(w.creatures().is_empty());
    }

    #[test]
    fn mort_de_vieillesse() {
        let mut p = small_params();
        p.creatures.lifespan_base = 20.0;
        p.creatures.lifespan_variation = 0.0;
        p.creatures.lifespan_size_effect = 0.0;
        // Sans carnivores : aucun fondateur n'est mangé avant sa mort naturelle.
        p.creatures.initial_carnivore_fraction = 0.0;
        let mut w = World::new(5, p).unwrap();
        w.run(21);
        assert!(w.creatures().iter().all(|c| c.parent.is_some()));
        assert!(w.counters().deaths_old_age >= 40);
    }

    #[test]
    fn climat_saisonnier_recalcule() {
        let mut p = small_params();
        p.climate.mode = ClimateMode::Seasonal;
        p.climate.seasonal_period = 200;
        let mut w = World::new(6, p).unwrap();
        let t0 = w.climate().mean_land_temperature(w.planet());
        let north = w.planet.grid.index(5, 1) as usize;
        let n0 = w.climate().temperature[north];
        w.run(100);
        // Recalcul au début des ticks 25, 50, 75 (le tick 100 n'a pas encore commencé).
        assert_eq!(w.climate().computed_at, 75);
        assert!(w.climate().temperature[north] < n0 - 5.0, "hiver au nord");
        let _ = t0;
    }

    #[test]
    fn evenements() {
        let mut p = small_params();
        p.climate.mode = ClimateMode::Fixed;
        let mut w = World::new(9, p).unwrap();
        w.run(50);
        let t = w.climate().mean_land_temperature(w.planet());
        w.set_global_temperature_offset(-10.0);
        let t2 = w.climate().mean_land_temperature(w.planet());
        assert!((t - t2 - 10.0).abs() < 1e-9);
        let n = w.creatures().len();
        w.catastrophe(0.5);
        assert!(w.creatures().len() < n);
        check_invariants(&w);
        w.run(10);
        check_invariants(&w);
    }

    #[test]
    fn les_enfants_naissent_pres_de_leur_parent() {
        let mut w = World::new(6, small_params()).unwrap();
        let before: Vec<(CreatureId, HexIndex)> =
            w.creatures().iter().map(|c| (c.id, c.hex)).collect();
        w.step();
        let cp = &w.params.creatures;
        let max_step = 1 + cp.speed_max.max(cp.mountain_move_cost) as u32;
        for c in w.creatures() {
            if let Some(pid) = c.parent {
                let (_, phex) = before.iter().find(|(id, _)| *id == pid).unwrap();
                assert!(w.planet.grid.distance(*phex, c.hex) <= max_step);
                assert_eq!(c.age, 0);
            }
        }
    }
}
