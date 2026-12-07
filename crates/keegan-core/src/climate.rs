//! Climat variable : la température de chaque hexagone est sa température de base
//! (générée avec la planète) plus un écart qui dépend du mode et du temps.
//!
//! - **Fixe** : écart nul.
//! - **Saisonnier** : onde périodique de période `seasonal_period`, d'amplitude
//!   proportionnelle à la latitude, en opposition entre les deux hémisphères.
//! - **Dérive** : écart global lent et irrégulier (bruit de valeurs 1D sur le temps).
//!
//! S'y ajoute `global_offset` (événements déclenchés). Le climat est recalculé tous
//! les `update_interval` ticks ; il ne dépend que de la graine, des paramètres et du
//! tick, donc il n'a pas d'état propre à sauvegarder. L'onde saisonnière est un
//! polynôme par morceaux (pas de `sin`/`cos`).

use crate::hash::{StateHash, StateHasher};
use crate::hex::HexIndex;
use crate::noise::smoothstep;
use crate::params::{ClimateMode, ClimateParams, WorldParams};
use crate::planet::{fertility_of, Planet};
use crate::rng::mix64;

/// Onde périodique de période 1, à valeurs dans `[-1, 1]`, valant 1 en 0 et −1 en ½.
/// Forme proche d'un cosinus, construite avec `smoothstep` sur une onde triangle.
pub fn season_wave(phase: f64) -> f64 {
    let frac = phase - phase.floor();
    // Triangle : 0 en 0, 1 en ½, 0 en 1.
    let tri = 1.0 - (2.0 * frac - 1.0).abs();
    1.0 - 2.0 * smoothstep(tri)
}

/// Bruit 1D lisse dans `[-1, 1]` (valeurs aléatoires aux entiers, interpolées).
pub fn drift_noise(seed: u64, t: f64) -> f64 {
    let k = t.floor();
    let f = smoothstep(t - k);
    let k = k as i64;
    let v = |i: i64| {
        let h = mix64(seed ^ mix64((i as u64).wrapping_add(0xA076_1D64_78BD_642F)));
        (h >> 11) as f64 * (2.0 / (1u64 << 53) as f64) - 1.0
    };
    let a = v(k);
    let b = v(k + 1);
    a + (b - a) * f
}

/// Latitude signée de l'hexagone : −1 au pôle nord (ligne 0), +1 au pôle sud.
fn signed_latitude(planet: &Planet, i: HexIndex) -> f64 {
    let (_, row) = planet.grid.col_row(i);
    2.0 * (row as f64 + 0.5) / planet.grid.height() as f64 - 1.0
}

/// Écart global de température (dérive + décalage), en °C, au tick donné.
pub fn global_offset(seed: u64, cp: &ClimateParams, tick: u64) -> f64 {
    let drift = match cp.mode {
        ClimateMode::Drift => {
            cp.drift_amplitude
                * drift_noise(mix64(seed ^ 0x51), tick as f64 / cp.drift_period as f64)
        }
        _ => 0.0,
    };
    drift + cp.global_offset
}

/// Facteur saisonnier dans `[-1, 1]` au tick donné (1 = été de l'hémisphère nord).
pub fn season(cp: &ClimateParams, tick: u64) -> f64 {
    match cp.mode {
        ClimateMode::Seasonal => season_wave(tick as f64 / cp.seasonal_period as f64),
        _ => 0.0,
    }
}

/// État courant du climat.
#[derive(Clone, Debug)]
pub struct Climate {
    /// Température courante de chaque hexagone, en °C.
    pub temperature: Vec<f64>,
    /// Fertilité courante de chaque hexagone, dans `[0, 1]`.
    pub fertility: Vec<f64>,
    /// Tick du dernier recalcul.
    pub computed_at: u64,
    /// Écart global et facteur saisonnier du dernier recalcul (pour l'affichage).
    pub global_offset: f64,
    pub season: f64,
}

impl Climate {
    /// Calcule le climat au tick donné.
    pub fn compute(
        seed: u64,
        planet: &Planet,
        wp: &WorldParams,
        cp: &ClimateParams,
        tick: u64,
    ) -> Climate {
        let n = planet.len();
        let g = global_offset(seed, cp, tick);
        let s = season(cp, tick);
        let mut temperature = Vec::with_capacity(n);
        let mut fertility = Vec::with_capacity(n);
        for i in 0..n {
            let lat = signed_latitude(planet, i as HexIndex);
            // Nord (lat < 0) en été quand s = 1, sud en hiver.
            let seasonal = -cp.seasonal_amplitude * s * lat;
            let t = planet.temperature[i] + g + seasonal;
            temperature.push(t);
            let f = if planet.terrain[i].is_passable() {
                fertility_of(t, planet.humidity[i], planet.altitude[i], wp)
            } else {
                0.0
            };
            fertility.push(f);
        }
        Climate {
            temperature,
            fertility,
            computed_at: tick,
            global_offset: g,
            season: s,
        }
    }

    /// Vrai si le climat doit être recalculé à ce tick.
    pub fn due(cp: &ClimateParams, tick: u64) -> bool {
        cp.mode != ClimateMode::Fixed && tick.is_multiple_of(cp.update_interval as u64)
    }

    /// Température moyenne des terres, en °C.
    pub fn mean_land_temperature(&self, planet: &Planet) -> f64 {
        let mut s = 0.0;
        let mut n = 0usize;
        for (i, t) in self.temperature.iter().enumerate() {
            if planet.terrain[i].is_passable() {
                s += t;
                n += 1;
            }
        }
        if n == 0 {
            0.0
        } else {
            s / n as f64
        }
    }
}

impl StateHash for Climate {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_u64(self.computed_at);
        self.temperature.hash_state(h);
        self.fertility.hash_state(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onde_saisonniere() {
        assert_eq!(season_wave(0.0), 1.0);
        assert_eq!(season_wave(0.5), -1.0);
        assert_eq!(season_wave(1.0), 1.0);
        assert!(season_wave(0.25).abs() < 1e-12);
        for i in 0..1000 {
            let x = i as f64 / 137.0;
            let v = season_wave(x);
            assert!((-1.0..=1.0).contains(&v));
            assert!((season_wave(x + 1.0) - v).abs() < 1e-9);
            // Continuité.
            assert!((season_wave(x + 1e-6) - v).abs() < 1e-4);
        }
    }

    #[test]
    fn derive_bornee_et_lisse() {
        for i in 0..1000 {
            let t = i as f64 * 0.013;
            let v = drift_noise(5, t);
            assert!((-1.0..=1.0).contains(&v));
            assert!((drift_noise(5, t + 1e-6) - v).abs() < 1e-4);
        }
        assert_ne!(drift_noise(1, 0.5), drift_noise(2, 0.5));
    }

    fn planet() -> (Planet, WorldParams) {
        let wp = WorldParams {
            width: 32,
            height: 20,
            ..WorldParams::default()
        };
        (Planet::generate(3, &wp), wp)
    }

    #[test]
    fn climat_fixe_egal_a_la_base() {
        let (planet, wp) = planet();
        let cp = ClimateParams {
            mode: ClimateMode::Fixed,
            ..ClimateParams::default()
        };
        let c = Climate::compute(1, &planet, &wp, &cp, 12345);
        assert_eq!(c.temperature, planet.temperature);
        assert_eq!(c.fertility, planet.fertility);
        assert!(!Climate::due(&cp, 0));
    }

    #[test]
    fn saisons_opposees() {
        let (planet, wp) = planet();
        let cp = ClimateParams::default();
        let summer = Climate::compute(1, &planet, &wp, &cp, 0);
        let winter = Climate::compute(1, &planet, &wp, &cp, cp.seasonal_period as u64 / 2);
        let north = planet.grid.index(3, 1) as usize;
        let south = planet.grid.index(3, 18) as usize;
        assert!(summer.temperature[north] > winter.temperature[north] + 10.0);
        assert!(summer.temperature[south] < winter.temperature[south] - 10.0);
    }

    #[test]
    fn decalage_global() {
        let (planet, wp) = planet();
        let cp = ClimateParams {
            mode: ClimateMode::Fixed,
            global_offset: -5.0,
            ..ClimateParams::default()
        };
        let c = Climate::compute(1, &planet, &wp, &cp, 0);
        for i in 0..planet.len() {
            assert!((c.temperature[i] - (planet.temperature[i] - 5.0)).abs() < 1e-12);
        }
    }
}
