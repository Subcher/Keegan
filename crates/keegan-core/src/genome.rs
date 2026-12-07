//! Génome : un vecteur de gènes de taille fixe, chacun normalisé dans `[0, 1]`.
//!
//! Le génome ne connaît pas la signification physique des traits : l'expression
//! en valeurs physiques (phénotype) est faite dans [`crate::creature`]. On peut
//! ainsi étendre ou remplacer le génome sans toucher au reste du moteur.

use crate::hash::{StateHash, StateHasher};
use crate::rng::Rng;

/// Nombre de gènes.
pub const GENE_COUNT: usize = 8;

/// Les traits portés par le génome, dans l'ordre des gènes.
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

/// Génome à `GENE_COUNT` gènes normalisés.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Genome {
    genes: [f64; GENE_COUNT],
}

/// Ramène une valeur dans `[0, 1]` par réflexion sur les bornes, puis par
/// troncature si l'écart dépasse 1. La réflexion évite l'accumulation artificielle
/// de génomes exactement sur les bornes.
#[inline]
fn reflect_unit(v: f64) -> f64 {
    let v = if v < 0.0 {
        -v
    } else if v > 1.0 {
        2.0 - v
    } else {
        v
    };
    v.clamp(0.0, 1.0)
}

impl Genome {
    /// Génome dont tous les gènes valent `v` (borné dans `[0, 1]`).
    pub fn uniform(v: f64) -> Self {
        Genome {
            genes: [v.clamp(0.0, 1.0); GENE_COUNT],
        }
    }

    /// Génome à partir de gènes explicites (bornés dans `[0, 1]`).
    pub fn from_genes(genes: [f64; GENE_COUNT]) -> Self {
        let mut g = Genome { genes };
        for x in &mut g.genes {
            *x = x.clamp(0.0, 1.0);
        }
        g
    }

    #[inline]
    pub fn get(&self, t: Trait) -> f64 {
        self.genes[t as usize]
    }

    pub fn set(&mut self, t: Trait, v: f64) {
        self.genes[t as usize] = v.clamp(0.0, 1.0);
    }

    pub fn genes(&self) -> &[f64; GENE_COUNT] {
        &self.genes
    }

    /// Copie mutée : chaque gène reçoit un bruit d'écart-type `sigma`
    /// (loi normale approchée), puis est réfléchi dans `[0, 1]`.
    pub fn mutated(&self, rng: &mut Rng, sigma: f64) -> Genome {
        let mut g = *self;
        for x in &mut g.genes {
            *x = reflect_unit(*x + sigma * rng.normal_approx());
        }
        g
    }

    /// Distance génétique dans `[0, 1]` : moyenne quadratique des écarts de gènes.
    pub fn distance(&self, other: &Genome) -> f64 {
        let mut s = 0.0;
        for i in 0..GENE_COUNT {
            let d = self.genes[i] - other.genes[i];
            s += d * d;
        }
        (s / GENE_COUNT as f64).sqrt()
    }
}

impl StateHash for Genome {
    fn hash_state(&self, h: &mut StateHasher) {
        for &g in &self.genes {
            h.write_f64(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutation_bornee_et_deterministe() {
        let mut r1 = Rng::new(1);
        let mut r2 = Rng::new(1);
        let mut g = Genome::uniform(0.98);
        let mut g2 = g;
        for _ in 0..1000 {
            g = g.mutated(&mut r1, 0.1);
            g2 = g2.mutated(&mut r2, 0.1);
            for &x in g.genes() {
                assert!((0.0..=1.0).contains(&x));
            }
        }
        assert_eq!(g, g2);
    }

    #[test]
    fn mutation_nulle() {
        let mut r = Rng::new(2);
        let g = Genome::from_genes([0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        assert_eq!(g.mutated(&mut r, 0.0), g);
    }

    #[test]
    fn mutation_sans_derive_systematique() {
        // Au milieu de l'intervalle, la mutation ne doit pas pousser dans une direction.
        let mut r = Rng::new(3);
        let g = Genome::uniform(0.5);
        let n = 20_000;
        let mut mean = 0.0;
        for _ in 0..n {
            mean += g.mutated(&mut r, 0.05).get(Trait::Size);
        }
        mean /= n as f64;
        assert!((mean - 0.5).abs() < 0.002, "moyenne {mean}");
    }

    #[test]
    fn distance() {
        let a = Genome::uniform(0.0);
        let b = Genome::uniform(1.0);
        assert_eq!(a.distance(&a), 0.0);
        assert_eq!(a.distance(&b), 1.0);
        let mut c = a;
        c.set(Trait::Vision, 1.0);
        assert!((a.distance(&c) - (1.0 / GENE_COUNT as f64).sqrt()).abs() < 1e-15);
        assert_eq!(a.distance(&c), c.distance(&a));
    }

    #[test]
    fn reflexion() {
        assert_eq!(reflect_unit(-0.1), 0.1);
        assert!((reflect_unit(1.2) - 0.8).abs() < 1e-15);
        assert_eq!(reflect_unit(3.0), 0.0);
        assert_eq!(reflect_unit(-3.0), 1.0);
    }
}
