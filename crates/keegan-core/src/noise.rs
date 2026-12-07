//! Bruit de valeurs fractal (fBm), écrit dans le projet pour rester déterministe.
//!
//! - Chaque nœud d'un réseau carré reçoit une valeur dans `[0, 1)` obtenue en
//!   hachant `(graine, octave, ix, iy)` : aucun état aléatoire n'est consommé.
//! - L'interpolation utilise le polynôme `3t² − 2t³` : seulement `+ − ×`.
//! - Le bruit peut être **périodique en x** pour suivre le bouclage horizontal :
//!   à chaque octave, le nombre de cellules du réseau sur la largeur est entier.

use crate::rng::mix64;

/// Paramètres d'un bruit fractal sur une carte de largeur `width` (en unités de carte).
#[derive(Clone, Debug)]
pub struct FractalNoise {
    seed: u64,
    /// Largeur de la carte, dans la même unité que les coordonnées passées à `sample`.
    width: f64,
    /// Nombre de cellules du réseau sur la largeur à l'octave 0.
    base_cells: u32,
    octaves: u32,
    /// Facteur d'amplitude entre deux octaves (typiquement 0.5).
    persistence: f64,
    periodic_x: bool,
}

/// Polynôme de lissage d'Hermite `3t² − 2t³`.
#[inline]
pub fn smoothstep(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl FractalNoise {
    /// Crée un bruit. `base_cells ≥ 1`, `octaves ≥ 1`.
    pub fn new(
        seed: u64,
        width: f64,
        base_cells: u32,
        octaves: u32,
        persistence: f64,
        periodic_x: bool,
    ) -> Self {
        assert!(base_cells >= 1 && (1..=16).contains(&octaves) && width > 0.0);
        FractalNoise {
            seed,
            width,
            base_cells,
            octaves,
            persistence,
            periodic_x,
        }
    }

    /// Valeur pseudo-aléatoire d'un nœud du réseau, dans `[0, 1)`.
    fn lattice(&self, octave: u32, ix: i64, iy: i64) -> f64 {
        let mut h = mix64(self.seed ^ (octave as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        h = mix64(h ^ (ix as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
        h = mix64(h ^ (iy as u64).wrapping_mul(0x1656_67B1_9E37_79F9));
        (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Bruit de valeurs d'une seule octave en `(x, y)` exprimés en cellules.
    fn value(&self, octave: u32, x: f64, y: f64, period: i64) -> f64 {
        let fx = x.floor();
        let fy = y.floor();
        let tx = smoothstep(x - fx);
        let ty = smoothstep(y - fy);
        let mut ix0 = fx as i64;
        let iy0 = fy as i64;
        let mut ix1 = ix0 + 1;
        if self.periodic_x {
            ix0 = ix0.rem_euclid(period);
            ix1 = ix1.rem_euclid(period);
        }
        let v00 = self.lattice(octave, ix0, iy0);
        let v10 = self.lattice(octave, ix1, iy0);
        let v01 = self.lattice(octave, ix0, iy0 + 1);
        let v11 = self.lattice(octave, ix1, iy0 + 1);
        lerp(lerp(v00, v10, tx), lerp(v01, v11, tx), ty)
    }

    /// Valeur du bruit en `(x, y)` (unités de carte), dans `[0, 1]`.
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        let mut total = 0.0;
        let mut amp = 1.0;
        let mut amp_sum = 0.0;
        let mut cells = self.base_cells as i64;
        for octave in 0..self.octaves {
            let scale = cells as f64 / self.width;
            total += amp * self.value(octave, x * scale, y * scale, cells);
            amp_sum += amp;
            amp *= self.persistence;
            cells *= 2;
        }
        total / amp_sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borne_et_deterministe() {
        let n = FractalNoise::new(5, 64.0, 4, 5, 0.5, true);
        let n2 = FractalNoise::new(5, 64.0, 4, 5, 0.5, true);
        for i in 0..500 {
            let x = i as f64 * 0.37;
            let y = i as f64 * 0.11;
            let v = n.sample(x, y);
            assert!((0.0..=1.0).contains(&v));
            assert_eq!(v.to_bits(), n2.sample(x, y).to_bits());
        }
    }

    #[test]
    fn graines_differentes() {
        let a = FractalNoise::new(1, 64.0, 4, 3, 0.5, false);
        let b = FractalNoise::new(2, 64.0, 4, 3, 0.5, false);
        let diff = (0..100)
            .filter(|&i| a.sample(i as f64 * 0.6, 3.3) != b.sample(i as f64 * 0.6, 3.3))
            .count();
        assert!(diff > 90);
    }

    #[test]
    fn periodique_en_x() {
        let w = 50.0;
        let n = FractalNoise::new(9, w, 3, 4, 0.5, true);
        for i in 0..50 {
            let x = i as f64 * 0.9;
            let y = i as f64 * 0.4;
            let a = n.sample(x, y);
            let b = n.sample(x + w, y);
            assert!((a - b).abs() < 1e-12, "{a} != {b}");
        }
    }

    #[test]
    fn continu() {
        let n = FractalNoise::new(3, 40.0, 4, 4, 0.5, false);
        for i in 0..200 {
            let x = i as f64 * 0.2;
            let a = n.sample(x, 7.0);
            let b = n.sample(x + 1e-6, 7.0);
            assert!((a - b).abs() < 1e-3);
        }
    }

    #[test]
    fn smoothstep_bornes() {
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(1.0), 1.0);
        assert_eq!(smoothstep(0.5), 0.5);
    }
}
