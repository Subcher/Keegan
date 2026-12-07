//! Vues d'analyse d'un run enregistré (étape 5) : séries en colonnes, arbre des
//! espèces, histogrammes de gènes, événements et cartes.
//!
//! Carte d'un échantillon, binaire petit-boutiste :
//! ```text
//! "KGM1"  tick u64  n u32  densité u16 × n (créatures par hexagone)
//!         biomasse u16 × n (fraction de max_biomass × 65535)
//! ```

use std::path::Path;

use keegan_core::export;
use keegan_core::genome::{Trait, GENE_COUNT};
use keegan_core::history::History;
use keegan_core::planet::Planet;
use keegan_core::species::SpeciesEvent;
use keegan_core::SimParams;
use serde::Serialize;

use crate::snapshot::encode_planet_parts;

/// Séries globales, une valeur par échantillon.
#[derive(Serialize, Default)]
pub struct SampleColumns {
    pub tick: Vec<u64>,
    pub population: Vec<u32>,
    pub herbivores: Vec<u32>,
    pub omnivores: Vec<u32>,
    pub carnivores: Vec<u32>,
    pub biomass: Vec<f32>,
    pub biomass_capacity: Vec<f32>,
    pub mean_temperature: Vec<f32>,
    pub season: Vec<f32>,
    pub global_offset: Vec<f32>,
    pub births: Vec<u64>,
    pub deaths_starvation: Vec<u64>,
    pub deaths_old_age: Vec<u64>,
    pub deaths_predation: Vec<u64>,
    pub deaths_catastrophe: Vec<u64>,
    pub attacks: Vec<u64>,
    pub species_alive: Vec<u32>,
}

/// Une espèce de l'arbre.
#[derive(Serialize)]
pub struct SpeciesView {
    pub id: u32,
    pub parent: Option<u32>,
    pub born: u64,
    pub extinct: Option<u64>,
    pub peak: u32,
    pub centroid: [f64; GENE_COUNT],
}

/// Un événement de l'histoire des espèces.
#[derive(Serialize)]
pub struct EventView {
    pub tick: u64,
    pub kind: &'static str,
    pub species: u32,
    pub parent: Option<u32>,
}

/// Tout ce que l'interface d'analyse affiche.
#[derive(Serialize)]
pub struct HistoryView {
    pub seed: u64,
    pub params: SimParams,
    pub interval: u32,
    pub map_every: u32,
    pub bins: u32,
    pub traits: Vec<&'static str>,
    pub samples: SampleColumns,
    /// Pour chaque échantillon : paires (espèce, effectif).
    pub species_counts: Vec<Vec<(u32, u32)>>,
    /// Pour chaque échantillon : génome moyen de chaque espèce, dans l'ordre de
    /// `species_counts` (valeurs normalisées).
    pub species_genes: Vec<Vec<[f32; GENE_COUNT]>>,
    /// `histograms[gène][échantillon][classe]`.
    pub histograms: Vec<Vec<Vec<u32>>>,
    pub species: Vec<SpeciesView>,
    pub events: Vec<EventView>,
    /// Tick de chaque carte enregistrée (index = argument de `history_map`).
    pub maps: Vec<u64>,
}

pub fn view(h: &History) -> HistoryView {
    let mut s = SampleColumns::default();
    for x in &h.samples {
        s.tick.push(x.tick);
        s.population.push(x.population);
        s.herbivores.push(x.herbivores);
        s.omnivores.push(x.omnivores);
        s.carnivores.push(x.carnivores);
        s.biomass.push(x.biomass);
        s.biomass_capacity.push(x.biomass_capacity);
        s.mean_temperature.push(x.mean_temperature);
        s.season.push(x.season);
        s.global_offset.push(x.global_offset);
        s.births.push(x.counters.births);
        s.deaths_starvation.push(x.counters.deaths_starvation);
        s.deaths_old_age.push(x.counters.deaths_old_age);
        s.deaths_predation.push(x.counters.deaths_predation);
        s.deaths_catastrophe.push(x.counters.deaths_catastrophe);
        s.attacks.push(x.counters.attacks);
        s.species_alive.push(x.species.len() as u32);
    }
    let histograms = (0..GENE_COUNT)
        .map(|g| {
            h.samples
                .iter()
                .map(|x| x.histograms.get(g).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    let species = h
        .species
        .all()
        .iter()
        .map(|sp| SpeciesView {
            id: sp.id,
            parent: sp.parent,
            born: sp.born_tick,
            extinct: sp.extinct_tick,
            peak: sp.peak_population,
            centroid: sp.centroid,
        })
        .collect();
    let events = h
        .species
        .events()
        .iter()
        .map(|e| match *e {
            SpeciesEvent::Founded { tick, species } => EventView {
                tick,
                kind: "founded",
                species,
                parent: None,
            },
            SpeciesEvent::Split {
                tick,
                species,
                parent,
            } => EventView {
                tick,
                kind: "split",
                species,
                parent: Some(parent),
            },
            SpeciesEvent::Extinct { tick, species } => EventView {
                tick,
                kind: "extinct",
                species,
                parent: None,
            },
        })
        .collect();
    HistoryView {
        seed: h.seed,
        params: h.params.clone(),
        interval: h.settings.interval,
        map_every: h.settings.map_every,
        bins: h.settings.bins,
        traits: Trait::ALL.iter().map(|&t| export::trait_key(t)).collect(),
        samples: s,
        species_counts: h
            .samples
            .iter()
            .map(|x| x.species.iter().map(|sp| (sp.species, sp.count)).collect())
            .collect(),
        species_genes: h
            .samples
            .iter()
            .map(|x| x.species.iter().map(|sp| sp.mean_genes).collect())
            .collect(),
        histograms,
        species,
        events,
        maps: h.maps.iter().map(|m| m.tick).collect(),
    }
}

/// Encode la carte `index` de l'histoire.
pub fn encode_map(h: &History, index: usize) -> Result<Vec<u8>, String> {
    let m = h
        .maps
        .get(index)
        .ok_or_else(|| format!("carte {index} absente ({} cartes)", h.maps.len()))?;
    let n = m.density.len();
    let mut out = Vec::with_capacity(16 + 4 * n);
    out.extend_from_slice(b"KGM1");
    out.extend_from_slice(&m.tick.to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    for v in m.density.iter().chain(&m.biomass) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    Ok(out)
}

/// Planète d'un run enregistré (régénérée depuis la graine et les paramètres).
pub fn encode_history_planet(h: &History) -> Result<Vec<u8>, String> {
    let planet = Planet::generate(h.seed, &h.params.world);
    Ok(encode_planet_parts(&planet, h.params.plants.max_biomass, 0))
}

/// Écrit les fichiers d'export CSV et Newick ; renvoie leurs chemins.
pub fn export(h: &History, to: &Path) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{} : {e}", to.display()))?;
    let mut written = Vec::new();
    for (name, content) in export::all_files(h) {
        let path = to.join(name);
        std::fs::write(&path, content).map_err(|e| format!("{} : {e}", path.display()))?;
        written.push(path.display().to_string());
    }
    Ok(written)
}
