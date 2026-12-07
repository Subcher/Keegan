//! Génome : une séquence d'ADN, transcrite à la naissance en `GENE_COUNT` traits
//! normalisés dans `[0, 1]`.
//!
//! # ADN
//!
//! Suite de bases A, C, G, T (codées 0, 1, 2, 3). Les gènes y sont repérés par
//! lecture, comme dans le vivant :
//!
//! 1. **Promoteur** : le motif `TATAAA`, reconnu avec au plus
//!    [`PROMOTER_MAX_MISMATCH`] base différente (un promoteur supporte donc une
//!    mutation sans s'éteindre).
//! 2. **Code du trait** : les 4 bases suivantes désignent le trait contrôlé. Les 8
//!    codes ([`TRAIT_CODES`]) diffèrent deux à deux d'au moins 3 bases, et un code
//!    est reconnu avec au plus une base différente : une seule substitution ne
//!    change jamais le trait ciblé. Sinon, le promoteur est ignoré.
//! 3. **Codons** : triplets lus à partir de là jusqu'à un **codon stop** (`TAA`,
//!    `TAG`, `TGA`). Chaque codon apporte un poids de 0 à 3 qui dépend de ses deux
//!    premières bases ([`codon_weight`]) : la troisième est sans effet (mutations
//!    synonymes). Un gène sans stop dans les [`MAX_CODONS`] premiers codons n'est
//!    pas fonctionnel (typiquement après un décalage du cadre de lecture).
//! 4. **Activité** du gène : somme des poids, rapportée à celle d'un gène de
//!    [`REFERENCE_CODONS`] codons de poids maximal, plafonnée à 1.
//!
//! La lecture reprend après le stop : les gènes ne se chevauchent pas. Plusieurs
//! gènes d'un même trait s'additionnent avec saturation (effet de dose) :
//! `valeur = 1 − Π (1 − activitéᵢ)`. Un trait sans gène vaut 0.
//!
//! # Mutations
//!
//! À chaque naissance l'ADN de l'enfant est une copie de celui du parent avec
//! (taux dans [`MutationRates`]) des substitutions de bases, des insertions ou
//! délétions d'une base (qui décalent le cadre de lecture), la duplication d'un
//! segment (copie en tandem, qui peut dupliquer un gène) et la perte d'un segment.
//!
//! Tout est calculé en entiers puis en opérations flottantes exactes : la
//! transcription est identique sur toutes les plateformes. Le reste du moteur ne
//! voit que les traits exprimés ([`Genome::genes`]).

use std::sync::Arc;

use crate::hash::{StateHash, StateHasher};
use crate::rng::Rng;

/// Nombre de traits exprimés.
pub const GENE_COUNT: usize = 8;

/// Les traits exprimés par le génome, dans l'ordre des codes de trait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(usize)]
pub enum Trait {
    /// Taille : réserve et durée de vie, contre métabolisme et coûts de déplacement.
    Size = 0,
    /// Vitesse : points de mouvement par tick, contre un coût d'entretien.
    Speed = 1,
    /// Vision : rayon de perception, contre un coût permanent.
    Vision = 2,
    /// Régime : 0 herbivore, 1 carnivore. Un généraliste digère mal les deux.
    Diet = 3,
    /// Température préférée.
    TemperaturePref = 4,
    /// Investissement reproductif : énergie donnée à chaque enfant.
    Reproduction = 5,
    /// Agressivité (1) ou prudence (0) : meilleure chasse ou meilleure fuite.
    Aggression = 6,
    /// Camouflage : moins souvent repéré, contre un coût permanent.
    Camouflage = 7,
}

impl Trait {
    pub const ALL: [Trait; GENE_COUNT] = [
        Trait::Size,
        Trait::Speed,
        Trait::Vision,
        Trait::Diet,
        Trait::TemperaturePref,
        Trait::Reproduction,
        Trait::Aggression,
        Trait::Camouflage,
    ];

    /// Nom court, pour l'affichage.
    pub fn name(self) -> &'static str {
        match self {
            Trait::Size => "taille",
            Trait::Speed => "vitesse",
            Trait::Vision => "vision",
            Trait::Diet => "régime",
            Trait::TemperaturePref => "temp",
            Trait::Reproduction => "repro",
            Trait::Aggression => "agress",
            Trait::Camouflage => "camoufl",
        }
    }
}

/// Bases.
pub const A: u8 = 0;
pub const C: u8 = 1;
pub const G: u8 = 2;
pub const T: u8 = 3;

/// Motif du promoteur.
pub const PROMOTER: [u8; 6] = [T, A, T, A, A, A];
/// Nombre de bases du promoteur qui peuvent différer du motif.
pub const PROMOTER_MAX_MISMATCH: u32 = 1;
/// Nombre de codons d'un gène de référence : à poids maximal, son activité vaut 1.
pub const REFERENCE_CODONS: u32 = 12;
/// Poids maximal d'un codon.
pub const MAX_WEIGHT: u32 = 3;
/// Au-delà de ce nombre de codons sans stop, le gène n'est pas fonctionnel.
pub const MAX_CODONS: usize = 24;
/// Longueur minimale et maximale (en bases) d'un segment dupliqué ou perdu.
pub const SEGMENT_MIN: usize = 6;
pub const SEGMENT_MAX: usize = 120;

/// Poids d'un codon selon ses deux premières bases (lignes : 1re base A C G T ;
/// colonnes : 2e base A C G T). Une mutation de la 1re ou de la 2e base change le
/// poids d'au plus 2.
const WEIGHTS: [[u8; 4]; 4] = [[0, 1, 2, 1], [1, 2, 3, 2], [2, 3, 2, 1], [1, 2, 1, 0]];

/// Lettre d'une base.
pub fn base_char(b: u8) -> char {
    ['A', 'C', 'G', 'T'][(b & 3) as usize]
}

/// Vrai si le codon est un stop (`TAA`, `TAG`, `TGA`).
#[inline]
pub fn is_stop(c: [u8; 3]) -> bool {
    matches!(c, [T, A, A] | [T, A, G] | [T, G, A])
}

/// Poids d'un codon (0 à [`MAX_WEIGHT`]).
#[inline]
pub fn codon_weight(c: [u8; 3]) -> u32 {
    WEIGHTS[(c[0] & 3) as usize][(c[1] & 3) as usize] as u32
}

/// Codes des traits, dans l'ordre de [`Trait::ALL`] : mots `(a, b, a+b, a+2b)`
/// modulo 3 du tétracode, sur l'alphabet A, C, G. Distance minimale 3.
pub const TRAIT_CODES: [[u8; 4]; GENE_COUNT] = {
    let mut codes = [[0u8; 4]; GENE_COUNT];
    let mut k = 0;
    while k < GENE_COUNT {
        let a = (k / 3) as u8;
        let b = (k % 3) as u8;
        codes[k] = [a, b, (a + b) % 3, (a + 2 * b) % 3];
        k += 1;
    }
    codes
};

/// Trait désigné par un code de 4 bases (au plus une base différente), ou `None`.
#[inline]
pub fn trait_of_code(code: &[u8]) -> Option<Trait> {
    for (k, w) in TRAIT_CODES.iter().enumerate() {
        let mut m = 0;
        for i in 0..4 {
            m += (code[i] != w[i]) as u32;
        }
        if m <= 1 {
            return Some(Trait::ALL[k]);
        }
    }
    None
}

#[inline]
fn promoter_mismatches(w: &[u8]) -> u32 {
    let mut m = 0;
    for k in 0..PROMOTER.len() {
        m += (w[k] != PROMOTER[k]) as u32;
    }
    m
}

/// Un gène trouvé à la transcription.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneInfo {
    /// Position du promoteur.
    pub start: usize,
    /// Fin du gène (après le codon stop), exclue.
    pub end: usize,
    pub target: Trait,
    /// Nombre de codons lus (stop non compris).
    pub codons: u32,
    /// Somme des poids des codons.
    pub weight: u32,
    /// Activité dans `[0, 1]`.
    pub activity: f64,
}

/// Lit l'ADN et appelle `f` pour chaque gène fonctionnel, dans l'ordre.
pub fn scan_genes(dna: &[u8], mut f: impl FnMut(GeneInfo)) {
    let p_len = PROMOTER.len();
    let full = (REFERENCE_CODONS * MAX_WEIGHT) as f64;
    let mut pos = 0;
    while pos + p_len + 4 <= dna.len() {
        if promoter_mismatches(&dna[pos..pos + p_len]) > PROMOTER_MAX_MISMATCH {
            pos += 1;
            continue;
        }
        let Some(target) = trait_of_code(&dna[pos + p_len..pos + p_len + 4]) else {
            pos += 1;
            continue;
        };
        let mut p = pos + p_len + 4;
        let mut codons = 0u32;
        let mut weight = 0u32;
        let mut end = None;
        while p + 3 <= dna.len() && (codons as usize) <= MAX_CODONS {
            let c = [dna[p], dna[p + 1], dna[p + 2]];
            p += 3;
            if is_stop(c) {
                end = Some(p);
                break;
            }
            codons += 1;
            weight += codon_weight(c);
        }
        match end {
            Some(end) if codons as usize <= MAX_CODONS => {
                f(GeneInfo {
                    start: pos,
                    end,
                    target,
                    codons,
                    weight,
                    activity: (weight as f64 / full).min(1.0),
                });
                pos = end;
            }
            _ => pos += 1,
        }
    }
}

/// Traits exprimés par un ADN.
pub fn transcribe(dna: &[u8]) -> [f64; GENE_COUNT] {
    // Produit des (1 − activité) par trait : valeur = 1 − produit.
    // Un seul gène : son activité, exactement.
    let mut out = [0.0f64; GENE_COUNT];
    let mut rest = [1.0f64; GENE_COUNT];
    let mut count = [0u32; GENE_COUNT];
    scan_genes(dna, |g| {
        let k = g.target as usize;
        out[k] = g.activity;
        rest[k] *= 1.0 - g.activity;
        count[k] += 1;
    });
    for k in 0..GENE_COUNT {
        if count[k] > 1 {
            out[k] = 1.0 - rest[k];
        }
    }
    out
}

/// Écrit un gène canonique : promoteur, code, [`REFERENCE_CODONS`] codons dont la
/// somme des poids vaut `round(v × 36)`, double stop. Les codons n'utilisent pas
/// la base T : ni stop ni promoteur parasite à l'intérieur.
fn push_canonical_gene(out: &mut Vec<u8>, t: Trait, v: f64) {
    out.extend_from_slice(&PROMOTER);
    out.extend_from_slice(&TRAIT_CODES[t as usize]);
    let total = (v.clamp(0.0, 1.0) * (REFERENCE_CODONS * MAX_WEIGHT) as f64).round() as u32;
    let n = REFERENCE_CODONS;
    for i in 0..n {
        let w = total / n + u32::from(i < total % n);
        // Deux variantes par poids, pour une séquence moins monotone. 3e base C :
        // aucune substitution unique ne crée un stop.
        let alt = (i + t as u32).is_multiple_of(2);
        let (b1, b2) = match (w, alt) {
            (0, _) => (A, A),
            (1, true) => (A, C),
            (1, false) => (C, A),
            (2, true) => (C, C),
            (2, false) => (G, A),
            (_, true) => (C, G),
            (_, false) => (G, C),
        };
        out.extend_from_slice(&[b1, b2, C]);
    }
    out.extend_from_slice(&[T, A, A, T, G, A]);
}

/// Espaceur entre gènes (sans T, donc sans promoteur ni stop).
const SPACER: [u8; 4] = [G, C, G, C];

/// ADN canonique qui exprime `genes` (au pas de 1/36 près) : un gène par trait,
/// dans l'ordre des traits, séparés par des espaceurs.
pub fn synthesize(genes: &[f64; GENE_COUNT]) -> Vec<u8> {
    let mut out = Vec::with_capacity(GENE_COUNT * 56 + 4);
    for t in Trait::ALL {
        out.extend_from_slice(&SPACER);
        push_canonical_gene(&mut out, t, genes[t as usize]);
    }
    out.extend_from_slice(&SPACER);
    out
}

/// Taux de mutation appliqués à chaque naissance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MutationRates {
    /// Probabilité, par base, d'être remplacée par une autre base.
    pub substitution: f64,
    /// Probabilité, par base, d'une insertion ou d'une délétion d'une base (moitié-moitié).
    pub indel: f64,
    /// Probabilité, par naissance, de la duplication d'un segment.
    pub duplication: f64,
    /// Probabilité, par naissance, de la perte d'un segment.
    pub deletion: f64,
    /// Longueur maximale de l'ADN, en bases : au-delà, insertions et duplications
    /// sont refusées.
    pub max_length: usize,
}

impl MutationRates {
    pub const NONE: MutationRates = MutationRates {
        substitution: 0.0,
        indel: 0.0,
        duplication: 0.0,
        deletion: 0.0,
        max_length: usize::MAX,
    };
}

/// Génome : l'ADN et les traits qu'il exprime (calculés une fois, à la création).
#[derive(Clone, Debug, PartialEq)]
pub struct Genome {
    genes: [f64; GENE_COUNT],
    dna: Arc<[u8]>,
}

impl Genome {
    /// Génome à partir d'un ADN (bases 0 à 3).
    pub fn from_dna(dna: Vec<u8>) -> Self {
        let dna: Vec<u8> = dna.into_iter().map(|b| b & 3).collect();
        Genome {
            genes: transcribe(&dna),
            dna: dna.into(),
        }
    }

    /// Génome canonique exprimant `genes` (bornés dans `[0, 1]`, au pas de 1/36).
    pub fn from_genes(genes: [f64; GENE_COUNT]) -> Self {
        Genome::from_dna(synthesize(&genes))
    }

    /// Génome canonique dont tous les traits valent `v`.
    pub fn uniform(v: f64) -> Self {
        Genome::from_genes([v; GENE_COUNT])
    }

    #[inline]
    pub fn get(&self, t: Trait) -> f64 {
        self.genes[t as usize]
    }

    /// Remplace le génome par le génome canonique où le trait `t` vaut `v` et les
    /// autres gardent leur valeur exprimée. L'ADN est réécrit : à n'utiliser que
    /// pour les fondateurs et les tests.
    pub fn set(&mut self, t: Trait, v: f64) {
        let mut g = self.genes;
        g[t as usize] = v;
        *self = Genome::from_genes(g);
    }

    /// Traits exprimés.
    pub fn genes(&self) -> &[f64; GENE_COUNT] {
        &self.genes
    }

    /// ADN (bases 0 à 3).
    pub fn dna(&self) -> &[u8] {
        &self.dna
    }

    /// ADN en lettres.
    pub fn dna_string(&self) -> String {
        self.dna.iter().map(|&b| base_char(b)).collect()
    }

    /// Gènes fonctionnels de l'ADN.
    pub fn gene_list(&self) -> Vec<GeneInfo> {
        let mut v = Vec::new();
        scan_genes(&self.dna, |g| v.push(g));
        v
    }

    /// Copie mutée de l'ADN, transcrite.
    pub fn mutated(&self, rng: &mut Rng, m: &MutationRates) -> Genome {
        // Seuils sur 16 bits : 4 tirages par entier de 64 bits.
        let to16 = |p: f64| (p.clamp(0.0, 1.0) * 65536.0).round() as u32;
        let sub = to16(m.substitution);
        let indel = sub + to16(m.indel);
        let src = &self.dna;
        let mut out = Vec::with_capacity(src.len() + 16);
        if indel > 0 {
            let mut bits = 0u64;
            let mut left = 0;
            for &b in src.iter() {
                if left == 0 {
                    bits = rng.next_u64();
                    left = 4;
                }
                let u = (bits & 0xffff) as u32;
                bits >>= 16;
                left -= 1;
                if u < sub {
                    out.push((b + 1 + rng.below(3) as u8) & 3);
                } else if u < indel {
                    let r = rng.next_u64();
                    if r & 1 == 0 {
                        // Délétion : la base n'est pas copiée.
                    } else {
                        out.push(b);
                        if src.len() < m.max_length {
                            out.push(((r >> 1) & 3) as u8);
                        }
                    }
                } else {
                    out.push(b);
                }
            }
        } else {
            out.extend_from_slice(src);
        }
        if m.duplication > 0.0 && rng.chance(m.duplication) && !out.is_empty() {
            let (start, len) = segment(rng, out.len());
            if out.len() + len <= m.max_length {
                let copy = out[start..start + len].to_vec();
                out.splice(start + len..start + len, copy);
            }
        }
        if m.deletion > 0.0 && rng.chance(m.deletion) && !out.is_empty() {
            let (start, len) = segment(rng, out.len());
            out.drain(start..start + len);
        }
        Genome::from_dna(out)
    }

    /// Distance génétique dans `[0, 1]` : moyenne quadratique des écarts des traits
    /// exprimés.
    pub fn distance(&self, other: &Genome) -> f64 {
        let mut s = 0.0;
        for i in 0..GENE_COUNT {
            let d = self.genes[i] - other.genes[i];
            s += d * d;
        }
        (s / GENE_COUNT as f64).sqrt()
    }
}

/// Segment aléatoire `(début, longueur)` d'une séquence de longueur `n > 0`.
fn segment(rng: &mut Rng, n: usize) -> (usize, usize) {
    let len = (SEGMENT_MIN + rng.below((SEGMENT_MAX - SEGMENT_MIN + 1) as u64) as usize).min(n);
    let start = rng.below((n - len + 1) as u64) as usize;
    (start, len)
}

/// Empaquette des bases, 4 par octet (première base dans les bits de poids faible).
pub fn pack_bases(dna: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; dna.len().div_ceil(4)];
    for (i, &b) in dna.iter().enumerate() {
        out[i / 4] |= (b & 3) << (2 * (i % 4));
    }
    out
}

/// Inverse de [`pack_bases`].
pub fn unpack_bases(packed: &[u8], n: usize) -> Vec<u8> {
    (0..n)
        .map(|i| (packed[i / 4] >> (2 * (i % 4))) & 3)
        .collect()
}

impl StateHash for Genome {
    fn hash_state(&self, h: &mut StateHasher) {
        for &g in &self.genes {
            h.write_f64(g);
        }
        h.write_u64(self.dna.len() as u64);
        h.write_bytes(&pack_bases(&self.dna));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: MutationRates = MutationRates {
        substitution: 0.01,
        indel: 0.001,
        duplication: 0.02,
        deletion: 0.02,
        max_length: 2000,
    };

    #[test]
    fn synthese_et_transcription() {
        let g = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let genome = Genome::from_genes(g);
        assert_eq!(genome.gene_list().len(), GENE_COUNT);
        for (x, v) in genome.genes().iter().zip(g) {
            assert!((x - v).abs() <= 0.5 / 36.0 + 1e-12);
        }
        // Valeurs exactement représentables : aller-retour exact.
        for q in 0..=36 {
            let v = q as f64 / 36.0;
            let genome = Genome::uniform(v);
            for &x in genome.genes() {
                assert_eq!(x, v);
            }
        }
    }

    #[test]
    fn mutation_nulle() {
        let mut r = Rng::new(2);
        let g = Genome::from_genes([0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        assert_eq!(g.mutated(&mut r, &MutationRates::NONE), g);
    }

    #[test]
    fn mutation_deterministe_et_bornee() {
        let mut r1 = Rng::new(1);
        let mut r2 = Rng::new(1);
        let mut g = Genome::uniform(0.5);
        let mut g2 = g.clone();
        for _ in 0..2000 {
            g = g.mutated(&mut r1, &RATES);
            g2 = g2.mutated(&mut r2, &RATES);
            assert!(g.dna().len() <= RATES.max_length);
            for &x in g.genes() {
                assert!((0.0..=1.0).contains(&x));
            }
        }
        assert_eq!(g, g2);
    }

    #[test]
    fn troisieme_base_synonyme() {
        let g = Genome::uniform(0.5);
        let first = g.gene_list()[0];
        let mut dna = g.dna().to_vec();
        // 3e base du premier codon du premier gène.
        let p = first.start + PROMOTER.len() + 4 + 2;
        dna[p] = (dna[p] + 1) % 3;
        assert_eq!(Genome::from_dna(dna).genes(), g.genes());
    }

    #[test]
    fn promoteur_tolerant_a_une_mutation() {
        let g = Genome::uniform(0.5);
        let start = g.gene_list()[0].start;
        let mut dna = g.dna().to_vec();
        dna[start + 1] = C;
        assert_eq!(Genome::from_dna(dna.clone()).genes(), g.genes());
        dna[start + 3] = C;
        let broken = Genome::from_dna(dna);
        assert_eq!(broken.get(Trait::Size), 0.0);
        assert_eq!(broken.get(Trait::Speed), 0.5);
    }

    #[test]
    fn codes_des_traits() {
        for (i, a) in TRAIT_CODES.iter().enumerate() {
            assert_eq!(trait_of_code(a), Some(Trait::ALL[i]));
            for b in &TRAIT_CODES[i + 1..] {
                let d = (0..4).filter(|&k| a[k] != b[k]).count();
                assert!(d >= 3);
            }
            // Toute substitution unique garde le trait.
            for k in 0..4 {
                for x in 0..4u8 {
                    let mut m = *a;
                    m[k] = x;
                    assert_eq!(trait_of_code(&m), Some(Trait::ALL[i]));
                }
            }
        }
    }

    #[test]
    fn decalage_du_cadre() {
        // Une délétion dans un gène décale la lecture : le gène change ou disparaît.
        let g = Genome::uniform(0.5);
        let first = g.gene_list()[0];
        let mut dna = g.dna().to_vec();
        dna.remove(first.start + PROMOTER.len() + 4 + 4);
        let m = Genome::from_dna(dna);
        assert_ne!(m.get(Trait::Size), 0.5);
    }

    #[test]
    fn duplication_effet_de_dose() {
        let g = Genome::uniform(0.5);
        let first = g.gene_list()[0];
        let mut dna = g.dna().to_vec();
        let copy = dna[first.start..first.end].to_vec();
        dna.splice(first.end..first.end, copy);
        let d = Genome::from_dna(dna);
        assert_eq!(d.get(Trait::Size), 0.75);
        assert_eq!(d.get(Trait::Speed), 0.5);
    }

    #[test]
    fn mutation_sans_derive_forte() {
        // Peu de mutations à gros effet : la plupart des enfants restent proches.
        let mut r = Rng::new(3);
        let rates = crate::params::CreatureParams::default().mutation_rates();
        let g = Genome::uniform(0.5);
        let n = 5000;
        let mut close = 0;
        for _ in 0..n {
            let m = g.mutated(&mut r, &rates);
            if (0..GENE_COUNT).all(|k| (m.genes()[k] - g.genes()[k]).abs() < 0.12) {
                close += 1;
            }
        }
        assert!(close > n * 9 / 10, "{close}");
    }

    /// Diagnostic (`cargo test -p keegan-core effets -- --ignored --nocapture`) :
    /// répartition de l'effet maximal sur un trait, par type de mutation, avec les
    /// taux par défaut.
    #[test]
    #[ignore]
    fn effets_des_mutations() {
        let mut r = Rng::new(3);
        let base = crate::params::CreatureParams::default().mutation_rates();
        let only = |s, i, d, l| MutationRates {
            substitution: if s { base.substitution } else { 0.0 },
            indel: if i { base.indel } else { 0.0 },
            duplication: if d { base.duplication } else { 0.0 },
            deletion: if l { base.deletion } else { 0.0 },
            ..base
        };
        let g = Genome::from_genes([0.2, 0.4, 0.5, 0.1, 0.6, 0.5, 0.3, 0.4]);
        let n = 20_000;
        println!("effet maximal : 0 / <0,03 / <0,06 / <0,12 / <0,3 / ≥0,3 (sur {n} naissances)");
        for (name, rates) in [
            ("toutes", base),
            ("substitutions", only(true, false, false, false)),
            ("indels", only(false, true, false, false)),
            ("duplications", only(false, false, true, false)),
            ("pertes", only(false, false, false, true)),
        ] {
            let mut hist = [0u32; 6];
            for _ in 0..n {
                let m = g.mutated(&mut r, &rates);
                let d = (0..GENE_COUNT)
                    .map(|k| (m.genes()[k] - g.genes()[k]).abs())
                    .fold(0.0, f64::max);
                let b = [0.0, 0.03, 0.06, 0.12, 0.3]
                    .iter()
                    .filter(|&&t| d > t || (t == 0.0 && d > 0.0))
                    .count();
                hist[b] += 1;
            }
            println!("{name:>14} : {hist:?}");
        }
    }

    #[test]
    fn empaquetage() {
        let dna: Vec<u8> = (0..37u32).map(|i| ((i * 7) % 4) as u8).collect();
        assert_eq!(unpack_bases(&pack_bases(&dna), dna.len()), dna);
    }

    #[test]
    fn distance() {
        let a = Genome::uniform(0.0);
        let b = Genome::uniform(1.0);
        assert_eq!(a.distance(&a), 0.0);
        assert_eq!(a.distance(&b), 1.0);
        let mut c = a.clone();
        c.set(Trait::Vision, 1.0);
        assert!((a.distance(&c) - (1.0 / GENE_COUNT as f64).sqrt()).abs() < 1e-15);
        assert_eq!(a.distance(&c), c.distance(&a));
    }
}
