//! Instantanés binaires compacts envoyés à l'interface (pas de JSON).
//!
//! Deux messages, en petit-boutiste :
//!
//! **Planète** (une fois par monde) :
//! ```text
//! "KGP1"  generation u32  width u32  height u32  wrap u8  max_biomass f32
//! par hexagone : terrain u8 (0 océan, 1 plaine, 2 montagne), biome u8,
//!                altitude i16 (× 1/32767, dans [-1, 1])
//! ```
//!
//! **Image** (environ 30 fois par seconde) :
//! ```text
//! "KGF1"  generation u32  tick u64
//! population u32  herbivores u32  omnivores u32  carnivores u32  species_alive u32
//! biomass f32  biomass_capacity f32  mean_temperature f32  season f32  global_offset f32
//! births u64  deaths_starvation u64  deaths_old_age u64  deaths_predation u64
//! deaths_catastrophe u64  attacks u64
//! n_hex u32, biomasse u8 × n (fraction de max_biomass × 255),
//!            température i8 × n (°C, bornée à [-128, 127])
//! n_species u32, par espèce vivante : id u32, parent u32 (u32::MAX si aucun),
//!            count u32, gènes moyens 8 × u8 (× 1/255)
//! n_creatures u32, par créature : hex u32, species u32, id u32 (32 bits bas),
//!            gènes 8 × u8 (× 1/255), énergie u8 (fraction de la réserve × 255)
//! ```
//! Le décodage côté interface est dans `app/src/backend/snapshot.ts`.

use keegan_core::genome::GENE_COUNT;
use keegan_core::planet::{Planet, Terrain};
use keegan_core::stats::diet_class;
use keegan_core::World;

pub const PLANET_MAGIC: &[u8; 4] = b"KGP1";
pub const FRAME_MAGIC: &[u8; 4] = b"KGF1";

/// Taille en octets d'une créature dans une image.
pub const CREATURE_BYTES: usize = 12 + GENE_COUNT + 1;

struct Buf(Vec<u8>);

impl Buf {
    fn b(&mut self, x: &[u8]) {
        self.0.extend_from_slice(x);
    }
    fn u8(&mut self, x: u8) {
        self.0.push(x);
    }
    fn u32(&mut self, x: u32) {
        self.b(&x.to_le_bytes());
    }
    fn u64(&mut self, x: u64) {
        self.b(&x.to_le_bytes());
    }
    fn f32(&mut self, x: f32) {
        self.b(&x.to_le_bytes());
    }
}

#[inline]
fn unit_u8(x: f64) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Encode la planète (partie statique).
pub fn encode_planet(world: &World, generation: u32) -> Vec<u8> {
    encode_planet_parts(
        world.planet(),
        world.params().plants.max_biomass,
        generation,
    )
}

/// Encode une planète à partir de ses parties.
pub fn encode_planet_parts(planet: &Planet, max_biomass: f64, generation: u32) -> Vec<u8> {
    let n = planet.len();
    let mut b = Buf(Vec::with_capacity(24 + n * 4));
    b.b(PLANET_MAGIC);
    b.u32(generation);
    b.u32(planet.grid.width());
    b.u32(planet.grid.height());
    b.u8(planet.grid.wrap_x() as u8);
    b.f32(max_biomass as f32);
    for i in 0..n {
        b.u8(match planet.terrain[i] {
            Terrain::Ocean => 0,
            Terrain::Plain => 1,
            Terrain::Mountain => 2,
        });
        b.u8(planet.biome[i] as u8);
        let a = (planet.altitude[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
        b.b(&a.to_le_bytes());
    }
    b.0
}

/// Encode une image (état dynamique).
pub fn encode_frame(world: &World, generation: u32) -> Vec<u8> {
    let creatures = world.creatures();
    let planet = world.planet();
    let n = planet.len();
    let reg = world.species();
    let mut b = Buf(Vec::with_capacity(
        128 + n * 2 + creatures.len() * CREATURE_BYTES + reg.all().len() * 20,
    ));
    b.b(FRAME_MAGIC);
    b.u32(generation);
    b.u64(world.tick());

    let mut classes = [0u32; 3];
    let mut count = vec![0u32; reg.all().len()];
    let mut sums = vec![[0.0f64; GENE_COUNT]; reg.all().len()];
    for c in creatures {
        classes[diet_class(c.phenotype.diet)] += 1;
        let s = c.species as usize;
        count[s] += 1;
        for (acc, g) in sums[s].iter_mut().zip(c.genome.genes()) {
            *acc += g;
        }
    }
    let alive: Vec<usize> = (0..count.len()).filter(|&s| count[s] > 0).collect();
    b.u32(creatures.len() as u32);
    for v in classes {
        b.u32(v);
    }
    b.u32(alive.len() as u32);
    let climate = world.climate();
    b.f32(world.plants().total() as f32);
    b.f32(world.plants().total_capacity() as f32);
    b.f32(climate.mean_land_temperature(planet) as f32);
    b.f32(climate.season as f32);
    b.f32(climate.global_offset as f32);
    let c = world.counters();
    for v in [
        c.births,
        c.deaths_starvation,
        c.deaths_old_age,
        c.deaths_predation,
        c.deaths_catastrophe,
        c.attacks,
    ] {
        b.u64(v);
    }

    b.u32(n as u32);
    let max = world.params().plants.max_biomass.max(1e-12);
    for i in 0..n as u32 {
        b.u8(unit_u8(world.plants().biomass(i) / max));
    }
    for t in &climate.temperature {
        b.u8(t.round().clamp(-128.0, 127.0) as i8 as u8);
    }

    b.u32(alive.len() as u32);
    for &s in &alive {
        let info = &reg.all()[s];
        b.u32(s as u32);
        b.u32(info.parent.unwrap_or(u32::MAX));
        b.u32(count[s]);
        for &sum in &sums[s] {
            b.u8(unit_u8(sum / count[s] as f64));
        }
    }

    b.u32(creatures.len() as u32);
    for c in creatures {
        b.u32(c.hex);
        b.u32(c.species);
        b.u32(c.id as u32);
        for &g in c.genome.genes() {
            b.u8(unit_u8(g));
        }
        b.u8(unit_u8(c.energy / c.phenotype.energy_capacity));
    }
    b.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use keegan_core::params::{CreatureParams, SimParams, WorldParams};

    fn world() -> World {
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
        let mut w = World::new(1, p).unwrap();
        w.run(30);
        w
    }

    #[test]
    fn tailles_attendues() {
        let w = world();
        let planet = encode_planet(&w, 7);
        assert_eq!(&planet[..4], PLANET_MAGIC);
        assert_eq!(planet.len(), 4 + 4 + 4 + 4 + 1 + 4 + 32 * 20 * 4);
        let frame = encode_frame(&w, 7);
        assert_eq!(&frame[..4], FRAME_MAGIC);
        let n_species = w.species().alive_count();
        let header = 4 + 4 + 8 + 5 * 4 + 5 * 4 + 6 * 8;
        let expected = header
            + 4
            + 2 * 32 * 20
            + 4
            + n_species * (12 + GENE_COUNT)
            + 4
            + w.creatures().len() * CREATURE_BYTES;
        assert_eq!(frame.len(), expected);
        // Population en tête de l'image.
        let pop = u32::from_le_bytes(frame[16..20].try_into().unwrap());
        assert_eq!(pop as usize, w.creatures().len());
    }
}
