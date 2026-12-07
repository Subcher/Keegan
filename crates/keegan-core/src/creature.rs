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
    /// Régime dans `[0, 1]` : 0 herbivore, 1 carnivore.
    pub diet: f64,
    /// Fraction de la réserve maximale donnée à chaque enfant.
    pub repro_investment: f64,
    /// Température préférée, en °C.
    pub temp_pref: f64,
    /// Agressivité dans `[0, 1]` ; la prudence vaut `1 − agressivité`.
    pub aggression: f64,
    /// Camouflage dans `[0, 1]`.
    pub camouflage: f64,
    /// Réserve d'énergie maximale, en E.
    pub energy_capacity: f64,
    /// Efficacité de digestion des plantes : `plant_digestion × (1 − régime)²`.
    pub plant_efficiency: f64,
    /// Efficacité de digestion de la viande : `meat_digestion × régime²`.
    pub meat_efficiency: f64,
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
        let diet = g.get(Trait::Diet);
        let herb = 1.0 - diet;
        Phenotype {
            size,
            speed: lerp(p.speed_min, p.speed_max, g.get(Trait::Speed)),
            vision,
            vision_radius: vision.floor() as u32,
            diet,
            repro_investment: lerp(p.repro_min, p.repro_max, g.get(Trait::Reproduction)),
            temp_pref: lerp(
                p.temp_pref_min,
                p.temp_pref_max,
                g.get(Trait::TemperaturePref),
            ),
            aggression: g.get(Trait::Aggression),
            camouflage: g.get(Trait::Camouflage),
            energy_capacity: p.energy_capacity_per_size * size,
            plant_efficiency: p.plant_digestion * herb * herb,
            meat_efficiency: p.meat_digestion * diet * diet,
        }
    }

    /// Valeur physique d'un trait (pour les statistiques).
    pub fn trait_value(&self, t: Trait) -> f64 {
        match t {
            Trait::Size => self.size,
            Trait::Speed => self.speed,
            Trait::Vision => self.vision,
            Trait::Diet => self.diet,
            Trait::TemperaturePref => self.temp_pref,
            Trait::Reproduction => self.repro_investment,
            Trait::Aggression => self.aggression,
            Trait::Camouflage => self.camouflage,
        }
    }

    /// Vrai si la créature tire plus d'énergie de la viande que des plantes.
    pub fn is_carnivorous(&self) -> bool {
        self.meat_efficiency > self.plant_efficiency
    }

    /// Probabilité qu'un observateur repère cet individu dans son rayon de vision.
    pub fn detection_chance(&self, p: &CreatureParams) -> f64 {
        1.0 - p.camouflage_strength * self.camouflage
    }

    /// Probabilité qu'une attaque de `self` sur `prey` réussisse : dépend des écarts
    /// de taille et de vitesse (normalisés par leur étendue), de l'agressivité du
    /// chasseur et de la prudence de la proie ; bornée par les paramètres.
    pub fn hunt_success(&self, prey: &Phenotype, p: &CreatureParams) -> f64 {
        let size_range = (p.size_max - p.size_min).max(1e-9);
        let speed_range = (p.speed_max - p.speed_min).max(1e-9);
        let mut s = p.hunt_base;
        s += p.hunt_size_weight * (self.size - prey.size) / size_range;
        s += p.hunt_speed_weight * (self.speed - prey.speed) / speed_range;
        // Agressivité du chasseur et prudence de la proie, centrées sur 0.5.
        s += p.hunt_temperament_weight * (self.aggression - 0.5);
        s -= p.hunt_temperament_weight * ((1.0 - prey.aggression) - 0.5);
        s.clamp(p.hunt_success_min, p.hunt_success_max)
    }

    /// Coût d'une tentative d'attaque, en E.
    pub fn attack_cost(&self, p: &CreatureParams) -> f64 {
        p.attack_cost * self.size * (1.0 + p.aggression_risk * self.aggression)
    }

    /// Énergie brute (avant digestion) d'une proie tuée qui avait `energy` en réserve.
    pub fn carcass_value(&self, energy: f64, p: &CreatureParams) -> f64 {
        energy.max(0.0) + p.carcass_per_size * self.size
    }

    /// Coût énergétique permanent d'un tick, hors déplacement, en E :
    /// métabolisme de base (taille^0.75, loi de Kleiber), entretien musculaire
    /// (vitesse² × taille : coût convexe, comme l'énergie cinétique), perception
    /// (vision), camouflage (camouflage² : un camouflage parfait coûte de plus en plus)
    /// et inadéquation climatique (le froid est mieux supporté par les grands).
    pub fn upkeep(&self, local_temp: f64, p: &CreatureParams) -> f64 {
        let basal = p.basal_metabolism * pow_three_quarters(self.size);
        let muscles = p.speed_upkeep * self.speed * self.speed * self.size;
        let perception = p.vision_cost * self.vision;
        let camouflage = p.camouflage_cost * self.camouflage * self.camouflage;
        let diff = local_temp - self.temp_pref;
        let gap = if diff < 0.0 {
            let protection = (1.0 + p.size_cold_resistance * (self.size - 1.0)).max(0.1);
            -diff / protection
        } else {
            diff
        };
        let climate = p.climate_cost * (gap - p.climate_tolerance).max(0.0);
        basal + muscles + perception + camouflage + climate
    }

    /// Coût d'un déplacement d'un hexagone, en E, pour un multiplicateur de terrain donné.
    pub fn move_cost(&self, terrain_factor: f64, p: &CreatureParams) -> f64 {
        p.move_cost * self.size * terrain_factor
    }

    /// Quantité maximale de biomasse broutée en un tick, en E (les carnivores
    /// broutent peu).
    pub fn bite(&self, p: &CreatureParams) -> f64 {
        p.bite_per_size * self.size * (1.0 - self.diet)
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
    Predation,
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
    /// Espèce (identifiant attribué par le recensement ; hérité du parent).
    pub species: u32,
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
        h.write_u32(self.species);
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
        // ... mais résiste mieux au froid.
        let cold = t - 15.0;
        let clim = |ph: &Phenotype| ph.upkeep(cold, &p) - ph.upkeep(ph.temp_pref, &p);
        assert!(clim(&big) < clim(&base));
        // Camouflage : moins repéré, mais coûteux.
        let mut camo = Genome::uniform(0.5);
        camo.set(Trait::Camouflage, 1.0);
        let camo = Phenotype::express(&camo, &p);
        assert!(camo.detection_chance(&p) < base.detection_chance(&p));
        assert!(camo.upkeep(t, &p) > cost);
    }

    #[test]
    fn regime_et_digestion() {
        let p = CreatureParams::default();
        let mut g = Genome::uniform(0.5);
        g.set(Trait::Diet, 0.0);
        let herb = Phenotype::express(&g, &p);
        g.set(Trait::Diet, 1.0);
        let carn = Phenotype::express(&g, &p);
        g.set(Trait::Diet, 0.5);
        let omni = Phenotype::express(&g, &p);
        assert_eq!(herb.plant_efficiency, p.plant_digestion);
        assert_eq!(herb.meat_efficiency, 0.0);
        assert_eq!(carn.meat_efficiency, p.meat_digestion);
        assert_eq!(carn.bite(&p), 0.0);
        assert!(carn.is_carnivorous() && !herb.is_carnivorous());
        // Un généraliste digère mal les deux.
        assert!(omni.plant_efficiency < 0.5 * herb.plant_efficiency);
        assert!(omni.meat_efficiency < 0.5 * carn.meat_efficiency);
    }

    #[test]
    fn chasse() {
        let p = CreatureParams::default();
        let ph = |size: f64, speed: f64, aggr: f64| {
            let mut g = Genome::uniform(0.5);
            g.set(Trait::Size, size);
            g.set(Trait::Speed, speed);
            g.set(Trait::Aggression, aggr);
            Phenotype::express(&g, &p)
        };
        let mid = ph(0.5, 0.5, 0.5);
        let s0 = mid.hunt_success(&mid, &p);
        assert!((s0 - p.hunt_base).abs() < 1e-12);
        // Plus gros, plus rapide, plus agressif : meilleur chasseur.
        assert!(ph(0.9, 0.5, 0.5).hunt_success(&mid, &p) > s0);
        assert!(ph(0.5, 0.9, 0.5).hunt_success(&mid, &p) > s0);
        assert!(ph(0.5, 0.5, 0.9).hunt_success(&mid, &p) > s0);
        // Une proie plus rapide ou plus prudente s'échappe plus souvent.
        assert!(mid.hunt_success(&ph(0.5, 0.9, 0.5), &p) < s0);
        assert!(mid.hunt_success(&ph(0.5, 0.5, 0.1), &p) < s0);
        // Bornes.
        let s = ph(1.0, 1.0, 1.0).hunt_success(&ph(0.0, 0.0, 1.0), &p);
        assert_eq!(s, p.hunt_success_max);
        // L'agressivité coûte.
        assert!(ph(0.5, 0.5, 1.0).attack_cost(&p) > mid.attack_cost(&p));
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
