//! Espèces émergentes et arbre phylogénétique (section 4.6 du plan).
//!
//! # Méthode : assignation incrémentale au centroïde le plus proche, avec seuil
//!
//! Chaque créature porte l'identifiant d'espèce de son parent. Tous les
//! `census_interval` ticks, un recensement :
//!
//! 1. prend comme référence le centroïde (génome moyen) de chaque espèce vivante
//!    enregistré au recensement précédent ;
//! 2. garde dans son espèce toute créature à moins de `threshold` de ce centroïde ;
//!    sinon la rattache à l'espèce vivante la plus proche si elle est sous le seuil ;
//!    sinon la marque « divergente » ;
//! 3. regroupe les divergentes de chaque espèce par un regroupement « leader »
//!    (même seuil). Un groupe d'au moins `min_founders` individus devient un
//!    *candidat*. Un candidat retrouvé (centroïde proche) pendant `persistence`
//!    recensements consécutifs devient une nouvelle espèce, fille de l'espèce
//!    d'origine : c'est une **scission durable** ;
//! 4. recalcule le centroïde de chaque espèce à partir de ses membres et marque
//!    éteinte toute espèce sans individu.
//!
//! Pourquoi cette méthode plutôt qu'un regroupement complet à chaque fois : le coût
//! est linéaire en population (les créatures proches de leur centroïde, presque
//! toutes, ne coûtent qu'une distance) ; les identifiants restent stables d'un
//! recensement à l'autre sans appariement de groupes ; une espèce qui dérive
//! lentement en bloc garde son identité (son centroïde la suit), seule une
//! divergence d'une partie de la population crée une espèce ; l'exigence de
//! persistance évite de créer des espèces pour des fluctuations passagères.
//!
//! Tous les parcours suivent l'ordre du tableau des créatures et des espèces : le
//! résultat est déterministe.

use crate::creature::Creature;
use crate::genome::GENE_COUNT;
use crate::hash::{StateHash, StateHasher};
use crate::params::SpeciesParams;

/// Identifiant d'espèce (index dans le registre).
pub type SpeciesId = u32;

/// Une espèce de l'arbre phylogénétique.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeciesInfo {
    pub id: SpeciesId,
    /// Espèce mère (`None` pour les espèces fondatrices).
    pub parent: Option<SpeciesId>,
    /// Tick d'apparition.
    pub born_tick: u64,
    /// Tick d'extinction (`None` si l'espèce est vivante).
    pub extinct_tick: Option<u64>,
    /// Génome moyen au dernier recensement où l'espèce était vivante.
    pub centroid: [f64; GENE_COUNT],
    /// Effectif au dernier recensement.
    pub population: u32,
    /// Effectif maximal observé lors d'un recensement.
    pub peak_population: u32,
}

impl SpeciesInfo {
    pub fn is_alive(&self) -> bool {
        self.extinct_tick.is_none()
    }
}

/// Groupe divergent en attente de reconnaissance comme espèce.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub parent: SpeciesId,
    pub centroid: [f64; GENE_COUNT],
    /// Nombre de recensements consécutifs où le groupe a été observé.
    pub streak: u32,
}

/// Événement de l'histoire des espèces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeciesEvent {
    /// Espèce fondatrice (premier recensement).
    Founded { tick: u64, species: SpeciesId },
    /// Scission : `species` naît de `parent`.
    Split {
        tick: u64,
        species: SpeciesId,
        parent: SpeciesId,
    },
    /// Extinction.
    Extinct { tick: u64, species: SpeciesId },
}

impl SpeciesEvent {
    pub fn tick(&self) -> u64 {
        match *self {
            SpeciesEvent::Founded { tick, .. }
            | SpeciesEvent::Split { tick, .. }
            | SpeciesEvent::Extinct { tick, .. } => tick,
        }
    }
}

/// Registre des espèces : arbre phylogénétique, candidats et événements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpeciesRegistry {
    pub(crate) species: Vec<SpeciesInfo>,
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) events: Vec<SpeciesEvent>,
}

fn distance(a: &[f64; GENE_COUNT], b: &[f64; GENE_COUNT]) -> f64 {
    let mut s = 0.0;
    for k in 0..GENE_COUNT {
        let d = a[k] - b[k];
        s += d * d;
    }
    (s / GENE_COUNT as f64).sqrt()
}

/// Regroupement « leader » : chaque élément rejoint le groupe dont le premier
/// membre est le plus proche (sous le seuil), sinon fonde un groupe. Renvoie, pour
/// chaque élément, l'index de son groupe, et le nombre de groupes.
fn leader_cluster(items: &[&[f64; GENE_COUNT]], threshold: f64) -> (Vec<usize>, usize) {
    let mut leaders: Vec<&[f64; GENE_COUNT]> = Vec::new();
    let mut assignment = Vec::with_capacity(items.len());
    for g in items {
        let mut best = None;
        let mut best_d = threshold;
        for (k, l) in leaders.iter().enumerate() {
            let d = distance(g, l);
            if d <= best_d {
                best_d = d;
                best = Some(k);
            }
        }
        match best {
            Some(k) => assignment.push(k),
            None => {
                leaders.push(g);
                assignment.push(leaders.len() - 1);
            }
        }
    }
    let n = leaders.len();
    (assignment, n)
}

fn centroid_of(genomes: &[&[f64; GENE_COUNT]]) -> [f64; GENE_COUNT] {
    let mut c = [0.0; GENE_COUNT];
    if genomes.is_empty() {
        return c;
    }
    for g in genomes {
        for k in 0..GENE_COUNT {
            c[k] += g[k];
        }
    }
    for x in &mut c {
        *x /= genomes.len() as f64;
    }
    c
}

impl SpeciesRegistry {
    /// Reconstruit un registre (chargement d'une sauvegarde).
    pub fn from_parts(
        species: Vec<SpeciesInfo>,
        candidates: Vec<Candidate>,
        events: Vec<SpeciesEvent>,
    ) -> Self {
        SpeciesRegistry {
            species,
            candidates,
            events,
        }
    }

    /// Toutes les espèces, vivantes et éteintes, par identifiant croissant.
    pub fn all(&self) -> &[SpeciesInfo] {
        &self.species
    }

    pub fn get(&self, id: SpeciesId) -> Option<&SpeciesInfo> {
        self.species.get(id as usize)
    }

    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    /// Tous les événements depuis le début du run, dans l'ordre.
    pub fn events(&self) -> &[SpeciesEvent] {
        &self.events
    }

    /// Nombre d'espèces vivantes.
    pub fn alive_count(&self) -> usize {
        self.species.iter().filter(|s| s.is_alive()).count()
    }

    fn new_species(
        &mut self,
        parent: Option<SpeciesId>,
        tick: u64,
        centroid: [f64; GENE_COUNT],
    ) -> SpeciesId {
        let id = self.species.len() as SpeciesId;
        self.species.push(SpeciesInfo {
            id,
            parent,
            born_tick: tick,
            extinct_tick: None,
            centroid,
            population: 0,
            peak_population: 0,
        });
        self.events.push(match parent {
            None => SpeciesEvent::Founded { tick, species: id },
            Some(p) => SpeciesEvent::Split {
                tick,
                species: id,
                parent: p,
            },
        });
        id
    }

    /// Recensement : met à jour l'espèce de chaque créature et le registre.
    pub fn census(&mut self, creatures: &mut [Creature], p: &SpeciesParams, tick: u64) {
        let core = if self.species.is_empty() {
            self.found(creatures, p, tick);
            vec![true; creatures.len()]
        } else {
            self.reassign(creatures, p, tick)
        };
        self.update_populations(creatures, &core, tick);
    }

    /// Premier recensement : regroupement leader de toute la population ; les
    /// groupes trop petits rejoignent le grand groupe le plus proche.
    fn found(&mut self, creatures: &mut [Creature], p: &SpeciesParams, tick: u64) {
        if creatures.is_empty() {
            return;
        }
        let owned: Vec<[f64; GENE_COUNT]> = creatures.iter().map(|c| *c.genome.genes()).collect();
        let genomes: Vec<&[f64; GENE_COUNT]> = owned.iter().collect();
        let (assignment, n) = leader_cluster(&genomes, p.threshold);
        let mut groups: Vec<Vec<&[f64; GENE_COUNT]>> = vec![Vec::new(); n];
        for (g, &k) in genomes.iter().zip(&assignment) {
            groups[k].push(g);
        }
        let sizes: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        let centroids: Vec<[f64; GENE_COUNT]> = groups.iter().map(|g| centroid_of(g)).collect();
        drop(groups);
        let big: Vec<usize> = (0..n)
            .filter(|&k| sizes[k] >= p.min_founders as usize)
            .collect();
        // Groupe final de chaque groupe initial.
        let target: Vec<usize> = (0..n)
            .map(|k| {
                if big.is_empty() || big.contains(&k) {
                    k
                } else {
                    let mut best = big[0];
                    let mut best_d = f64::INFINITY;
                    for &b in &big {
                        let d = distance(&centroids[k], &centroids[b]);
                        if d < best_d {
                            best_d = d;
                            best = b;
                        }
                    }
                    best
                }
            })
            .collect();
        let mut id_of = vec![None; n];
        for (c, &k) in creatures.iter_mut().zip(&assignment) {
            let t = target[k];
            let id = match id_of[t] {
                Some(id) => id,
                None => {
                    let id = self.new_species(None, tick, centroids[t]);
                    id_of[t] = Some(id);
                    id
                }
            };
            c.species = id;
        }
    }

    /// Génome moyen des membres de chaque espèce retenus par `keep` (`None` si aucun).
    fn living_centroids(
        &self,
        creatures: &[Creature],
        keep: impl Fn(usize) -> bool,
    ) -> Vec<Option<[f64; GENE_COUNT]>> {
        let n = self.species.len();
        let mut sum = vec![[0.0; GENE_COUNT]; n];
        let mut count = vec![0u32; n];
        for (slot, c) in creatures.iter().enumerate() {
            if !keep(slot) {
                continue;
            }
            let s = c.species as usize;
            count[s] += 1;
            for (acc, g) in sum[s].iter_mut().zip(c.genome.genes()) {
                *acc += g;
            }
        }
        (0..n)
            .map(|s| {
                if count[s] == 0 {
                    None
                } else {
                    let mut m = sum[s];
                    for x in &mut m {
                        *x /= count[s] as f64;
                    }
                    Some(m)
                }
            })
            .collect()
    }

    /// Renvoie, pour chaque créature, si elle est au cœur de son espèce (sous le seuil
    /// du centroïde de référence) : seules celles-ci servent à recalculer le centroïde.
    fn reassign(&mut self, creatures: &mut [Creature], p: &SpeciesParams, tick: u64) -> Vec<bool> {
        let mut core = vec![true; creatures.len()];
        // Référence : le centroïde enregistré au recensement précédent (et non la
        // moyenne actuelle, déjà tirée par les éventuels divergents).
        let centroids: Vec<Option<[f64; GENE_COUNT]>> = self
            .species
            .iter()
            .map(|s| if s.is_alive() { Some(s.centroid) } else { None })
            .collect();
        // Créatures divergentes, par espèce d'origine (ordre des espèces puis du tableau).
        let mut divergent: Vec<Vec<usize>> = vec![Vec::new(); self.species.len()];
        for (slot, c) in creatures.iter_mut().enumerate() {
            let g = c.genome.genes();
            let own = c.species as usize;
            let d_own = centroids[own].map_or(f64::INFINITY, |m| distance(g, &m));
            if d_own <= p.threshold {
                continue;
            }
            let mut best = None;
            let mut best_d = p.threshold;
            for (s, m) in centroids.iter().enumerate() {
                if let Some(m) = m {
                    let d = distance(g, m);
                    if d <= best_d {
                        best_d = d;
                        best = Some(s);
                    }
                }
            }
            match best {
                Some(s) => c.species = s as SpeciesId,
                None => {
                    core[slot] = false;
                    divergent[own].push(slot);
                }
            }
        }

        // Groupes divergents → candidats → nouvelles espèces.
        let old_candidates = std::mem::take(&mut self.candidates);
        let mut used = vec![false; old_candidates.len()];
        let mut new_candidates = Vec::new();
        for (parent, slots) in divergent.iter().enumerate() {
            if slots.len() < p.min_founders as usize {
                continue;
            }
            let genomes: Vec<&[f64; GENE_COUNT]> =
                slots.iter().map(|&s| creatures[s].genome.genes()).collect();
            let (assignment, n) = leader_cluster(&genomes, p.threshold);
            let mut groups: Vec<Vec<usize>> = vec![Vec::new(); n];
            for (&slot, &k) in slots.iter().zip(&assignment) {
                groups[k].push(slot);
            }
            for group in groups {
                if group.len() < p.min_founders as usize {
                    continue;
                }
                let g: Vec<&[f64; GENE_COUNT]> =
                    group.iter().map(|&s| creatures[s].genome.genes()).collect();
                let centroid = centroid_of(&g);
                // Candidat déjà observé au recensement précédent ?
                let mut streak = 1;
                let mut best = None;
                let mut best_d = p.threshold;
                for (k, cand) in old_candidates.iter().enumerate() {
                    if !used[k] && cand.parent as usize == parent {
                        let d = distance(&cand.centroid, &centroid);
                        if d <= best_d {
                            best_d = d;
                            best = Some(k);
                        }
                    }
                }
                if let Some(k) = best {
                    used[k] = true;
                    streak = old_candidates[k].streak + 1;
                }
                if streak >= p.persistence {
                    let id = self.new_species(Some(parent as SpeciesId), tick, centroid);
                    for &s in &group {
                        creatures[s].species = id;
                        core[s] = true;
                    }
                } else {
                    new_candidates.push(Candidate {
                        parent: parent as SpeciesId,
                        centroid,
                        streak,
                    });
                }
            }
        }
        self.candidates = new_candidates;
        core
    }

    fn update_populations(&mut self, creatures: &[Creature], core: &[bool], tick: u64) {
        let core_centroids = self.living_centroids(creatures, |s| core[s]);
        let all_centroids = self.living_centroids(creatures, |_| true);
        let mut count = vec![0u32; self.species.len()];
        for c in creatures {
            count[c.species as usize] += 1;
        }
        for (s, info) in self.species.iter_mut().enumerate() {
            info.population = count[s];
            info.peak_population = info.peak_population.max(count[s]);
            if let Some(m) = core_centroids[s].or(all_centroids[s]) {
                info.centroid = m;
            }
            if count[s] == 0 && info.extinct_tick.is_none() {
                info.extinct_tick = Some(tick);
                self.events.push(SpeciesEvent::Extinct {
                    tick,
                    species: info.id,
                });
            }
        }
    }
}

impl StateHash for SpeciesRegistry {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_u64(self.species.len() as u64);
        for s in &self.species {
            h.write_u32(s.id);
            h.write_u32(s.parent.map_or(u32::MAX, |p| p));
            h.write_u64(s.born_tick);
            h.write_u64(s.extinct_tick.map_or(u64::MAX, |t| t));
            for &x in &s.centroid {
                h.write_f64(x);
            }
            h.write_u32(s.population);
            h.write_u32(s.peak_population);
        }
        h.write_u64(self.candidates.len() as u64);
        for c in &self.candidates {
            h.write_u32(c.parent);
            h.write_u32(c.streak);
            for &x in &c.centroid {
                h.write_f64(x);
            }
        }
        h.write_u64(self.events.len() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creature::Phenotype;
    use crate::genome::Genome;
    use crate::params::CreatureParams;

    fn creature(id: u64, genes: f64, diet: f64) -> Creature {
        let mut g = Genome::uniform(genes);
        g.set(crate::genome::Trait::Diet, diet);
        Creature {
            id,
            parent: None,
            birth_tick: 0,
            hex: 0,
            energy: 1.0,
            age: 0,
            max_age: 100,
            move_points: 0.0,
            phenotype: Phenotype::express(&g, &CreatureParams::default()),
            genome: g,
            species: 0,
        }
    }

    fn params() -> SpeciesParams {
        SpeciesParams {
            threshold: 0.1,
            min_founders: 3,
            persistence: 2,
            ..SpeciesParams::default()
        }
    }

    #[test]
    fn fondation_par_groupes() {
        let mut cs: Vec<Creature> = (0..10).map(|i| creature(i, 0.5, 0.0)).collect();
        cs.extend((10..20).map(|i| creature(i, 0.5, 1.0)));
        // Un isolé rejoint le groupe le plus proche.
        cs.push(creature(20, 0.5, 0.6));
        let mut r = SpeciesRegistry::default();
        r.census(&mut cs, &params(), 0);
        assert_eq!(r.all().len(), 2);
        assert_eq!(cs[0].species, cs[9].species);
        assert_ne!(cs[0].species, cs[10].species);
        assert_eq!(cs[20].species, cs[10].species);
        assert_eq!(r.get(cs[0].species).unwrap().population, 10);
        assert_eq!(r.get(cs[10].species).unwrap().population, 11);
    }

    #[test]
    fn scission_durable_puis_extinction() {
        let p = params();
        let mut cs: Vec<Creature> = (0..20).map(|i| creature(i, 0.5, 0.0)).collect();
        let mut r = SpeciesRegistry::default();
        r.census(&mut cs, &p, 0);
        assert_eq!(r.all().len(), 1);
        // Une partie de la population diverge fortement.
        for c in cs.iter_mut().take(8) {
            c.genome.set(crate::genome::Trait::Diet, 1.0);
        }
        r.census(&mut cs, &p, 100);
        assert_eq!(r.all().len(), 1, "pas encore durable");
        assert_eq!(r.candidates().len(), 1);
        r.census(&mut cs, &p, 200);
        assert_eq!(r.all().len(), 2, "scission reconnue");
        let child = r.get(1).unwrap();
        assert_eq!(child.parent, Some(0));
        assert_eq!(child.born_tick, 200);
        assert_eq!(cs[0].species, 1);
        assert_eq!(cs[10].species, 0);
        assert!(matches!(
            r.events().last(),
            Some(SpeciesEvent::Split {
                species: 1,
                parent: 0,
                ..
            })
        ));
        // L'espèce mère disparaît.
        cs.retain(|c| c.species == 1);
        r.census(&mut cs, &p, 300);
        assert_eq!(r.get(0).unwrap().extinct_tick, Some(300));
        assert!(r.get(1).unwrap().is_alive());
        assert_eq!(r.alive_count(), 1);
    }

    #[test]
    fn fluctuation_passagere_ignoree() {
        let p = params();
        let mut cs: Vec<Creature> = (0..20).map(|i| creature(i, 0.5, 0.0)).collect();
        let mut r = SpeciesRegistry::default();
        r.census(&mut cs, &p, 0);
        for c in cs.iter_mut().take(8) {
            c.genome.set(crate::genome::Trait::Diet, 1.0);
        }
        r.census(&mut cs, &p, 100);
        for c in cs.iter_mut().take(8) {
            c.genome.set(crate::genome::Trait::Diet, 0.0);
        }
        r.census(&mut cs, &p, 200);
        assert_eq!(r.all().len(), 1);
        assert!(r.candidates().is_empty());
    }

    #[test]
    fn derive_en_bloc_garde_l_identite() {
        let p = params();
        let mut cs: Vec<Creature> = (0..20).map(|i| creature(i, 0.5, 0.0)).collect();
        let mut r = SpeciesRegistry::default();
        r.census(&mut cs, &p, 0);
        for step in 1..=20 {
            for c in cs.iter_mut() {
                c.genome.set(crate::genome::Trait::Diet, step as f64 * 0.04);
            }
            r.census(&mut cs, &p, step * 100);
        }
        assert_eq!(r.all().len(), 1);
        assert!(r.get(0).unwrap().centroid[crate::genome::Trait::Diet as usize] > 0.75);
    }
}
