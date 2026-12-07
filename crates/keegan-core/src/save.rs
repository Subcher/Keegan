//! Sauvegarde et rechargement complets de l'état d'un run.
//!
//! Reprendre un run rechargé donne exactement la même suite que ne pas l'avoir
//! interrompu (test `tests/save_load.rs`). La planète et le climat ne sont pas
//! stockés : ils sont régénérés à l'identique depuis la graine, les paramètres et
//! le tick du dernier calcul du climat. Format décrit dans `docs/FORMATS.md`.

use crate::codec::{DecodeError, Reader, Writer};
use crate::creature::{Creature, Phenotype};
use crate::genome::{pack_bases, unpack_bases, Genome, GENE_COUNT};
use crate::params::SimParams;
use crate::plants::Vegetation;
use crate::rng::Rng;
use crate::species::{Candidate, SpeciesEvent, SpeciesInfo, SpeciesRegistry};
use crate::world::{Counters, World};

/// Signature d'un fichier de sauvegarde.
pub const SAVE_MAGIC: &[u8; 8] = b"KGNSAVE\0";
/// Version du format de sauvegarde.
/// Version 2 : génome sous forme d'ADN (la version 1, génome à 8 valeurs, n'est
/// plus lue).
pub const SAVE_VERSION: u32 = 2;

const MAX_ITEMS: usize = 50_000_000;

/// Encode les paramètres en JSON (relecture exacte des flottants).
pub fn params_to_json(p: &SimParams) -> String {
    serde_json::to_string(p).expect("les paramètres sont toujours sérialisables")
}

/// Décode des paramètres JSON.
pub fn params_from_json(s: &str) -> Result<SimParams, DecodeError> {
    serde_json::from_str(s).map_err(|e| DecodeError(format!("paramètres : {e}")))
}

fn write_genes(w: &mut Writer, g: &[f64; GENE_COUNT]) {
    for &x in g {
        w.f64(x);
    }
}

fn read_genes(r: &mut Reader) -> Result<[f64; GENE_COUNT], DecodeError> {
    let mut g = [0.0; GENE_COUNT];
    for x in &mut g {
        *x = r.f64()?;
    }
    Ok(g)
}

/// Écrit le registre des espèces (arbre, candidats, événements).
pub fn write_species(w: &mut Writer, reg: &SpeciesRegistry) {
    w.u32(reg.species.len() as u32);
    for s in &reg.species {
        w.u32(s.id);
        w.opt_u32(s.parent);
        w.u64(s.born_tick);
        w.opt_u64(s.extinct_tick);
        write_genes(w, &s.centroid);
        w.u32(s.population);
        w.u32(s.peak_population);
    }
    w.u32(reg.candidates.len() as u32);
    for c in &reg.candidates {
        w.u32(c.parent);
        w.u32(c.streak);
        write_genes(w, &c.centroid);
    }
    w.u32(reg.events.len() as u32);
    for e in &reg.events {
        match *e {
            SpeciesEvent::Founded { tick, species } => {
                w.u8(0);
                w.u64(tick);
                w.u32(species);
                w.u32(u32::MAX);
            }
            SpeciesEvent::Split {
                tick,
                species,
                parent,
            } => {
                w.u8(1);
                w.u64(tick);
                w.u32(species);
                w.u32(parent);
            }
            SpeciesEvent::Extinct { tick, species } => {
                w.u8(2);
                w.u64(tick);
                w.u32(species);
                w.u32(u32::MAX);
            }
        }
    }
}

/// Lit un registre des espèces.
pub fn read_species(r: &mut Reader) -> Result<SpeciesRegistry, DecodeError> {
    let n = r.len(MAX_ITEMS)?;
    let mut species = Vec::with_capacity(n);
    for k in 0..n {
        let id = r.u32()?;
        if id as usize != k {
            return Err(DecodeError("identifiants d'espèces non consécutifs".into()));
        }
        species.push(SpeciesInfo {
            id,
            parent: r.opt_u32()?,
            born_tick: r.u64()?,
            extinct_tick: r.opt_u64()?,
            centroid: read_genes(r)?,
            population: r.u32()?,
            peak_population: r.u32()?,
        });
    }
    let n = r.len(MAX_ITEMS)?;
    let mut candidates = Vec::with_capacity(n);
    for _ in 0..n {
        candidates.push(Candidate {
            parent: r.u32()?,
            streak: r.u32()?,
            centroid: read_genes(r)?,
        });
    }
    let n = r.len(MAX_ITEMS)?;
    let mut events = Vec::with_capacity(n);
    for _ in 0..n {
        let kind = r.u8()?;
        let tick = r.u64()?;
        let sp = r.u32()?;
        let parent = r.u32()?;
        events.push(match kind {
            0 => SpeciesEvent::Founded { tick, species: sp },
            1 => SpeciesEvent::Split {
                tick,
                species: sp,
                parent,
            },
            2 => SpeciesEvent::Extinct { tick, species: sp },
            k => return Err(DecodeError(format!("événement inconnu : {k}"))),
        });
    }
    Ok(SpeciesRegistry::from_parts(species, candidates, events))
}

impl World {
    /// Sauvegarde complète de l'état, au format binaire.
    pub fn save(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes(SAVE_MAGIC);
        w.u32(SAVE_VERSION);
        w.u64(self.seed);
        w.u64(self.tick);
        w.u64(self.next_id);
        for s in self.rng.state() {
            w.u64(s);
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
            w.u64(v);
        }
        w.u64(self.climate.computed_at);
        w.str(&params_to_json(&self.params));

        let biomass = self.plants.biomass_slice();
        let capacity = self.plants.capacity_slice();
        w.u32(biomass.len() as u32);
        for &b in biomass {
            w.f64(b);
        }
        for &k in capacity {
            w.f64(k);
        }

        w.u32(GENE_COUNT as u32);
        w.u32(self.creatures.len() as u32);
        for c in &self.creatures {
            w.u64(c.id);
            w.opt_u64(c.parent);
            w.u64(c.birth_tick);
            w.u32(c.hex);
            w.f64(c.energy);
            w.u32(c.age);
            w.u32(c.max_age);
            w.f64(c.move_points);
            let dna = c.genome.dna();
            w.u32(dna.len() as u32);
            w.bytes(&pack_bases(dna));
            w.u32(c.species);
        }
        write_species(&mut w, &self.species);
        w.buf
    }

    /// Recharge un état sauvegardé par [`World::save`].
    pub fn load(data: &[u8]) -> Result<World, DecodeError> {
        let mut r = Reader::new(data);
        r.expect(SAVE_MAGIC)?;
        let version = r.u32()?;
        if version != SAVE_VERSION {
            return Err(DecodeError(format!(
                "version de sauvegarde {version} non prise en charge (attendu {SAVE_VERSION})"
            )));
        }
        let seed = r.u64()?;
        let tick = r.u64()?;
        let next_id = r.u64()?;
        let rng_state = [r.u64()?, r.u64()?, r.u64()?, r.u64()?];
        let rng = Rng::from_state(rng_state)
            .ok_or_else(|| DecodeError("état du générateur nul".into()))?;
        let counters = Counters {
            births: r.u64()?,
            deaths_starvation: r.u64()?,
            deaths_old_age: r.u64()?,
            deaths_predation: r.u64()?,
            deaths_catastrophe: r.u64()?,
            attacks: r.u64()?,
        };
        let climate_tick = r.u64()?;
        let params = params_from_json(&r.str()?)?;

        let n = r.len(MAX_ITEMS)?;
        let mut biomass = Vec::with_capacity(n);
        for _ in 0..n {
            biomass.push(r.f64()?);
        }
        let mut capacity = Vec::with_capacity(n);
        for _ in 0..n {
            capacity.push(r.f64()?);
        }
        let plants = Vegetation::from_parts(biomass, capacity);

        let genes = r.u32()? as usize;
        if genes != GENE_COUNT {
            return Err(DecodeError(format!(
                "génome à {genes} gènes, attendu {GENE_COUNT}"
            )));
        }
        let n = r.len(MAX_ITEMS)?;
        let mut creatures = Vec::with_capacity(n);
        for _ in 0..n {
            let id = r.u64()?;
            let parent = r.opt_u64()?;
            let birth_tick = r.u64()?;
            let hex = r.u32()?;
            let energy = r.f64()?;
            let age = r.u32()?;
            let max_age = r.u32()?;
            let move_points = r.f64()?;
            let n_bases = r.len(MAX_ITEMS)?;
            let packed = r.take(n_bases.div_ceil(4))?;
            let genome = Genome::from_dna(unpack_bases(packed, n_bases));
            let species = r.u32()?;
            creatures.push(Creature {
                id,
                parent,
                birth_tick,
                hex,
                energy,
                age,
                max_age,
                move_points,
                phenotype: Phenotype::express(&genome, &params.creatures),
                genome,
                species,
            });
        }
        let species = read_species(&mut r)?;
        if !r.is_empty() {
            return Err(DecodeError("données en trop à la fin du fichier".into()));
        }
        for c in &creatures {
            if species.get(c.species).is_none() {
                return Err(DecodeError("espèce inconnue dans la sauvegarde".into()));
            }
        }
        World::from_state(
            seed,
            params,
            climate_tick,
            plants,
            creatures,
            rng,
            tick,
            next_id,
            counters,
            species,
        )
        .map_err(|e| DecodeError(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::StateHash;
    use crate::params::{CreatureParams, WorldParams};

    fn params() -> SimParams {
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

    #[test]
    fn sauvegarde_stable() {
        let mut w = World::new(3, params()).unwrap();
        w.run(250);
        let bytes = w.save();
        let w2 = World::load(&bytes).unwrap();
        assert_eq!(w.state_hash(), w2.state_hash());
        assert_eq!(bytes, w2.save());
    }

    #[test]
    fn fichiers_invalides_refuses() {
        let w = World::new(3, params()).unwrap();
        let bytes = w.save();
        assert!(World::load(&bytes[..bytes.len() - 1]).is_err());
        assert!(World::load(b"pas une sauvegarde").is_err());
        let mut bad = bytes.clone();
        bad[8] = 99; // version
        assert!(World::load(&bad).is_err());
        let mut extra = bytes;
        extra.push(0);
        assert!(World::load(&extra).is_err());
    }

    #[test]
    fn parametres_json_exacts() {
        let mut p = params();
        p.climate.global_offset = 0.1 + 0.2;
        p.creatures.hunt_base = 1.0 / 3.0;
        let back = params_from_json(&params_to_json(&p)).unwrap();
        assert_eq!(back, p);
        assert_eq!(
            back.climate.global_offset.to_bits(),
            p.climate.global_offset.to_bits()
        );
    }
}
