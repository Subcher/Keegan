//! Enregistrement de l'histoire d'un run, pour l'analyse après coup.
//!
//! Tous les `interval` ticks, le [`Recorder`] produit un **échantillon** : effectifs
//! globaux et par régime, biomasse, climat, compteurs cumulés, effectif et génome
//! moyen de chaque espèce vivante, histogramme de chaque gène. Tous les
//! `map_every` échantillons, il ajoute une **carte** (densité et biomasse par
//! hexagone). L'arbre des espèces et les événements sont écrits à chaque point de
//! sauvegarde (le dernier fait foi).
//!
//! Le fichier est une suite d'enregistrements préfixés par leur longueur : on peut
//! y ajouter des données au fil du run, et un enregistrement tronqué (arrêt brutal)
//! est simplement ignoré à la lecture. Format détaillé dans `docs/FORMATS.md`.
//! L'enregistrement n'influence jamais la simulation.

use crate::codec::{DecodeError, Reader, Writer};
use crate::genome::GENE_COUNT;
use crate::params::SimParams;
use crate::save::{params_from_json, params_to_json, read_species, write_species};
use crate::species::SpeciesRegistry;
use crate::stats::diet_class;
use crate::world::{Counters, World};

/// Signature d'un fichier d'historique.
pub const HISTORY_MAGIC: &[u8; 8] = b"KGNHIST\0";
/// Version du format d'historique.
pub const HISTORY_VERSION: u32 = 1;

const TAG_SAMPLE: u8 = 1;
const TAG_MAP: u8 = 2;
const TAG_SPECIES: u8 = 3;

/// Réglages de l'enregistreur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordSettings {
    /// Intervalle entre deux échantillons, en ticks. Défaut : 100.
    pub interval: u32,
    /// Une carte tous les `map_every` échantillons (0 = jamais). Défaut : 10.
    pub map_every: u32,
    /// Nombre de classes des histogrammes de gènes. Défaut : 20.
    pub bins: u32,
}

impl Default for RecordSettings {
    fn default() -> Self {
        RecordSettings {
            interval: 100,
            map_every: 10,
            bins: 20,
        }
    }
}

/// Effectif et génome moyen d'une espèce dans un échantillon.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeciesSample {
    pub species: u32,
    pub count: u32,
    pub mean_genes: [f32; GENE_COUNT],
}

/// Un échantillon de l'histoire.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub tick: u64,
    pub population: u32,
    pub herbivores: u32,
    pub omnivores: u32,
    pub carnivores: u32,
    /// Biomasse végétale totale et capacité totale, en E.
    pub biomass: f32,
    pub biomass_capacity: f32,
    /// Température moyenne des terres (°C), facteur saisonnier, écart global (°C).
    pub mean_temperature: f32,
    pub season: f32,
    pub global_offset: f32,
    pub counters: Counters,
    /// Espèces vivantes, par identifiant croissant.
    pub species: Vec<SpeciesSample>,
    /// Histogramme de chaque gène (valeurs normalisées dans `[0, 1]`), `bins` classes.
    pub histograms: Vec<Vec<u32>>,
}

/// Carte instantanée : densité (créatures par hexagone) et biomasse (en fraction
/// de `max_biomass`, quantifiée sur 16 bits).
#[derive(Clone, Debug, PartialEq)]
pub struct MapFrame {
    pub tick: u64,
    pub density: Vec<u16>,
    pub biomass: Vec<u16>,
}

/// Histoire complète relue depuis un fichier.
#[derive(Clone, Debug)]
pub struct History {
    pub seed: u64,
    pub params: SimParams,
    pub settings: RecordSettings,
    pub samples: Vec<Sample>,
    pub maps: Vec<MapFrame>,
    /// Dernier arbre des espèces enregistré.
    pub species: SpeciesRegistry,
}

/// Enregistreur : produit les octets à ajouter au fichier d'historique.
#[derive(Clone, Debug)]
pub struct Recorder {
    pub settings: RecordSettings,
}

fn record(w: &mut Writer, tag: u8, payload: Writer) {
    w.u8(tag);
    w.u32(payload.buf.len() as u32);
    w.bytes(&payload.buf);
}

impl Recorder {
    pub fn new(settings: RecordSettings) -> Self {
        Recorder { settings }
    }

    /// En-tête du fichier (à écrire une seule fois, au début).
    pub fn header(&self, world: &World) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes(HISTORY_MAGIC);
        w.u32(HISTORY_VERSION);
        w.u64(world.seed());
        w.str(&params_to_json(world.params()));
        w.u32(self.settings.interval);
        w.u32(self.settings.map_every);
        w.u32(self.settings.bins);
        w.u32(GENE_COUNT as u32);
        w.buf
    }

    /// Vrai si un échantillon est attendu au tick courant du monde.
    pub fn due(&self, world: &World) -> bool {
        world
            .tick()
            .is_multiple_of(self.settings.interval.max(1) as u64)
    }

    /// Échantillon (et éventuellement carte) du tick courant, encodé.
    pub fn sample(&self, world: &World) -> Vec<u8> {
        let mut out = Writer::new();
        let s = take_sample(world, self.settings.bins.max(1) as usize);
        let mut p = Writer::new();
        write_sample(&mut p, &s);
        record(&mut out, TAG_SAMPLE, p);
        // Cadence des cartes calculée sur le tick : identique après une reprise.
        let every = self.settings.map_every as u64;
        let index = world.tick() / self.settings.interval.max(1) as u64;
        if every > 0 && index.is_multiple_of(every) {
            let mut p = Writer::new();
            write_map(&mut p, &take_map(world));
            record(&mut out, TAG_MAP, p);
        }
        out.buf
    }

    /// Arbre des espèces et événements, encodés (à écrire à chaque sauvegarde).
    pub fn species_snapshot(&self, world: &World) -> Vec<u8> {
        let mut out = Writer::new();
        let mut p = Writer::new();
        p.u64(world.tick());
        write_species(&mut p, world.species());
        record(&mut out, TAG_SPECIES, p);
        out.buf
    }
}

/// Mesure un échantillon.
pub fn take_sample(world: &World, bins: usize) -> Sample {
    let creatures = world.creatures();
    let mut classes = [0u32; 3];
    let mut histograms = vec![vec![0u32; bins]; GENE_COUNT];
    let reg = world.species();
    let n_species = reg.all().len();
    let mut count = vec![0u32; n_species];
    let mut sums = vec![[0.0f64; GENE_COUNT]; n_species];
    for c in creatures {
        classes[diet_class(c.phenotype.diet)] += 1;
        let s = c.species as usize;
        count[s] += 1;
        for (k, &g) in c.genome.genes().iter().enumerate() {
            sums[s][k] += g;
            let b = ((g * bins as f64) as usize).min(bins - 1);
            histograms[k][b] += 1;
        }
    }
    let species = (0..n_species)
        .filter(|&s| count[s] > 0)
        .map(|s| {
            let mut mean_genes = [0.0f32; GENE_COUNT];
            for k in 0..GENE_COUNT {
                mean_genes[k] = (sums[s][k] / count[s] as f64) as f32;
            }
            SpeciesSample {
                species: s as u32,
                count: count[s],
                mean_genes,
            }
        })
        .collect();
    let climate = world.climate();
    Sample {
        tick: world.tick(),
        population: creatures.len() as u32,
        herbivores: classes[0],
        omnivores: classes[1],
        carnivores: classes[2],
        biomass: world.plants().total() as f32,
        biomass_capacity: world.plants().total_capacity() as f32,
        mean_temperature: climate.mean_land_temperature(world.planet()) as f32,
        season: climate.season as f32,
        global_offset: climate.global_offset as f32,
        counters: world.counters(),
        species,
        histograms,
    }
}

/// Mesure une carte.
pub fn take_map(world: &World) -> MapFrame {
    let n = world.planet().len();
    let max = world.params().plants.max_biomass.max(1e-12);
    let mut density = Vec::with_capacity(n);
    let mut biomass = Vec::with_capacity(n);
    for i in 0..n as u32 {
        density.push(world.occupancy(i).min(u16::MAX as u32) as u16);
        let f = (world.plants().biomass(i) / max).clamp(0.0, 1.0);
        biomass.push((f * u16::MAX as f64).round() as u16);
    }
    MapFrame {
        tick: world.tick(),
        density,
        biomass,
    }
}

fn write_counters(w: &mut Writer, c: &Counters) {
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
}

fn read_counters(r: &mut Reader) -> Result<Counters, DecodeError> {
    Ok(Counters {
        births: r.u64()?,
        deaths_starvation: r.u64()?,
        deaths_old_age: r.u64()?,
        deaths_predation: r.u64()?,
        deaths_catastrophe: r.u64()?,
        attacks: r.u64()?,
    })
}

fn write_sample(w: &mut Writer, s: &Sample) {
    w.u64(s.tick);
    w.u32(s.population);
    w.u32(s.herbivores);
    w.u32(s.omnivores);
    w.u32(s.carnivores);
    w.f32(s.biomass);
    w.f32(s.biomass_capacity);
    w.f32(s.mean_temperature);
    w.f32(s.season);
    w.f32(s.global_offset);
    write_counters(w, &s.counters);
    w.u32(s.species.len() as u32);
    for sp in &s.species {
        w.u32(sp.species);
        w.u32(sp.count);
        for &g in &sp.mean_genes {
            w.f32(g);
        }
    }
    let bins = s.histograms.first().map_or(0, |h| h.len());
    w.u32(bins as u32);
    for h in &s.histograms {
        for &v in h {
            w.u32(v);
        }
    }
}

fn read_sample(r: &mut Reader, genes: usize) -> Result<Sample, DecodeError> {
    let tick = r.u64()?;
    let population = r.u32()?;
    let herbivores = r.u32()?;
    let omnivores = r.u32()?;
    let carnivores = r.u32()?;
    let biomass = r.f32()?;
    let biomass_capacity = r.f32()?;
    let mean_temperature = r.f32()?;
    let season = r.f32()?;
    let global_offset = r.f32()?;
    let counters = read_counters(r)?;
    let n = r.len(10_000_000)?;
    let mut species = Vec::with_capacity(n);
    for _ in 0..n {
        let id = r.u32()?;
        let count = r.u32()?;
        let mut mean_genes = [0.0f32; GENE_COUNT];
        for g in mean_genes.iter_mut() {
            *g = r.f32()?;
        }
        species.push(SpeciesSample {
            species: id,
            count,
            mean_genes,
        });
    }
    let bins = r.len(1_000)?;
    let mut histograms = Vec::with_capacity(genes);
    for _ in 0..genes {
        let mut h = Vec::with_capacity(bins);
        for _ in 0..bins {
            h.push(r.u32()?);
        }
        histograms.push(h);
    }
    Ok(Sample {
        tick,
        population,
        herbivores,
        omnivores,
        carnivores,
        biomass,
        biomass_capacity,
        mean_temperature,
        season,
        global_offset,
        counters,
        species,
        histograms,
    })
}

fn write_map(w: &mut Writer, m: &MapFrame) {
    w.u64(m.tick);
    w.u32(m.density.len() as u32);
    for &d in &m.density {
        w.u16(d);
    }
    for &b in &m.biomass {
        w.u16(b);
    }
}

fn read_map(r: &mut Reader) -> Result<MapFrame, DecodeError> {
    let tick = r.u64()?;
    let n = r.len(50_000_000)?;
    let mut density = Vec::with_capacity(n);
    for _ in 0..n {
        density.push(r.u16()?);
    }
    let mut biomass = Vec::with_capacity(n);
    for _ in 0..n {
        biomass.push(r.u16()?);
    }
    Ok(MapFrame {
        tick,
        density,
        biomass,
    })
}

/// Lit seulement l'en-tête d'un historique : graine, paramètres et réglages.
pub fn read_history_header(data: &[u8]) -> Result<(u64, SimParams, RecordSettings), DecodeError> {
    let mut r = Reader::new(data);
    r.expect(HISTORY_MAGIC)?;
    let version = r.u32()?;
    if version != HISTORY_VERSION {
        return Err(DecodeError(format!(
            "version d'historique {version} non prise en charge"
        )));
    }
    let seed = r.u64()?;
    let params = params_from_json(&r.str()?)?;
    let settings = RecordSettings {
        interval: r.u32()?,
        map_every: r.u32()?,
        bins: r.u32()?,
    };
    Ok((seed, params, settings))
}

/// Relit un fichier d'historique. Un enregistrement final tronqué est ignoré ; si
/// le run a été repris depuis une sauvegarde plus ancienne, les données postérieures
/// au point de reprise sont remplacées par les nouvelles.
pub fn read_history(data: &[u8]) -> Result<History, DecodeError> {
    let mut r = Reader::new(data);
    r.expect(HISTORY_MAGIC)?;
    let version = r.u32()?;
    if version != HISTORY_VERSION {
        return Err(DecodeError(format!(
            "version d'historique {version} non prise en charge"
        )));
    }
    let seed = r.u64()?;
    let params = params_from_json(&r.str()?)?;
    let settings = RecordSettings {
        interval: r.u32()?,
        map_every: r.u32()?,
        bins: r.u32()?,
    };
    let genes = r.u32()? as usize;
    if genes != GENE_COUNT {
        return Err(DecodeError(format!(
            "génome à {genes} gènes, attendu {GENE_COUNT}"
        )));
    }
    let mut samples: Vec<Sample> = Vec::new();
    let mut maps: Vec<MapFrame> = Vec::new();
    let mut species = SpeciesRegistry::default();
    while !r.is_empty() {
        let Ok(tag) = r.u8() else { break };
        let Ok(len) = r.u32() else { break };
        let Ok(payload) = r.take(len as usize) else {
            break; // enregistrement tronqué
        };
        let mut p = Reader::new(payload);
        match tag {
            TAG_SAMPLE => {
                let s = read_sample(&mut p, genes)?;
                samples.retain(|x| x.tick < s.tick);
                maps.retain(|m| m.tick < s.tick);
                samples.push(s);
            }
            TAG_MAP => {
                let m = read_map(&mut p)?;
                maps.retain(|x| x.tick < m.tick);
                maps.push(m);
            }
            TAG_SPECIES => {
                let _tick = p.u64()?;
                species = read_species(&mut p)?;
            }
            _ => {} // type inconnu : ignoré (compatibilité ascendante)
        }
    }
    Ok(History {
        seed,
        params,
        settings,
        samples,
        maps,
        species,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{CreatureParams, WorldParams};

    fn world() -> World {
        let p = SimParams {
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
        };
        World::new(4, p).unwrap()
    }

    fn record_run(w: &mut World, rec: &Recorder, ticks: u64, file: &mut Vec<u8>) {
        for _ in 0..ticks {
            w.step();
            if rec.due(w) {
                file.extend(rec.sample(w));
            }
        }
        file.extend(rec.species_snapshot(w));
    }

    #[test]
    fn aller_retour() {
        let mut w = world();
        let settings = RecordSettings {
            interval: 50,
            map_every: 4,
            bins: 10,
        };
        let rec = Recorder::new(settings);
        let mut file = rec.header(&w);
        file.extend(rec.sample(&w));
        record_run(&mut w, &rec, 1000, &mut file);
        let h = read_history(&file).unwrap();
        assert_eq!(h.seed, 4);
        assert_eq!(h.settings, settings);
        assert_eq!(h.samples.len(), 21);
        assert_eq!(h.samples[0].tick, 0);
        assert_eq!(h.samples[20].tick, 1000);
        assert_eq!(h.maps.len(), 6); // échantillons 0, 4, 8, 12, 16, 20
        assert_eq!(h.species, *w.species());
        let last = &h.samples[20];
        assert_eq!(last.population as usize, w.creatures().len());
        let total: u32 = last.species.iter().map(|s| s.count).sum();
        assert_eq!(total, last.population);
        for hist in &last.histograms {
            assert_eq!(hist.iter().sum::<u32>(), last.population);
        }
        assert_eq!(h.maps[0].density.len(), w.planet().len());
    }

    #[test]
    fn enregistrement_tronque_ignore() {
        let mut w = world();
        let rec = Recorder::new(RecordSettings::default());
        let mut file = rec.header(&w);
        record_run(&mut w, &rec, 500, &mut file);
        let full = read_history(&file).unwrap();
        file.truncate(file.len() - 3);
        let cut = read_history(&file).unwrap();
        assert_eq!(cut.samples.len(), full.samples.len());
    }

    #[test]
    fn reprise_remplace_la_suite() {
        let mut w = world();
        let rec = Recorder::new(RecordSettings::default());
        let mut file = rec.header(&w);
        w.run(300);
        let save = w.save();
        record_run(&mut w, &rec, 500, &mut file); // échantillons 400..800
        let mut resumed = World::load(&save).unwrap();
        record_run(&mut resumed, &rec, 300, &mut file); // échantillons 400..600 rejoués
        let h = read_history(&file).unwrap();
        let ticks: Vec<u64> = h.samples.iter().map(|s| s.tick).collect();
        assert_eq!(ticks, vec![400, 500, 600]);
    }
}
