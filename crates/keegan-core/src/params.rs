//! Paramètres de simulation, avec leurs valeurs par défaut documentées.
//!
//! Unités :
//! - **tick** : pas de temps élémentaire de la simulation ;
//! - **E** : unité d'énergie (la biomasse végétale est aussi comptée en E) ;
//! - **°C** : température ;
//! - **hex** : distance en hexagones ;
//! - les grandeurs « normalisées » sont sans unité, dans `[0, 1]`.
//!
//! Les valeurs par défaut sont des points de départ calibrés à l'étape 1
//! (herbivores seuls, climat fixe) ; elles seront revues à l'étape 2.

/// Ensemble des paramètres d'un run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimParams {
    pub world: WorldParams,
    pub plants: PlantParams,
    pub creatures: CreatureParams,
    pub behavior: BehaviorParams,
}

/// Paramètres de la planète (relief et climat fixe).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldParams {
    /// Largeur de la carte, en hexagones. Défaut : 128. Au moins 16.
    pub width: u32,
    /// Hauteur de la carte (du pôle nord au pôle sud), en hexagones. Défaut : 80. Au moins 8.
    pub height: u32,
    /// Bouclage horizontal (la carte est un cylindre). Défaut : `true`.
    pub wrap_x: bool,
    /// Fraction de la surface couverte par l'océan, normalisée. Défaut : 0.40.
    /// Le niveau de la mer est le quantile correspondant de l'altitude brute.
    pub ocean_fraction: f64,
    /// Altitude (normalisée au-dessus du niveau de la mer) à partir de laquelle un
    /// hexagone est une montagne. Défaut : 0.60.
    pub mountain_altitude: f64,
    /// Nombre de cellules du bruit de relief sur la largeur de la carte : plus il est
    /// grand, plus les continents sont petits et nombreux. Défaut : 4.
    pub relief_cells: u32,
    /// Nombre d'octaves du bruit de relief et d'humidité. Défaut : 5.
    pub noise_octaves: u32,
    /// Température au niveau de la mer à l'équateur, en °C. Défaut : 30.
    pub temp_equator: f64,
    /// Température au niveau de la mer aux pôles, en °C. Défaut : −20.
    pub temp_pole: f64,
    /// Baisse de température entre le niveau de la mer et l'altitude maximale, en °C.
    /// Défaut : 25.
    pub temp_lapse: f64,
    /// Amplitude de la variation locale aléatoire de température, en °C (±). Défaut : 4.
    pub temp_noise: f64,
    /// Distance à l'océan, en hex, au-delà de laquelle l'influence de la mer sur
    /// l'humidité disparaît. Défaut : 8.
    pub coast_humidity_range: f64,
    /// Part de l'humidité qui vient de la proximité de l'océan (le reste vient du
    /// bruit), normalisée. Défaut : 0.5.
    pub coast_humidity_weight: f64,
    /// Température optimale pour la croissance des plantes, en °C. Défaut : 22.
    pub fertility_temp_optimum: f64,
    /// Écart à l'optimum, en °C, pour lequel la fertilité thermique tombe à zéro.
    /// Défaut : 32.
    pub fertility_temp_range: f64,
    /// Perte de fertilité à l'altitude maximale, normalisée. Défaut : 0.6.
    pub fertility_altitude_loss: f64,
}

/// Paramètres de la végétation (une biomasse par hexagone).
#[derive(Clone, Debug, PartialEq)]
pub struct PlantParams {
    /// Biomasse maximale d'un hexagone de fertilité 1, en E. La capacité d'un
    /// hexagone est `max_biomass × fertilité`. Défaut : 40.
    pub max_biomass: f64,
    /// Taux de croissance logistique, par tick. Défaut : 0.04.
    pub growth_rate: f64,
    /// Fraction de la capacité qui repousse toujours (graines), même sur un sol
    /// entièrement brouté : évite qu'un hexagone vidé reste stérile. Défaut : 0.02.
    pub seed_fraction: f64,
    /// Biomasse initiale, en fraction de la capacité. Défaut : 0.8.
    pub initial_fraction: f64,
}

/// Paramètres des créatures (herbivores à l'étape 1).
///
/// Les gènes sont normalisés dans `[0, 1]` ; chaque trait est exprimé par une
/// interpolation linéaire entre un minimum et un maximum (phénotype).
#[derive(Clone, Debug, PartialEq)]
pub struct CreatureParams {
    /// Nombre de créatures au début du run. Défaut : 400.
    pub initial_count: u32,
    /// Énergie initiale des créatures de départ, en fraction de leur réserve maximale.
    /// Défaut : 0.5.
    pub initial_energy_fraction: f64,
    /// Plafond de population : aucune naissance au-delà. Défaut : 20 000.
    pub max_population: u32,

    /// Taille minimale et maximale (sans unité, 1 = taille de référence). Défaut : 0.5 et 2.0.
    pub size_min: f64,
    pub size_max: f64,
    /// Vitesse minimale et maximale, en points de mouvement par tick
    /// (1 point = 1 hexagone de plaine). Défaut : 0.25 et 2.0.
    pub speed_min: f64,
    pub speed_max: f64,
    /// Rayon de vision minimal et maximal, en hex. Le rayon utilisé pour percevoir
    /// est la partie entière ; le coût est proportionnel à la valeur continue.
    /// Défaut : 1.0 et 5.0. `vision_max` doit tenir dans la carte.
    pub vision_min: f64,
    pub vision_max: f64,
    /// Investissement reproductif minimal et maximal : fraction de la réserve maximale
    /// du parent transmise à chaque enfant. Défaut : 0.10 et 0.60.
    pub repro_min: f64,
    pub repro_max: f64,
    /// Température préférée minimale et maximale, en °C. Défaut : −15 et 40.
    pub temp_pref_min: f64,
    pub temp_pref_max: f64,

    /// Réserve d'énergie maximale par unité de taille, en E. Défaut : 40.
    pub energy_capacity_per_size: f64,
    /// Métabolisme de base d'une créature de taille 1, en E/tick. Le métabolisme
    /// suit la loi de Kleiber : `basal_metabolism × taille^0.75`. Défaut : 0.20.
    pub basal_metabolism: f64,
    /// Entretien de la musculature : coût permanent par unité de vitesse et de taille,
    /// en E/tick. Défaut : 0.06.
    pub speed_upkeep: f64,
    /// Coût d'un déplacement d'un hexagone de plaine, par unité de taille, en E.
    /// Multiplié par `mountain_move_cost` en montagne. Défaut : 0.10.
    pub move_cost: f64,
    /// Coût de la perception, par hex de rayon de vision, en E/tick. Défaut : 0.015.
    pub vision_cost: f64,
    /// Écart de température toléré sans coût, en °C. Défaut : 4.
    pub climate_tolerance: f64,
    /// Coût par °C d'écart au-delà de la tolérance, en E/tick. Défaut : 0.03.
    pub climate_cost: f64,
    /// Quantité maximale de biomasse broutée par tick, par unité de taille, en E.
    /// Défaut : 3.
    pub bite_per_size: f64,
    /// Efficacité de digestion des plantes (fraction de la biomasse convertie en
    /// énergie). Défaut : 0.8.
    pub plant_digestion: f64,

    /// Réserve que le parent doit conserver après une naissance, en fraction de sa
    /// réserve maximale. Le seuil de reproduction est
    /// `(repro_reserve + investissement) × réserve maximale`. Défaut : 0.35.
    pub repro_reserve: f64,
    /// Surcoût d'une naissance, en fraction de l'énergie transmise (énergie perdue).
    /// Défaut : 0.25.
    pub birth_overhead: f64,
    /// Écart-type de la mutation de chaque gène normalisé, à chaque naissance.
    /// Défaut : 0.02.
    pub mutation_sigma: f64,

    /// Durée de vie de référence (taille 1), en ticks. Défaut : 500.
    pub lifespan_base: f64,
    /// Effet de la taille sur la durée de vie : durée = base × (1 + effet × (taille − 1)).
    /// Défaut : 0.5.
    pub lifespan_size_effect: f64,
    /// Variation individuelle aléatoire de la durée de vie, en fraction (±). Défaut : 0.15.
    pub lifespan_variation: f64,
    /// Coût en points de mouvement (et multiplicateur du coût en énergie) pour entrer
    /// dans un hexagone de montagne. Défaut : 2.5.
    pub mountain_move_cost: f64,
}

/// Paramètres du comportement à règles simples.
#[derive(Clone, Debug, PartialEq)]
pub struct BehaviorParams {
    /// Pénalité de distance dans l'évaluation d'un hexagone, en E par hex.
    /// Un hexagone vaut `biomasse / (1 + occupants) − pénalité × distance`. Défaut : 2.
    pub travel_penalty: f64,
    /// En dessous de cette valeur, en E, aucun hexagone visible n'est jugé intéressant
    /// et la créature erre au hasard. Défaut : 1.
    pub min_interest: f64,
}

impl Default for WorldParams {
    fn default() -> Self {
        WorldParams {
            width: 128,
            height: 80,
            wrap_x: true,
            ocean_fraction: 0.40,
            mountain_altitude: 0.60,
            relief_cells: 4,
            noise_octaves: 5,
            temp_equator: 30.0,
            temp_pole: -12.0,
            temp_lapse: 25.0,
            temp_noise: 4.0,
            coast_humidity_range: 8.0,
            coast_humidity_weight: 0.5,
            fertility_temp_optimum: 22.0,
            fertility_temp_range: 32.0,
            fertility_altitude_loss: 0.6,
        }
    }
}

impl Default for PlantParams {
    fn default() -> Self {
        PlantParams {
            max_biomass: 40.0,
            growth_rate: 0.15,
            seed_fraction: 0.05,
            initial_fraction: 0.8,
        }
    }
}

impl Default for CreatureParams {
    fn default() -> Self {
        CreatureParams {
            initial_count: 400,
            initial_energy_fraction: 0.5,
            max_population: 20_000,
            size_min: 0.5,
            size_max: 2.0,
            speed_min: 0.25,
            speed_max: 2.0,
            vision_min: 1.0,
            vision_max: 5.0,
            repro_min: 0.10,
            repro_max: 0.60,
            temp_pref_min: -15.0,
            temp_pref_max: 40.0,
            energy_capacity_per_size: 40.0,
            basal_metabolism: 0.20,
            speed_upkeep: 0.06,
            move_cost: 0.10,
            vision_cost: 0.015,
            climate_tolerance: 4.0,
            climate_cost: 0.03,
            bite_per_size: 3.0,
            plant_digestion: 0.8,
            repro_reserve: 0.35,
            birth_overhead: 0.25,
            mutation_sigma: 0.02,
            lifespan_base: 500.0,
            lifespan_size_effect: 0.5,
            lifespan_variation: 0.15,
            mountain_move_cost: 2.5,
        }
    }
}

impl Default for BehaviorParams {
    fn default() -> Self {
        BehaviorParams {
            travel_penalty: 2.0,
            min_interest: 1.0,
        }
    }
}

/// Erreur de validation des paramètres.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamError(pub String);

impl std::fmt::Display for ParamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "paramètre invalide : {}", self.0)
    }
}

impl std::error::Error for ParamError {}

fn check(cond: bool, msg: &str) -> Result<(), ParamError> {
    if cond {
        Ok(())
    } else {
        Err(ParamError(msg.to_string()))
    }
}

fn unit(x: f64) -> bool {
    (0.0..=1.0).contains(&x)
}

impl SimParams {
    /// Vérifie la cohérence des paramètres.
    pub fn validate(&self) -> Result<(), ParamError> {
        let w = &self.world;
        check(w.width >= 16, "world.width doit être ≥ 16")?;
        check(w.height >= 8, "world.height doit être ≥ 8")?;
        check(
            w.width <= 4096 && w.height <= 4096,
            "carte limitée à 4096 × 4096",
        )?;
        check(
            w.ocean_fraction >= 0.0 && w.ocean_fraction < 0.95,
            "world.ocean_fraction doit être dans [0, 0.95)",
        )?;
        check(
            w.mountain_altitude > 0.0 && w.mountain_altitude <= 1.0,
            "world.mountain_altitude doit être dans (0, 1]",
        )?;
        check(w.relief_cells >= 1, "world.relief_cells doit être ≥ 1")?;
        check(
            (1..=8).contains(&w.noise_octaves),
            "world.noise_octaves doit être dans [1, 8]",
        )?;
        check(w.temp_lapse >= 0.0, "world.temp_lapse doit être ≥ 0")?;
        check(w.temp_noise >= 0.0, "world.temp_noise doit être ≥ 0")?;
        check(
            w.coast_humidity_range > 0.0,
            "world.coast_humidity_range doit être > 0",
        )?;
        check(
            unit(w.coast_humidity_weight),
            "world.coast_humidity_weight doit être dans [0, 1]",
        )?;
        check(
            w.fertility_temp_range > 0.0,
            "world.fertility_temp_range doit être > 0",
        )?;
        check(
            unit(w.fertility_altitude_loss),
            "world.fertility_altitude_loss doit être dans [0, 1]",
        )?;

        let p = &self.plants;
        check(p.max_biomass > 0.0, "plants.max_biomass doit être > 0")?;
        check(
            p.growth_rate > 0.0 && p.growth_rate <= 1.0,
            "plants.growth_rate doit être dans (0, 1]",
        )?;
        check(
            unit(p.seed_fraction),
            "plants.seed_fraction doit être dans [0, 1]",
        )?;
        check(
            unit(p.initial_fraction),
            "plants.initial_fraction doit être dans [0, 1]",
        )?;

        let c = &self.creatures;
        check(
            c.initial_count <= c.max_population,
            "creatures.initial_count doit être ≤ max_population",
        )?;
        check(
            c.initial_energy_fraction > 0.0 && c.initial_energy_fraction <= 1.0,
            "creatures.initial_energy_fraction doit être dans (0, 1]",
        )?;
        for (lo, hi, name) in [
            (c.size_min, c.size_max, "size"),
            (c.speed_min, c.speed_max, "speed"),
            (c.vision_min, c.vision_max, "vision"),
            (c.repro_min, c.repro_max, "repro"),
            (c.temp_pref_min, c.temp_pref_max, "temp_pref"),
        ] {
            check(
                lo <= hi,
                &format!("creatures.{name}_min doit être ≤ {name}_max"),
            )?;
        }
        check(c.size_min > 0.0, "creatures.size_min doit être > 0")?;
        check(c.speed_min >= 0.0, "creatures.speed_min doit être ≥ 0")?;
        check(c.vision_min >= 0.0, "creatures.vision_min doit être ≥ 0")?;
        let max_radius = if w.wrap_x {
            (w.width - 1) / 2
        } else {
            u32::MAX
        };
        check(
            c.vision_max < max_radius as f64,
            "creatures.vision_max trop grand pour la largeur de la carte",
        )?;
        check(
            c.repro_min > 0.0 && c.repro_reserve + c.repro_max <= 1.0,
            "creatures : il faut repro_min > 0 et repro_reserve + repro_max ≤ 1",
        )?;
        check(
            c.repro_reserve > 0.0,
            "creatures.repro_reserve doit être > 0",
        )?;
        for (v, name) in [
            (c.energy_capacity_per_size, "energy_capacity_per_size"),
            (c.bite_per_size, "bite_per_size"),
            (c.lifespan_base, "lifespan_base"),
        ] {
            check(v > 0.0, &format!("creatures.{name} doit être > 0"))?;
        }
        for (v, name) in [
            (c.basal_metabolism, "basal_metabolism"),
            (c.speed_upkeep, "speed_upkeep"),
            (c.move_cost, "move_cost"),
            (c.vision_cost, "vision_cost"),
            (c.climate_tolerance, "climate_tolerance"),
            (c.climate_cost, "climate_cost"),
            (c.birth_overhead, "birth_overhead"),
            (c.mutation_sigma, "mutation_sigma"),
            (c.lifespan_size_effect, "lifespan_size_effect"),
        ] {
            check(v >= 0.0, &format!("creatures.{name} doit être ≥ 0"))?;
        }
        check(
            unit(c.plant_digestion),
            "creatures.plant_digestion doit être dans [0, 1]",
        )?;
        check(
            (0.0..1.0).contains(&c.lifespan_variation),
            "creatures.lifespan_variation doit être dans [0, 1)",
        )?;
        check(
            c.mountain_move_cost >= 1.0,
            "creatures.mountain_move_cost doit être ≥ 1",
        )?;
        check(
            1.0 + c.lifespan_size_effect * (c.size_min - 1.0) > 0.0,
            "creatures.lifespan_size_effect donne une durée de vie négative",
        )?;

        let b = &self.behavior;
        check(
            b.travel_penalty >= 0.0,
            "behavior.travel_penalty doit être ≥ 0",
        )?;
        check(b.min_interest >= 0.0, "behavior.min_interest doit être ≥ 0")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defauts_valides() {
        SimParams::default().validate().unwrap();
    }

    #[test]
    fn detecte_les_incoherences() {
        let mut p = SimParams::default();
        p.creatures.vision_max = 100.0;
        assert!(p.validate().is_err());

        let mut p = SimParams::default();
        p.creatures.size_min = 3.0;
        assert!(p.validate().is_err());

        let mut p = SimParams::default();
        p.creatures.initial_count = p.creatures.max_population + 1;
        assert!(p.validate().is_err());

        let mut p = SimParams::default();
        p.world.ocean_fraction = 0.99;
        assert!(p.validate().is_err());
    }
}
