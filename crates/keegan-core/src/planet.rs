//! Planète : relief, climat (fixe à l'étape 1), fertilité et biomes.
//!
//! La génération est entièrement déterministe : elle dépend seulement de la
//! graine et de [`WorldParams`], via le bruit maison de [`crate::noise`].

use std::collections::VecDeque;

use crate::biome::Biome;
use crate::hash::{StateHash, StateHasher};
use crate::hex::{HexGrid, HexIndex, NO_HEX};
use crate::noise::FractalNoise;
use crate::params::WorldParams;
use crate::rng::mix64;

/// Nature du terrain, qui détermine le déplacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Terrain {
    /// Infranchissable.
    Ocean = 0,
    /// Terre ordinaire.
    Plain = 1,
    /// Terre coûteuse à traverser.
    Mountain = 2,
}

impl Terrain {
    pub fn is_passable(self) -> bool {
        self != Terrain::Ocean
    }
}

/// Une planète générée. Tous les champs sont des tableaux plats indexés par
/// [`HexIndex`].
#[derive(Clone, Debug)]
pub struct Planet {
    pub grid: HexGrid,
    pub terrain: Vec<Terrain>,
    /// Altitude normalisée : dans `[0, 1]` sur terre (0 = niveau de la mer, 1 = point
    /// culminant), dans `[-1, 0)` pour l'océan (profondeur).
    pub altitude: Vec<f64>,
    /// Température en °C.
    pub temperature: Vec<f64>,
    /// Humidité normalisée dans `[0, 1]`.
    pub humidity: Vec<f64>,
    /// Fertilité normalisée dans `[0, 1]` (0 sur l'océan).
    pub fertility: Vec<f64>,
    pub biome: Vec<Biome>,
    /// Distance à l'océan le plus proche, en hex (`u32::MAX` s'il n'y a pas d'océan).
    pub ocean_distance: Vec<u32>,
}

/// Flux de bruit (sous-graines) utilisés par la génération.
const STREAM_RELIEF: u64 = 1;
const STREAM_TEMPERATURE: u64 = 2;
const STREAM_HUMIDITY: u64 = 3;

impl Planet {
    /// Génère une planète. Les paramètres doivent avoir été validés.
    pub fn generate(seed: u64, p: &WorldParams) -> Planet {
        let grid = HexGrid::new(p.width, p.height, p.wrap_x);
        let n = grid.len();
        // Largeur de la carte en unités du repère cartésien (avec le demi-décalage).
        let width = p.width as f64;
        let sub = |stream: u64| mix64(seed ^ mix64(stream));
        let relief = FractalNoise::new(
            sub(STREAM_RELIEF),
            width,
            p.relief_cells,
            p.noise_octaves,
            0.5,
            p.wrap_x,
        );
        let temp_noise = FractalNoise::new(
            sub(STREAM_TEMPERATURE),
            width,
            p.relief_cells * 2,
            3,
            0.5,
            p.wrap_x,
        );
        let hum_noise = FractalNoise::new(
            sub(STREAM_HUMIDITY),
            width,
            p.relief_cells * 2,
            p.noise_octaves,
            0.5,
            p.wrap_x,
        );

        // 1. Relief brut.
        let raw: Vec<f64> = (0..n as HexIndex)
            .map(|i| {
                let (x, y) = grid.center(i);
                relief.sample(x, y)
            })
            .collect();

        // 2. Niveau de la mer par rang : les `k` hexagones les plus bas sont l'océan.
        //    Tri par (altitude, index) : ordre total et déterministe.
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_by(|&a, &b| raw[a as usize].total_cmp(&raw[b as usize]).then(a.cmp(&b)));
        let ocean_count = ((p.ocean_fraction * n as f64) + 0.5).floor() as usize;
        let ocean_count = ocean_count.min(n - 1);
        let mut is_ocean = vec![false; n];
        for &i in &order[..ocean_count] {
            is_ocean[i as usize] = true;
        }
        let min = raw[order[0] as usize];
        let max = raw[order[n - 1] as usize];
        let sea = raw[order[ocean_count] as usize];

        let mut altitude = vec![0.0; n];
        let mut terrain = vec![Terrain::Plain; n];
        for i in 0..n {
            if is_ocean[i] {
                terrain[i] = Terrain::Ocean;
                altitude[i] = if sea > min {
                    -((sea - raw[i]) / (sea - min)).max(1e-9)
                } else {
                    -1.0
                };
            } else {
                altitude[i] = if max > sea {
                    (raw[i] - sea) / (max - sea)
                } else {
                    0.0
                };
                if altitude[i] >= p.mountain_altitude {
                    terrain[i] = Terrain::Mountain;
                }
            }
        }

        // 3. Distance à l'océan (parcours en largeur multi-sources, ordre fixe).
        let ocean_distance = ocean_distances(&grid, &is_ocean);

        // 4. Climat fixe.
        let mut temperature = vec![0.0; n];
        let mut humidity = vec![0.0; n];
        let mut fertility = vec![0.0; n];
        let mut biome = vec![Biome::Ocean; n];
        for i in 0..n {
            let idx = i as HexIndex;
            let (x, y) = grid.center(idx);
            let lat = grid.latitude(idx);
            let sea_level_temp = p.temp_pole + (p.temp_equator - p.temp_pole) * (1.0 - lat * lat);
            let local = p.temp_noise * (2.0 * temp_noise.sample(x, y) - 1.0);
            let t = sea_level_temp - p.temp_lapse * altitude[i].max(0.0) + local;
            temperature[i] = t;

            let h = if is_ocean[i] {
                1.0
            } else {
                let d = ocean_distance[i] as f64;
                let coast = 1.0 - (d / p.coast_humidity_range).min(1.0);
                p.coast_humidity_weight * coast
                    + (1.0 - p.coast_humidity_weight) * hum_noise.sample(x, y)
            };
            humidity[i] = h.clamp(0.0, 1.0);

            if !is_ocean[i] {
                fertility[i] = fertility_of(t, humidity[i], altitude[i], p);
            }
            biome[i] =
                Biome::classify(is_ocean[i], terrain[i] == Terrain::Mountain, t, humidity[i]);
        }

        Planet {
            grid,
            terrain,
            altitude,
            temperature,
            humidity,
            fertility,
            biome,
            ocean_distance,
        }
    }

    pub fn len(&self) -> usize {
        self.grid.len()
    }

    pub fn is_empty(&self) -> bool {
        self.grid.is_empty()
    }

    #[inline]
    pub fn is_passable(&self, i: HexIndex) -> bool {
        self.terrain[i as usize].is_passable()
    }

    /// Nombre d'hexagones de terre.
    pub fn land_count(&self) -> usize {
        self.terrain.iter().filter(|t| t.is_passable()).count()
    }
}

/// Fertilité d'un hexagone de terre, dans `[0, 1]` : produit d'un facteur thermique
/// (parabole centrée sur l'optimum), de l'humidité et d'un facteur d'altitude.
pub fn fertility_of(temperature: f64, humidity: f64, altitude: f64, p: &WorldParams) -> f64 {
    let dt = (temperature - p.fertility_temp_optimum) / p.fertility_temp_range;
    let tf = (1.0 - dt * dt).max(0.0);
    let af = 1.0 - p.fertility_altitude_loss * altitude.max(0.0);
    (tf * humidity * af).clamp(0.0, 1.0)
}

fn ocean_distances(grid: &HexGrid, is_ocean: &[bool]) -> Vec<u32> {
    let n = grid.len();
    let mut dist = vec![u32::MAX; n];
    let mut queue = VecDeque::new();
    for i in 0..n {
        if is_ocean[i] {
            dist[i] = 0;
            queue.push_back(i as HexIndex);
        }
    }
    while let Some(i) = queue.pop_front() {
        let d = dist[i as usize] + 1;
        for &j in grid.neighbors(i) {
            if j != NO_HEX && dist[j as usize] == u32::MAX {
                dist[j as usize] = d;
                queue.push_back(j);
            }
        }
    }
    dist
}

impl StateHash for Planet {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_u32(self.grid.width());
        h.write_u32(self.grid.height());
        h.write_bool(self.grid.wrap_x());
        for i in 0..self.len() {
            h.write_u8(self.terrain[i] as u8);
            h.write_f64(self.altitude[i]);
            h.write_f64(self.temperature[i]);
            h.write_f64(self.humidity[i]);
            h.write_f64(self.fertility[i]);
            h.write_u8(self.biome[i] as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> WorldParams {
        WorldParams {
            width: 48,
            height: 30,
            ..WorldParams::default()
        }
    }

    #[test]
    fn deterministe() {
        let a = Planet::generate(17, &small());
        let b = Planet::generate(17, &small());
        assert_eq!(a.state_hash(), b.state_hash());
        let c = Planet::generate(18, &small());
        assert_ne!(a.state_hash(), c.state_hash());
    }

    #[test]
    fn fraction_d_ocean_respectee() {
        let p = small();
        let planet = Planet::generate(3, &p);
        let ocean = planet.len() - planet.land_count();
        let expected = (p.ocean_fraction * planet.len() as f64).round() as usize;
        assert_eq!(ocean, expected);
    }

    #[test]
    fn champs_bornes_et_coherents() {
        let planet = Planet::generate(5, &small());
        let mut has_mountain = false;
        for i in 0..planet.len() {
            assert!((0.0..=1.0).contains(&planet.humidity[i]));
            assert!((0.0..=1.0).contains(&planet.fertility[i]));
            assert!((-1.0..=1.0).contains(&planet.altitude[i]));
            match planet.terrain[i] {
                Terrain::Ocean => {
                    assert!(planet.altitude[i] < 0.0);
                    assert_eq!(planet.fertility[i], 0.0);
                    assert_eq!(planet.ocean_distance[i], 0);
                    assert_eq!(planet.biome[i], Biome::Ocean);
                }
                Terrain::Mountain => {
                    has_mountain = true;
                    assert!(planet.altitude[i] >= 0.6);
                }
                Terrain::Plain => assert!(planet.ocean_distance[i] >= 1),
            }
        }
        assert!(has_mountain);
        assert!(planet.fertility.iter().any(|&f| f > 0.3));
    }

    #[test]
    fn plus_froid_aux_poles() {
        let p = WorldParams {
            temp_noise: 0.0,
            ..small()
        };
        let planet = Planet::generate(8, &p);
        let g = &planet.grid;
        let avg_row = |row: u32| {
            let mut s = 0.0;
            for col in 0..g.width() {
                let i = g.index(col, row) as usize;
                s += planet.temperature[i] + p.temp_lapse * planet.altitude[i].max(0.0);
            }
            s / g.width() as f64
        };
        let equator = avg_row(g.height() / 2);
        let pole = avg_row(0);
        assert!(equator > pole + 30.0, "équateur {equator}, pôle {pole}");
    }

    #[test]
    fn sans_ocean() {
        let p = WorldParams {
            ocean_fraction: 0.0,
            ..small()
        };
        let planet = Planet::generate(1, &p);
        assert_eq!(planet.land_count(), planet.len());
        assert!(planet.ocean_distance.iter().all(|&d| d == u32::MAX));
    }
}
