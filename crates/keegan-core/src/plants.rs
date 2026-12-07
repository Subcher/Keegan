//! Végétation : une biomasse par hexagone, à repousse logistique.

use crate::hash::{StateHash, StateHasher};
use crate::hex::HexIndex;
use crate::params::PlantParams;
use crate::planet::Planet;

/// Biomasse végétale de chaque hexagone, en E.
#[derive(Clone, Debug)]
pub struct Vegetation {
    biomass: Vec<f64>,
    /// Capacité de chaque hexagone (`max_biomass × fertilité`), en E. Constante tant que
    /// le climat est fixe.
    capacity: Vec<f64>,
}

impl Vegetation {
    /// Végétation initiale : `initial_fraction` de la capacité partout.
    pub fn new(planet: &Planet, p: &PlantParams) -> Self {
        Self::with_fertility(&planet.fertility, p)
    }

    /// Végétation initiale pour une fertilité donnée.
    pub fn with_fertility(fertility: &[f64], p: &PlantParams) -> Self {
        let capacity: Vec<f64> = fertility.iter().map(|&f| p.max_biomass * f).collect();
        let biomass = capacity.iter().map(|&k| k * p.initial_fraction).collect();
        Vegetation { biomass, capacity }
    }

    /// Met à jour la capacité de chaque hexagone à partir d'une nouvelle fertilité
    /// (changement de climat). La biomasse au-dessus de la nouvelle capacité est perdue.
    pub fn set_fertility(&mut self, fertility: &[f64], p: &PlantParams) {
        for ((k, b), &f) in self
            .capacity
            .iter_mut()
            .zip(self.biomass.iter_mut())
            .zip(fertility.iter())
        {
            *k = p.max_biomass * f;
            if *b > *k {
                *b = *k;
            }
        }
    }

    /// Reconstruit une végétation à partir de ses tableaux (chargement d'une sauvegarde).
    pub fn from_parts(biomass: Vec<f64>, capacity: Vec<f64>) -> Self {
        Vegetation { biomass, capacity }
    }

    /// Capacités de chaque hexagone, en E.
    pub fn capacity_slice(&self) -> &[f64] {
        &self.capacity
    }

    /// Un tick de repousse sur toute la carte :
    /// `b ← b + r · (b + s·K) · (1 − b/K)`, borné dans `[0, K]`.
    ///
    /// Le terme `s·K` (graines) permet à un hexagone entièrement brouté de repartir.
    pub fn grow(&mut self, p: &PlantParams) {
        let r = p.growth_rate;
        let s = p.seed_fraction;
        for (b, &k) in self.biomass.iter_mut().zip(self.capacity.iter()) {
            if k > 0.0 {
                let growth = r * (*b + s * k) * (1.0 - *b / k);
                *b = (*b + growth).clamp(0.0, k);
            }
        }
    }

    /// Retire au plus `amount` de biomasse de l'hexagone `i` ; renvoie la quantité retirée.
    pub fn graze(&mut self, i: HexIndex, amount: f64) -> f64 {
        let b = &mut self.biomass[i as usize];
        let eaten = amount.max(0.0).min(*b);
        *b -= eaten;
        eaten
    }

    #[inline]
    pub fn biomass(&self, i: HexIndex) -> f64 {
        self.biomass[i as usize]
    }

    #[inline]
    pub fn capacity(&self, i: HexIndex) -> f64 {
        self.capacity[i as usize]
    }

    pub fn biomass_slice(&self) -> &[f64] {
        &self.biomass
    }

    /// Biomasse totale, en E (somme dans l'ordre des index).
    pub fn total(&self) -> f64 {
        self.biomass.iter().sum()
    }

    /// Capacité totale, en E.
    pub fn total_capacity(&self) -> f64 {
        self.capacity.iter().sum()
    }
}

impl StateHash for Vegetation {
    fn hash_state(&self, h: &mut StateHasher) {
        self.biomass.hash_state(h);
        self.capacity.hash_state(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;

    fn setup() -> (Planet, PlantParams) {
        let w = WorldParams {
            width: 32,
            height: 20,
            ..WorldParams::default()
        };
        (Planet::generate(4, &w), PlantParams::default())
    }

    #[test]
    fn croissance_vers_la_capacite() {
        let (planet, p) = setup();
        let mut v = Vegetation::new(&planet, &p);
        let first = (0..planet.len() as HexIndex)
            .find(|&i| v.capacity(i) > 1.0)
            .unwrap();
        v.graze(first, f64::MAX);
        assert_eq!(v.biomass(first), 0.0);
        let mut prev = 0.0;
        for _ in 0..2000 {
            v.grow(&p);
            let b = v.biomass(first);
            assert!(b >= prev, "la biomasse ne doit pas décroître sans broutage");
            assert!(b <= v.capacity(first));
            prev = b;
        }
        assert!(prev > 0.99 * v.capacity(first));
    }

    #[test]
    fn ocean_sans_biomasse() {
        let (planet, p) = setup();
        let mut v = Vegetation::new(&planet, &p);
        for _ in 0..10 {
            v.grow(&p);
        }
        for i in 0..planet.len() {
            if !planet.terrain[i].is_passable() {
                assert_eq!(v.biomass(i as HexIndex), 0.0);
            }
        }
    }

    #[test]
    fn broutage_borne() {
        let (planet, p) = setup();
        let mut v = Vegetation::new(&planet, &p);
        let i = (0..planet.len() as HexIndex)
            .find(|&i| v.biomass(i) > 5.0)
            .unwrap();
        let before = v.biomass(i);
        assert_eq!(v.graze(i, 2.0), 2.0);
        assert_eq!(v.graze(i, -1.0), 0.0);
        let rest = v.graze(i, 1e9);
        assert!((rest - (before - 2.0)).abs() < 1e-12);
        assert_eq!(v.biomass(i), 0.0);
    }
}
