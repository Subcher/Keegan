//! Fiche détaillée d'un individu : son ADN et les gènes qu'on y lit.

use keegan_core::genome::{GeneInfo, GENE_COUNT, PROMOTER};
use keegan_core::World;
use serde::Serialize;

/// Un gène lu dans l'ADN (positions en bases).
#[derive(Clone, Debug, Serialize)]
pub struct GeneView {
    /// Début du promoteur.
    pub start: usize,
    /// Début du code du trait (fin du promoteur).
    pub code: usize,
    /// Début du premier codon.
    pub coding: usize,
    /// Fin du gène (après le codon stop), exclue.
    pub end: usize,
    /// Indice du trait ciblé (ordre de `Trait::ALL`).
    pub target: usize,
    pub codons: u32,
    pub weight: u32,
    pub activity: f64,
}

impl From<GeneInfo> for GeneView {
    fn from(g: GeneInfo) -> Self {
        let code = g.start + PROMOTER.len();
        GeneView {
            start: g.start,
            code,
            coding: code + 4,
            end: g.end,
            target: g.target as usize,
            codons: g.codons,
            weight: g.weight,
            activity: g.activity,
        }
    }
}

/// Fiche d'un individu vivant.
#[derive(Clone, Debug, Serialize)]
pub struct Inspection {
    pub id: u64,
    pub parent: Option<u64>,
    pub birth_tick: u64,
    pub age: u32,
    pub species: u32,
    /// ADN en lettres A, C, G, T.
    pub dna: String,
    pub genes: Vec<GeneView>,
    /// Traits exprimés, normalisés.
    pub traits: [f64; GENE_COUNT],
}

/// Fiche de l'individu `id`, s'il est vivant.
pub fn inspect(world: &World, id: u64) -> Option<Inspection> {
    let c = world.creatures().iter().find(|c| c.id == id)?;
    Some(Inspection {
        id,
        parent: c.parent,
        birth_tick: c.birth_tick,
        age: c.age,
        species: c.species,
        dna: c.genome.dna_string(),
        genes: c
            .genome
            .gene_list()
            .into_iter()
            .map(GeneView::from)
            .collect(),
        traits: *c.genome.genes(),
    })
}
