//! Exports lisibles de l'histoire d'un run : CSV (séparateur virgule, point
//! décimal, une ligne d'en-tête) et arbre phylogénétique au format Newick.

use std::fmt::Write;

use crate::genome::Trait;
use crate::history::History;
use crate::species::{SpeciesEvent, SpeciesRegistry};

fn gene_headers(prefix: &str) -> String {
    Trait::ALL
        .iter()
        .map(|t| format!("{prefix}{}", trait_key(*t)))
        .collect::<Vec<_>>()
        .join(",")
}

/// Nom ASCII d'un trait, pour les en-têtes de colonnes.
pub fn trait_key(t: Trait) -> &'static str {
    match t {
        Trait::Size => "size",
        Trait::Speed => "speed",
        Trait::Vision => "vision",
        Trait::Diet => "diet",
        Trait::TemperaturePref => "temp_pref",
        Trait::Reproduction => "reproduction",
        Trait::Aggression => "aggression",
        Trait::Camouflage => "camouflage",
    }
}

/// Séries globales : une ligne par échantillon.
pub fn global_csv(h: &History) -> String {
    let mut out = String::from(
        "tick,population,herbivores,omnivores,carnivores,species_alive,biomass,biomass_capacity,\
mean_temperature,season,global_offset,births,deaths_starvation,deaths_old_age,\
deaths_predation,deaths_catastrophe,attacks\n",
    );
    for s in &h.samples {
        let c = &s.counters;
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            s.tick,
            s.population,
            s.herbivores,
            s.omnivores,
            s.carnivores,
            s.species.len(),
            s.biomass,
            s.biomass_capacity,
            s.mean_temperature,
            s.season,
            s.global_offset,
            c.births,
            c.deaths_starvation,
            c.deaths_old_age,
            c.deaths_predation,
            c.deaths_catastrophe,
            c.attacks
        );
    }
    out
}

/// Effectifs et gènes moyens (normalisés) par espèce : une ligne par (échantillon, espèce).
pub fn species_series_csv(h: &History) -> String {
    let mut out = format!("tick,species,count,{}\n", gene_headers("mean_"));
    for s in &h.samples {
        for sp in &s.species {
            let _ = write!(out, "{},{},{}", s.tick, sp.species, sp.count);
            for g in &sp.mean_genes {
                let _ = write!(out, ",{g}");
            }
            out.push('\n');
        }
    }
    out
}

/// Histogrammes des gènes : une ligne par (échantillon, gène), une colonne par classe.
pub fn trait_histograms_csv(h: &History) -> String {
    let bins = h.settings.bins.max(1) as usize;
    let mut out = String::from("tick,trait");
    for b in 0..bins {
        let _ = write!(out, ",bin_{b}");
    }
    out.push('\n');
    for s in &h.samples {
        for (k, hist) in s.histograms.iter().enumerate() {
            let _ = write!(out, "{},{}", s.tick, trait_key(Trait::ALL[k]));
            for v in hist {
                let _ = write!(out, ",{v}");
            }
            out.push('\n');
        }
    }
    out
}

/// Arbre des espèces : une ligne par espèce.
pub fn species_tree_csv(reg: &SpeciesRegistry) -> String {
    let mut out = format!(
        "species,parent,born_tick,extinct_tick,population,peak_population,{}\n",
        gene_headers("centroid_")
    );
    for s in reg.all() {
        let _ = write!(
            out,
            "{},{},{},{},{},{}",
            s.id,
            s.parent.map_or(String::new(), |p| p.to_string()),
            s.born_tick,
            s.extinct_tick.map_or(String::new(), |t| t.to_string()),
            s.population,
            s.peak_population
        );
        for g in &s.centroid {
            let _ = write!(out, ",{g}");
        }
        out.push('\n');
    }
    out
}

/// Événements : apparition (fondation ou scission) et extinction.
pub fn events_csv(reg: &SpeciesRegistry) -> String {
    let mut out = String::from("tick,event,species,parent\n");
    for e in reg.events() {
        let _ = match *e {
            SpeciesEvent::Founded { tick, species } => {
                writeln!(out, "{tick},founded,{species},")
            }
            SpeciesEvent::Split {
                tick,
                species,
                parent,
            } => writeln!(out, "{tick},split,{species},{parent}"),
            SpeciesEvent::Extinct { tick, species } => {
                writeln!(out, "{tick},extinct,{species},")
            }
        };
    }
    out
}

/// Tous les fichiers d'export d'une histoire : (nom de fichier, contenu).
pub fn all_files(h: &History) -> Vec<(&'static str, String)> {
    let end = h.samples.last().map_or(0, |s| s.tick);
    vec![
        ("global.csv", global_csv(h)),
        ("species_series.csv", species_series_csv(h)),
        ("trait_histograms.csv", trait_histograms_csv(h)),
        ("species_tree.csv", species_tree_csv(&h.species)),
        ("events.csv", events_csv(&h.species)),
        ("tree.nwk", newick(&h.species, end)),
    ]
}

/// Arbre phylogénétique au format Newick. Chaque espèce est un nœud nommé `sp<id>` ;
/// la longueur de branche est la durée de vie de l'espèce, en ticks (jusqu'à
/// `end_tick` pour les espèces vivantes). Les espèces fondatrices sont réunies sous
/// une racine commune.
pub fn newick(reg: &SpeciesRegistry, end_tick: u64) -> String {
    let all = reg.all();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    let mut roots = Vec::new();
    for s in all {
        match s.parent {
            Some(p) => children[p as usize].push(s.id as usize),
            None => roots.push(s.id as usize),
        }
    }
    fn node(i: usize, reg: &SpeciesRegistry, children: &[Vec<usize>], end: u64, out: &mut String) {
        let s = &reg.all()[i];
        if !children[i].is_empty() {
            out.push('(');
            for (k, &c) in children[i].iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                node(c, reg, children, end, out);
            }
            out.push(')');
        }
        let stop = s.extinct_tick.unwrap_or(end).max(s.born_tick);
        let _ = write!(out, "sp{}:{}", s.id, stop - s.born_tick);
    }
    let mut out = String::from("(");
    for (k, &r) in roots.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        node(r, reg, &children, end_tick, &mut out);
    }
    out.push_str(");\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genome::GENE_COUNT;
    use crate::history::{read_history, RecordSettings, Recorder};
    use crate::params::{CreatureParams, SimParams, WorldParams};
    use crate::species::SpeciesInfo;
    use crate::world::World;

    #[test]
    fn newick_simple() {
        let info = |id, parent, born, extinct| SpeciesInfo {
            id,
            parent,
            born_tick: born,
            extinct_tick: extinct,
            centroid: [0.0; GENE_COUNT],
            population: 0,
            peak_population: 0,
        };
        let reg = SpeciesRegistry::from_parts(
            vec![
                info(0, None, 0, None),
                info(1, Some(0), 100, Some(400)),
                info(2, None, 0, Some(50)),
            ],
            vec![],
            vec![],
        );
        assert_eq!(newick(&reg, 1000), "((sp1:300)sp0:1000,sp2:50);\n");
    }

    #[test]
    fn csv_coherents() {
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
        let mut w = World::new(2, p).unwrap();
        let rec = Recorder::new(RecordSettings::default());
        let mut file = rec.header(&w);
        for _ in 0..600 {
            w.step();
            if rec.due(&w) {
                file.extend(rec.sample(&w));
            }
        }
        file.extend(rec.species_snapshot(&w));
        let h = read_history(&file).unwrap();
        let g = global_csv(&h);
        assert_eq!(g.lines().count(), 1 + 6);
        let cols = g.lines().next().unwrap().split(',').count();
        assert!(g.lines().all(|l| l.split(',').count() == cols));
        let s = species_series_csv(&h);
        assert!(s.lines().all(|l| l.split(',').count() == 3 + GENE_COUNT));
        let t = trait_histograms_csv(&h);
        assert_eq!(t.lines().count(), 1 + 6 * GENE_COUNT);
        let tree = species_tree_csv(&h.species);
        assert_eq!(tree.lines().count(), 1 + h.species.all().len());
        let ev = events_csv(&h.species);
        assert_eq!(ev.lines().count(), 1 + h.species.events().len());
        let nw = newick(&h.species, w.tick());
        assert!(nw.starts_with('(') && nw.ends_with(");\n"));
    }
}
