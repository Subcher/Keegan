//! Paramètres de simulation, avec leurs valeurs par défaut documentées.
//!
//! Unités :
//! - **tick** : pas de temps élémentaire de la simulation ;
//! - **E** : unité d'énergie (la biomasse végétale est aussi comptée en E) ;
//! - **°C** : température ;
//! - **hex** : distance en hexagones ;
//! - les grandeurs « normalisées » sont sans unité, dans `[0, 1]`.
//!
//! Les valeurs par défaut sont calibrées pour un écosystème herbivores et
//! carnivores (étape 2). Tous les paramètres sont sérialisables (serde) ; un
//! champ absent d'un fichier prend sa valeur par défaut.

use serde::{Deserialize, Serialize};

/// Ensemble des paramètres d'un run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SimParams {
    pub world: WorldParams,
    pub climate: ClimateParams,
    pub plants: PlantParams,
    pub creatures: CreatureParams,
    pub behavior: BehaviorParams,
    pub species: SpeciesParams,
}

/// Mode d'évolution du climat dans le temps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClimateMode {
    /// Climat constant.
    #[default]
    Fixed,
    /// Cycle saisonnier : les deux hémisphères ont des saisons opposées, l'équateur
    /// n'en a presque pas.
    Seasonal,
    /// Dérive lente et irrégulière de la température globale.
    Drift,
}

/// Paramètres du climat variable. La température d'un hexagone est sa température
/// de base (planète) plus un écart qui dépend du mode et du temps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClimateParams {
    /// Mode du climat. Défaut : `seasonal`.
    pub mode: ClimateMode,
    /// Intervalle entre deux recalculs du climat (température, fertilité), en ticks.
    /// Défaut : 25.
    pub update_interval: u32,
    /// Durée d'une année (cycle saisonnier complet), en ticks. Défaut : 2 000.
    pub seasonal_period: u32,
    /// Écart de température maximal dû aux saisons, aux pôles, en °C (±). Défaut : 8.
    pub seasonal_amplitude: f64,
    /// Échelle de temps de la dérive climatique, en ticks. Défaut : 40 000.
    pub drift_period: u32,
    /// Écart maximal de la dérive climatique, en °C (±). Défaut : 6.
    pub drift_amplitude: f64,
    /// Écart supplémentaire appliqué à toute la planète, en °C ; sert aux événements
    /// déclenchés (réchauffement, glaciation). Défaut : 0.
    pub global_offset: f64,
}

/// Paramètres de la détection des espèces (section 4.6 du plan).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeciesParams {
    /// Intervalle entre deux recensements des espèces, en ticks. Défaut : 100.
    pub census_interval: u32,
    /// Distance génétique maximale au centroïde d'une espèce pour lui appartenir
    /// (distance normalisée dans `[0, 1]`). Défaut : 0.12.
    pub threshold: f64,
    /// Effectif minimal d'un groupe divergent pour fonder une nouvelle espèce.
    /// Défaut : 12.
    pub min_founders: u32,
    /// Nombre de recensements consécutifs pendant lesquels un groupe divergent doit
    /// exister avant d'être reconnu comme espèce (scission durable). Défaut : 3.
    pub persistence: u32,
}

/// Paramètres de la planète (relief et climat de base).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// Température au niveau de la mer aux pôles, en °C. Défaut : −12.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlantParams {
    /// Biomasse maximale d'un hexagone de fertilité 1, en E. La capacité d'un
    /// hexagone est `max_biomass × fertilité`. Défaut : 40.
    pub max_biomass: f64,
    /// Taux de croissance logistique, par tick. Défaut : 0.15.
    pub growth_rate: f64,
    /// Fraction de la capacité qui repousse toujours (graines), même sur un sol
    /// entièrement brouté : évite qu'un hexagone vidé reste stérile. Défaut : 0.05.
    pub seed_fraction: f64,
    /// Biomasse initiale, en fraction de la capacité. Une valeur basse évite une
    /// explosion initiale des herbivores suivie d'un effondrement. Défaut : 0.5.
    pub initial_fraction: f64,
}

/// Paramètres des créatures.
///
/// Les gènes sont normalisés dans `[0, 1]` ; chaque trait est exprimé par une
/// interpolation linéaire entre un minimum et un maximum (phénotype). Le régime,
/// l'agressivité et le camouflage sont utilisés directement dans `[0, 1]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatureParams {
    /// Nombre de créatures au début du run. Défaut : 400.
    pub initial_count: u32,
    /// Énergie initiale des créatures de départ, en fraction de leur réserve maximale.
    /// Défaut : 0.5.
    pub initial_energy_fraction: f64,
    /// Plafond de population : aucune naissance au-delà. Défaut : 20 000.
    pub max_population: u32,
    /// Écart-type des traits des créatures initiales autour de 0.5 (leur ADN est
    /// synthétisé pour les exprimer, au pas de 1/36). Défaut : 0.05.
    pub initial_gene_spread: f64,
    /// Fraction des créatures initiales qui naissent carnivores (gène de régime tiré
    /// dans `[0.8, 1]`) ; les autres naissent herbivores (régime dans `[0, 0.2]`).
    /// C'est une condition de départ : aucune espèce n'est définie à la main, les
    /// espèces émergent ensuite par le recensement. Défaut : 0.15.
    pub initial_carnivore_fraction: f64,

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
    /// Entretien de la musculature, en E/tick : `speed_upkeep × vitesse² × taille`
    /// (coût convexe). Défaut : 0.09.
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
    /// Protection de la taille contre le froid : quand il fait plus froid que la
    /// température préférée, l'écart est divisé par `1 + r × (taille − 1)`.
    /// Défaut : 1.
    pub size_cold_resistance: f64,
    /// Quantité maximale de biomasse broutée par tick, par unité de taille, en E,
    /// pour un herbivore pur ; multipliée par `1 − régime`. Défaut : 3.
    pub bite_per_size: f64,
    /// Efficacité de digestion des plantes d'un herbivore pur (fraction de la biomasse
    /// convertie en énergie). Efficacité réelle : `plant_digestion × (1 − régime)²`.
    /// Défaut : 0.8.
    pub plant_digestion: f64,
    /// Efficacité de digestion de la viande d'un carnivore pur. Efficacité réelle :
    /// `meat_digestion × régime²`. Défaut : 0.8.
    pub meat_digestion: f64,
    /// Énergie d'une proie en plus de sa réserve, par unité de taille (chair), en E.
    /// Défaut : 8.
    pub carcass_per_size: f64,
    /// Coût permanent du camouflage, en E/tick : `camouflage_cost × camouflage²`
    /// (un camouflage presque parfait coûte de plus en plus). Défaut : 0.2.
    pub camouflage_cost: f64,
    /// Efficacité du camouflage : probabilité qu'un individu de camouflage 1 ne soit
    /// pas repéré par un observateur dans son rayon de vision. Défaut : 0.7.
    pub camouflage_strength: f64,

    /// Portée d'une attaque, en hex. Défaut : 1.
    pub attack_range: u32,
    /// Probabilité de succès d'une attaque entre deux individus identiques et
    /// neutres (agressivité 0.5). Défaut : 0.28.
    pub hunt_base: f64,
    /// Poids de l'écart de taille (normalisé par l'étendue des tailles) dans le succès.
    /// Défaut : 0.6.
    pub hunt_size_weight: f64,
    /// Poids de l'écart de vitesse (normalisé par l'étendue des vitesses) dans le
    /// succès : une proie plus rapide s'échappe plus souvent. Défaut : 0.5.
    pub hunt_speed_weight: f64,
    /// Effet de l'agressivité du chasseur et de la prudence de la proie sur le succès
    /// (± autour de 0.5). Abaissé de 0.3 à 0.08 avec le génome ADN : une seule perte
    /// du gène d'agressivité rend une proie prudente au maximum, et les carnivores
    /// ne suivaient plus (voir docs/CALIBRAGE.md). Défaut : 0.08.
    pub hunt_temperament_weight: f64,
    /// Bornes de la probabilité de succès d'une attaque. Défaut : 0.02 et 0.9.
    pub hunt_success_min: f64,
    pub hunt_success_max: f64,
    /// Coût d'une tentative d'attaque, par unité de taille, en E. Défaut : 0.4.
    pub attack_cost: f64,
    /// Surcoût d'attaque lié au risque pris : coût × (1 + risque × agressivité).
    /// Défaut : 1.
    pub aggression_risk: f64,
    /// Distance génétique en dessous de laquelle une créature ne chasse pas une
    /// autre (pas de prédation entre proches parents). Défaut : 0.15.
    pub kin_distance: f64,

    /// Réserve que le parent doit conserver après une naissance, en fraction de sa
    /// réserve maximale. Le seuil de reproduction est
    /// `(repro_reserve + investissement) × réserve maximale`. Défaut : 0.35.
    pub repro_reserve: f64,
    /// Surcoût d'une naissance, en fraction de l'énergie transmise (énergie perdue).
    /// Défaut : 0.25.
    pub birth_overhead: f64,
    /// Probabilité, pour chaque base de l'ADN, d'être remplacée par une autre base à
    /// la copie (substitution). Dans un codon, elle change le trait de ±1/36 ou
    /// ±2/36 (1re et 2e bases) ou rien (3e base) ; le promoteur et le code du trait
    /// tolèrent une substitution. Avec le défaut, un enfant porte en moyenne 4,5
    /// substitutions et chaque trait dérive d'environ 0,02 par génération.
    /// Résolution 1/65536. Défaut : 0.01.
    pub dna_substitution_rate: f64,
    /// Probabilité, pour chaque base, d'une insertion ou d'une délétion d'une base à
    /// la copie. Dans un gène, elle décale le cadre de lecture : gène raccourci,
    /// allongé ou détruit. Résolution 1/65536. Défaut : 0.00005.
    pub dna_indel_rate: f64,
    /// Probabilité, à chaque naissance, qu'un segment de 6 à 120 bases soit dupliqué
    /// en tandem (peut ajouter une copie d'un gène : effet de dose). Défaut : 0.01.
    pub dna_duplication_rate: f64,
    /// Probabilité, à chaque naissance, qu'un segment de 6 à 120 bases soit perdu.
    /// Défaut : 0.01.
    pub dna_deletion_rate: f64,
    /// Longueur maximale de l'ADN, en bases : au-delà, insertions et duplications
    /// sont refusées. L'ADN des fondateurs fait 452 bases. Défaut : 2000.
    pub dna_max_length: u32,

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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BehaviorParams {
    /// Pénalité de distance dans l'évaluation d'un hexagone, en E par hex.
    /// Un hexagone vaut `biomasse / (1 + occupants) − pénalité × distance`. Défaut : 2.
    pub travel_penalty: f64,
    /// En dessous de cette valeur, en E, aucun hexagone visible n'est jugé intéressant
    /// et la créature erre au hasard. Défaut : 1.
    pub min_interest: f64,
    /// Une créature ne chasse que si son énergie est sous cette fraction de sa réserve.
    /// Défaut : 0.85.
    pub hunger_threshold: f64,
    /// Un carnivore visible est une menace si sa probabilité de succès contre la
    /// créature dépasse ce seuil. La créature fuit alors avec une probabilité égale à
    /// sa prudence (1 − agressivité). Défaut : 0.15.
    pub threat_threshold: f64,
    /// Nombre maximal d'autres créatures qu'une créature peut remarquer par tick (les
    /// plus proches d'abord) : limite d'attention et de coût de calcul. Défaut : 16.
    pub max_perceived: u32,
}

impl Default for ClimateParams {
    fn default() -> Self {
        ClimateParams {
            mode: ClimateMode::Seasonal,
            update_interval: 25,
            seasonal_period: 2_000,
            seasonal_amplitude: 8.0,
            drift_period: 40_000,
            drift_amplitude: 6.0,
            global_offset: 0.0,
        }
    }
}

impl Default for SpeciesParams {
    fn default() -> Self {
        SpeciesParams {
            census_interval: 100,
            threshold: 0.12,
            min_founders: 12,
            persistence: 3,
        }
    }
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
            initial_fraction: 0.5,
        }
    }
}

impl Default for CreatureParams {
    fn default() -> Self {
        CreatureParams {
            initial_count: 400,
            initial_energy_fraction: 0.5,
            max_population: 20_000,
            initial_gene_spread: 0.05,
            initial_carnivore_fraction: 0.15,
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
            speed_upkeep: 0.09,
            move_cost: 0.10,
            vision_cost: 0.015,
            climate_tolerance: 4.0,
            climate_cost: 0.03,
            size_cold_resistance: 1.0,
            bite_per_size: 3.0,
            plant_digestion: 0.8,
            meat_digestion: 0.8,
            carcass_per_size: 8.0,
            camouflage_cost: 0.2,
            camouflage_strength: 0.7,
            attack_range: 1,
            hunt_base: 0.28,
            hunt_size_weight: 0.6,
            hunt_speed_weight: 0.5,
            hunt_temperament_weight: 0.08,
            hunt_success_min: 0.02,
            hunt_success_max: 0.9,
            attack_cost: 0.4,
            aggression_risk: 1.0,
            kin_distance: 0.15,
            repro_reserve: 0.35,
            birth_overhead: 0.25,
            dna_substitution_rate: 0.01,
            dna_indel_rate: 0.00005,
            dna_duplication_rate: 0.01,
            dna_deletion_rate: 0.01,
            dna_max_length: 2000,
            lifespan_base: 500.0,
            lifespan_size_effect: 0.5,
            lifespan_variation: 0.15,
            mountain_move_cost: 2.5,
        }
    }
}

impl CreatureParams {
    /// Taux de mutation de l'ADN.
    pub fn mutation_rates(&self) -> crate::genome::MutationRates {
        crate::genome::MutationRates {
            substitution: self.dna_substitution_rate,
            indel: self.dna_indel_rate,
            duplication: self.dna_duplication_rate,
            deletion: self.dna_deletion_rate,
            max_length: self.dna_max_length as usize,
        }
    }
}

impl Default for BehaviorParams {
    fn default() -> Self {
        BehaviorParams {
            travel_penalty: 2.0,
            min_interest: 1.0,
            hunger_threshold: 0.85,
            threat_threshold: 0.15,
            max_perceived: 16,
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
            (c.lifespan_size_effect, "lifespan_size_effect"),
        ] {
            check(v >= 0.0, &format!("creatures.{name} doit être ≥ 0"))?;
        }
        for (v, name) in [
            (c.dna_substitution_rate, "dna_substitution_rate"),
            (c.dna_indel_rate, "dna_indel_rate"),
            (c.dna_duplication_rate, "dna_duplication_rate"),
            (c.dna_deletion_rate, "dna_deletion_rate"),
        ] {
            check(unit(v), &format!("creatures.{name} doit être dans [0, 1]"))?;
        }
        check(
            c.dna_max_length >= 64,
            "creatures.dna_max_length doit être ≥ 64",
        )?;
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

        for (v, name) in [
            (c.initial_gene_spread, "initial_gene_spread"),
            (c.initial_carnivore_fraction, "initial_carnivore_fraction"),
            (c.size_cold_resistance, "size_cold_resistance"),
            (c.carcass_per_size, "carcass_per_size"),
            (c.camouflage_cost, "camouflage_cost"),
            (c.attack_cost, "attack_cost"),
            (c.aggression_risk, "aggression_risk"),
            (c.hunt_size_weight, "hunt_size_weight"),
            (c.hunt_speed_weight, "hunt_speed_weight"),
            (c.hunt_temperament_weight, "hunt_temperament_weight"),
            (c.kin_distance, "kin_distance"),
        ] {
            check(v >= 0.0, &format!("creatures.{name} doit être ≥ 0"))?;
        }
        for (v, name) in [
            (c.meat_digestion, "meat_digestion"),
            (c.camouflage_strength, "camouflage_strength"),
            (c.hunt_base, "hunt_base"),
        ] {
            check(unit(v), &format!("creatures.{name} doit être dans [0, 1]"))?;
        }
        check(
            c.hunt_success_min >= 0.0
                && c.hunt_success_min <= c.hunt_success_max
                && c.hunt_success_max <= 1.0,
            "creatures : il faut 0 ≤ hunt_success_min ≤ hunt_success_max ≤ 1",
        )?;
        check(
            c.initial_carnivore_fraction <= 1.0,
            "creatures.initial_carnivore_fraction doit être ≤ 1",
        )?;
        check(c.attack_range <= 3, "creatures.attack_range doit être ≤ 3")?;

        let k = &self.climate;
        check(
            k.update_interval >= 1,
            "climate.update_interval doit être ≥ 1",
        )?;
        check(
            k.seasonal_period >= 2,
            "climate.seasonal_period doit être ≥ 2",
        )?;
        check(k.drift_period >= 2, "climate.drift_period doit être ≥ 2")?;
        check(
            k.seasonal_amplitude >= 0.0 && k.drift_amplitude >= 0.0,
            "climate : les amplitudes doivent être ≥ 0",
        )?;
        check(
            k.global_offset.is_finite(),
            "climate.global_offset doit être fini",
        )?;

        let sp = &self.species;
        check(
            sp.census_interval >= 1,
            "species.census_interval doit être ≥ 1",
        )?;
        check(
            sp.threshold > 0.0 && sp.threshold <= 1.0,
            "species.threshold doit être dans (0, 1]",
        )?;
        check(sp.min_founders >= 1, "species.min_founders doit être ≥ 1")?;
        check(sp.persistence >= 1, "species.persistence doit être ≥ 1")?;

        let b = &self.behavior;
        check(
            b.travel_penalty >= 0.0,
            "behavior.travel_penalty doit être ≥ 0",
        )?;
        check(b.min_interest >= 0.0, "behavior.min_interest doit être ≥ 0")?;
        check(
            unit(b.hunger_threshold),
            "behavior.hunger_threshold doit être dans [0, 1]",
        )?;
        check(
            unit(b.threat_threshold),
            "behavior.threat_threshold doit être dans [0, 1]",
        )?;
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

        let mut p = SimParams::default();
        p.creatures.hunt_success_min = 0.95;
        assert!(p.validate().is_err());
    }
}
