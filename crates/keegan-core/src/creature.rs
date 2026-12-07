//! Créatures : état individuel, expression du génome (phénotype) et bilan énergétique.

use crate::genome::{Genome, Trait};
use crate::hash::{StateHash, StateHasher};
use crate::hex::HexIndex;
use crate::params::CreatureParams;
use crate::rng::Rng;

/// Identifiant unique d'une créature (jamais réutilisé au cours d'un run).
pub type CreatureId = u64;

/// Valeurs physiques déduites du génome. Entièrement dérivées de [`Genome`] et
/// des paramètres : elles ne font pas partie de l'état haché ou sauvegardé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phenotype {
    /// Taille (1 = référence).
    pub size: f64,
    /// Points de mouvement gagnés par tick.
    pub speed: f64,
    /// Vision continue, en hex (sert au coût).
    pub vision: f64,
    /// Rayon de perception effectif, en hex (partie entière de `vision`).
    pub vision_radius: u32,
    /// Fraction de la réserve maximale donnée à chaque enfant.
    pub repro_investment: f64,
    /// Température préférée, en °C.
    pub temp_pref: f64,
    /// Réserve d'énergie maximale, en E.
    pub energy_capacity: f64,
}

/// `x^0.75` pour `x ≥ 0`, calculé uniquement avec des racines carrées
/// (`x^0.75 = √(x·√x)`), donc exact et identique sur toutes les plateformes.
#[inline]
pub fn pow_three_quarters(x: f64) -> f64 {
    (x * x.sqrt()).sqrt()
}

#[inline]
fn lerp(lo: f64, hi: f64, t: f64) -> f64 {
    lo + (hi - lo) * t
}

/// Valeur normalisée d'une valeur physique sur `[lo, hi]` (inverse de l'expression).
pub fn normalize(lo: f64, hi: f64, v: f64) -> f64 {
    if hi > lo {
        ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

impl Phenotype {
    /// Exprime un génome : interpolation linéaire de chaque gène entre ses bornes.
    pub fn express(g: &Genome, p: &CreatureParams) -> Phenotype {
        let size = lerp(p.size_min, p.size_max, g.get(Trait::Size));
        let vision = lerp(p.vision_min, p.vision_max, g.get(Trait::Vision));
        Phenotype {
            size,
            speed: lerp(p.speed_min, p.speed_max, g.get(Trait::Speed)),
            vision,
            vision_radius: vision.floor() as u32,
            repro_investment: lerp(p.repro_min, p.repro_max, g.get(Trait::Reproduction)),
            temp_pref: lerp(
                p.temp_pref_min,
                p.temp_pref_max,
                g.get(Trait::TemperaturePref),
            ),
            energy_capacity: p.energy_capacity_per_size * size,
        }
    }

    /// Valeur physique d'un trait (pour les statistiques).
    pub fn trait_value(&self, t: Trait) -> f64 {
        match t {
            Trait::Size => self.size,
            Trait::Speed => self.speed,
            Trait::Vision => self.vision,
            Trait::Reproduction => self.repro_investment,
            Trait::TemperaturePref => self.temp_pref,
        }
    }

    /// Coût énergétique permanent d'un tick, hors déplacement, en E :
    /// métabolisme de base (taille^0.75, loi de Kleiber), entretien musculaire
    /// (vitesse × taille), perception (vision) et inadéquation climatique.
    pub fn upkeep(&self, local_temp: f64, p: &CreatureParams) -> f64 {
        let basal = p.basal_metabolism * pow_three_quarters(self.size);
        let muscles = p.speed_upkeep * self.speed * self.size;
        let perception = p.vision_cost * self.vision;
        let gap = (local_temp - self.temp_pref).abs() - p.climate_tolerance;
        let climate = p.climate_cost * gap.max(0.0);
        basal + muscles + perception + climate
    }

    /// Coût d'un déplacement d'un hexagone, en E, pour un multiplicateur de terrain donné.
    pub fn move_cost(&self, terrain_factor: f64, p: &CreatureParams) -> f64 {
        p.move_cost * self.size * terrain_factor
    }

    /// Quantité maximale de biomasse broutée en un tick, en E.
    pub fn bite(&self, p: &CreatureParams) -> f64 {
        p.bite_per_size * self.size
    }

    /// Seuil d'énergie à partir duquel la créature se reproduit, en E.
    pub fn repro_threshold(&self, p: &CreatureParams) -> f64 {
        (p.repro_reserve + self.repro_investment) * self.energy_capacity
    }

    /// Énergie transmise à un enfant, en E.
    pub fn repro_transfer(&self) -> f64 {
        self.repro_investment * self.energy_capacity
    }

    /// Tire l'âge maximal d'un individu, en ticks (au moins 1) :
    /// `base × (1 + effet × (taille − 1)) × (1 ± variation)`.
    pub fn draw_max_age(&self, p: &CreatureParams, rng: &mut Rng) -> u32 {
        let size_factor = 1.0 + p.lifespan_size_effect * (self.size - 1.0);
        let jitter = 1.0 + p.lifespan_variation * (2.0 * rng.next_f64() - 1.0);
        let age = (p.lifespan_base * size_factor * jitter).round();
        age.clamp(1.0, u32::MAX as f64) as u32
    }
}

/// Cause de la mort d'une créature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathCause {
    Starvation,
    OldAge,
}

/// Une créature vivante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Creature {
    pub id: CreatureId,
    /// Identifiant du parent (`None` pour les créatures initiales).
    pub parent: Option<CreatureId>,
    pub birth_tick: u64,
    pub hex: HexIndex,
    /// Réserve d'énergie, en E.
    pub energy: f64,
    /// Âge, en ticks.
    pub age: u32,
    /// Âge auquel la créature meurt de vieillesse, en ticks.
    pub max_age: u32,
    /// Points de mouvement accumulés et non dépensés.
    pub move_points: f64,
    pub genome: Genome,
    /// Phénotype, dérivé du génome (cache).
    pub phenotype: Phenotype,
}

impl StateHash for Creature {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_u64(self.id);
        h.write_u64(self.parent.map_or(u64::MAX, |p| p));
        h.write_u64(self.birth_tick);
        h.write_u32(self.hex);
        h.write_f64(self.energy);
        h.write_u32(self.age);
        h.write_u32(self.max_age);
        h.write_f64(self.move_points);
        self.genome.hash_state(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expression_aux_bornes() {
        let p = CreatureParams::default();
        let lo = Phenotype::express(&Genome::uniform(0.0), &p);
        let hi = Phenotype::express(&Genome::uniform(1.0), &p);
        assert_eq!(lo.size, p.size_min);
        assert_eq!(hi.size, p.size_max);
        assert_eq!(lo.vision_radius, p.vision_min as u32);
        assert_eq!(hi.vision_radius, p.vision_max as u32);
        assert_eq!(hi.temp_pref, p.temp_pref_max);
        assert_eq!(hi.energy_capacity, p.energy_capacity_per_size * p.size_max);
        for t in Trait::ALL {
            let v = lo.trait_value(t);
            assert!(v <= hi.trait_value(t));
        }
    }

    #[test]
    fn chaque_avantage_a_un_cout() {
        let p = CreatureParams::default();
        let base = Phenotype::express(&Genome::uniform(0.5), &p);
        let t = base.temp_pref;
        let cost = base.upkeep(t, &p);
        for trait_ in [Trait::Size, Trait::Speed, Trait::Vision] {
            let mut g = Genome::uniform(0.5);
            g.set(trait_, 0.9);
            let ph = Phenotype::express(&g, &p);
            assert!(ph.upkeep(t, &p) > cost, "{trait_:?} devrait coûter plus");
        }
        // Climat : coût nul dans la tolérance, croissant au-delà.
        assert_eq!(base.upkeep(t + p.climate_tolerance, &p), cost);
        assert!(base.upkeep(t + 10.0, &p) > cost);
        assert!(base.upkeep(t - 10.0, &p) > cost);
        // Taille : déplacement plus cher, bouchée plus grosse.
        let mut big = Genome::uniform(0.5);
        big.set(Trait::Size, 1.0);
        let big = Phenotype::express(&big, &p);
        assert!(big.move_cost(1.0, &p) > base.move_cost(1.0, &p));
        assert!(big.bite(&p) > base.bite(&p));
    }

    #[test]
    fn reproduction_coherente() {
        let p = CreatureParams::default();
        for v in [0.0, 0.5, 1.0] {
            let ph = Phenotype::express(&Genome::uniform(v), &p);
            assert!(ph.repro_threshold(&p) <= ph.energy_capacity);
            // Après une naissance, le parent garde au moins sa réserve, surcoût compris.
            let after = ph.repro_threshold(&p) - ph.repro_transfer() * (1.0 + p.birth_overhead);
            assert!(after > 0.0);
        }
    }

    #[test]
    fn puissance_trois_quarts() {
        assert_eq!(pow_three_quarters(0.0), 0.0);
        assert_eq!(pow_three_quarters(1.0), 1.0);
        assert_eq!(pow_three_quarters(16.0), 8.0);
        for i in 1..100 {
            let x = i as f64 * 0.05;
            let y = pow_three_quarters(x);
            // y⁴ = x³
            assert!((y * y * y * y - x * x * x).abs() < 1e-12 * (1.0 + x * x * x));
        }
    }

    #[test]
    fn age_maximal() {
        let p = CreatureParams::default();
        let mut rng = Rng::new(1);
        let small = Phenotype::express(&Genome::uniform(0.0), &p);
        let big = Phenotype::express(&Genome::uniform(1.0), &p);
        let mut s_sum = 0u64;
        let mut b_sum = 0u64;
        for _ in 0..1000 {
            let s = small.draw_max_age(&p, &mut rng);
            let b = big.draw_max_age(&p, &mut rng);
            assert!(s >= 1);
            s_sum += s as u64;
            b_sum += b as u64;
        }
        assert!(b_sum > s_sum, "les grands vivent plus longtemps");
    }
}
