//! Biomes, déduits du climat et du relief. Ils servent à l'affichage et à
//! l'analyse ; la simulation elle-même utilise la température, l'humidité et la
//! fertilité, pas le biome.

/// Biome d'un hexagone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Biome {
    Ocean = 0,
    Ice = 1,
    Tundra = 2,
    BorealForest = 3,
    Grassland = 4,
    TemperateForest = 5,
    Desert = 6,
    Savanna = 7,
    TropicalForest = 8,
    Mountain = 9,
}

impl Biome {
    /// Tous les biomes, dans l'ordre de leur code.
    pub const ALL: [Biome; 10] = [
        Biome::Ocean,
        Biome::Ice,
        Biome::Tundra,
        Biome::BorealForest,
        Biome::Grassland,
        Biome::TemperateForest,
        Biome::Desert,
        Biome::Savanna,
        Biome::TropicalForest,
        Biome::Mountain,
    ];

    /// Nom lisible (français).
    pub fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "océan",
            Biome::Ice => "glace",
            Biome::Tundra => "toundra",
            Biome::BorealForest => "forêt boréale",
            Biome::Grassland => "prairie",
            Biome::TemperateForest => "forêt tempérée",
            Biome::Desert => "désert",
            Biome::Savanna => "savane",
            Biome::TropicalForest => "forêt tropicale",
            Biome::Mountain => "montagne",
        }
    }

    /// Classe un hexagone de terre (ou d'océan) selon sa température (°C), son
    /// humidité (normalisée) et le fait qu'il soit une montagne.
    pub fn classify(is_ocean: bool, is_mountain: bool, temperature: f64, humidity: f64) -> Biome {
        if is_ocean {
            return Biome::Ocean;
        }
        if temperature < -10.0 || (is_mountain && temperature < -3.0) {
            return Biome::Ice;
        }
        if is_mountain {
            return Biome::Mountain;
        }
        if temperature < 0.0 {
            Biome::Tundra
        } else if temperature < 8.0 {
            if humidity > 0.4 {
                Biome::BorealForest
            } else {
                Biome::Tundra
            }
        } else if temperature < 20.0 {
            if humidity < 0.25 {
                Biome::Desert
            } else if humidity < 0.5 {
                Biome::Grassland
            } else {
                Biome::TemperateForest
            }
        } else if humidity < 0.25 {
            Biome::Desert
        } else if humidity < 0.55 {
            Biome::Savanna
        } else {
            Biome::TropicalForest
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        assert_eq!(Biome::classify(true, false, 25.0, 0.9), Biome::Ocean);
        assert_eq!(Biome::classify(false, false, -20.0, 0.5), Biome::Ice);
        assert_eq!(Biome::classify(false, true, 10.0, 0.5), Biome::Mountain);
        assert_eq!(Biome::classify(false, true, -5.0, 0.5), Biome::Ice);
        assert_eq!(
            Biome::classify(false, false, 28.0, 0.9),
            Biome::TropicalForest
        );
        assert_eq!(Biome::classify(false, false, 28.0, 0.1), Biome::Desert);
        assert_eq!(Biome::classify(false, false, 15.0, 0.4), Biome::Grassland);
        assert_eq!(Biome::classify(false, false, 4.0, 0.6), Biome::BorealForest);
    }

    #[test]
    fn codes_dans_l_ordre() {
        for (i, b) in Biome::ALL.iter().enumerate() {
            assert_eq!(*b as usize, i);
        }
    }
}
