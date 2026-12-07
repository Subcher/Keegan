//! Préréglages de paramètres proposés par l'interface (étape 6).
//!
//! Chaque préréglage part des paramètres par défaut et n'en modifie que quelques-uns ;
//! la description dit lesquels et pourquoi.

use keegan_core::params::ClimateMode;
use keegan_core::SimParams;
use serde::Serialize;

#[derive(Serialize)]
pub struct Preset {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub seed: u64,
    pub params: SimParams,
}

fn with(f: impl FnOnce(&mut SimParams)) -> SimParams {
    let mut p = SimParams::default();
    f(&mut p);
    p
}

pub fn all() -> Vec<Preset> {
    vec![
        Preset {
            key: "default",
            name: "Équilibre (défaut)",
            description: "Paramètres calibrés : herbivores et carnivores coexistent, climat saisonnier.",
            seed: 1,
            params: SimParams::default(),
        },
        Preset {
            key: "herbivores",
            name: "Herbivores seuls",
            description: "Aucun carnivore au départ et climat fixe : dynamique plantes–herbivores pure.",
            seed: 1,
            params: with(|p| {
                p.creatures.initial_carnivore_fraction = 0.0;
                p.climate.mode = ClimateMode::Fixed;
            }),
        },
        Preset {
            key: "predators",
            name: "Prédateurs nombreux",
            description: "30 % de carnivores au départ : forte pression de prédation, sélection du camouflage.",
            seed: 1,
            params: with(|p| {
                p.creatures.initial_carnivore_fraction = 0.3;
            }),
        },
        Preset {
            key: "drift",
            name: "Climat dérivant",
            description: "Climat à dérive lente de grande amplitude : migrations et extinctions.",
            seed: 2,
            params: with(|p| {
                p.climate.mode = ClimateMode::Drift;
                p.climate.drift_amplitude = 8.0;
            }),
        },
        Preset {
            key: "small",
            name: "Petite planète",
            description: "Carte 64×40, rapide. Les carnivores, trop peu nombreux, s'y éteignent en général en quelques milliers de ticks.",
            seed: 1,
            params: with(|p| {
                p.world.width = 64;
                p.world.height = 40;
                p.creatures.initial_count = 150;
            }),
        },
        Preset {
            key: "large",
            name: "Grande planète",
            description: "Carte 256×160 et plafond de 60 000 individus : test de montée en charge.",
            seed: 1,
            params: with(|p| {
                p.world.width = 256;
                p.world.height = 160;
                p.creatures.initial_count = 2000;
                p.creatures.max_population = 60_000;
            }),
        },
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn prereglages_valides() {
        let all = super::all();
        for p in &all {
            p.params.validate().unwrap();
        }
        for (i, a) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|b| b.key != a.key));
        }
    }
}
