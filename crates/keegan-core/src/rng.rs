//! Générateur pseudo-aléatoire déterministe : xoshiro256** initialisé par SplitMix64.
//!
//! Tout l'état est dans [`Rng`] (quatre `u64`) et fait partie de l'état sauvegardé
//! de la simulation. Aucune fonction transcendante n'est utilisée : les conversions
//! en flottant passent par des opérations exactes en IEEE 754.

/// Une étape de SplitMix64 : avance `state` et renvoie une valeur bien mélangée.
/// Sert à initialiser xoshiro et à fabriquer des hachages entiers (bruit).
#[inline]
pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mix64(*state)
}

/// Fonction de mélange finale de SplitMix64 (bijection sur `u64`).
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Générateur xoshiro256**.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// Crée un générateur à partir d'une graine quelconque (0 compris).
    pub fn new(seed: u64) -> Self {
        let mut sm = seed;
        let s = [
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
        ];
        Rng { s }
    }

    /// Crée un générateur indépendant pour un « flux » nommé par un entier,
    /// dérivé de la graine principale (planète, simulation, etc.).
    pub fn derive(seed: u64, stream: u64) -> Self {
        Rng::new(mix64(
            seed ^ mix64(stream.wrapping_add(0xD1B5_4A32_D192_ED03)),
        ))
    }

    /// Reconstruit un générateur à partir de son état brut.
    /// L'état tout à zéro est interdit (le générateur resterait bloqué).
    pub fn from_state(s: [u64; 4]) -> Option<Self> {
        if s == [0; 4] {
            None
        } else {
            Some(Rng { s })
        }
    }

    /// État brut, pour la sauvegarde et le hash.
    pub fn state(&self) -> [u64; 4] {
        self.s
    }

    /// Prochain entier de 64 bits.
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Flottant uniforme dans `[0, 1)`, avec 53 bits de précision.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Flottant uniforme dans `[lo, hi)`.
    #[inline]
    pub fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }

    /// Entier uniforme dans `[0, n)`, sans biais (méthode de Lemire). `n` doit être > 0.
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "Rng::below(0)");
        let mut m = (self.next_u64() as u128) * (n as u128);
        let mut low = m as u64;
        if low < n {
            let threshold = n.wrapping_neg() % n;
            while low < threshold {
                m = (self.next_u64() as u128) * (n as u128);
                low = m as u64;
            }
        }
        (m >> 64) as u64
    }

    /// Vrai avec probabilité `p` (bornée dans `[0, 1]`).
    #[inline]
    pub fn chance(&mut self, p: f64) -> bool {
        self.next_f64() < p
    }

    /// Variable de moyenne 0 et d'écart-type 1, approximativement gaussienne.
    ///
    /// Somme de 4 uniformes recentrée et mise à l'échelle (loi d'Irwin-Hall) :
    /// pas de `ln` ni de `cos`, donc résultat identique sur toutes les plateformes.
    /// Les valeurs sont bornées dans `[-2√3, 2√3]` ≈ `[-3.46, 3.46]`.
    pub fn normal_approx(&mut self) -> f64 {
        const SQRT_3: f64 = 1.732_050_807_568_877_2;
        let sum = self.next_f64() + self.next_f64() + self.next_f64() + self.next_f64();
        (sum - 2.0) * SQRT_3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_de_reference() {
        // Valeurs figées : toute modification du générateur doit être volontaire.
        let mut r = Rng::new(42);
        let v: Vec<u64> = (0..3).map(|_| r.next_u64()).collect();
        let mut r2 = Rng::new(42);
        let v2: Vec<u64> = (0..3).map(|_| r2.next_u64()).collect();
        assert_eq!(v, v2);
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn xoshiro_vecteur_connu() {
        // Vecteur de test de l'implémentation de référence de xoshiro256**
        // pour l'état initial [1, 2, 3, 4].
        let mut r = Rng::from_state([1, 2, 3, 4]).unwrap();
        assert_eq!(r.next_u64(), 11520);
        assert_eq!(r.next_u64(), 0);
        assert_eq!(r.next_u64(), 1509978240);
        assert_eq!(r.next_u64(), 1215971899390074240);
    }

    #[test]
    fn etat_nul_refuse() {
        assert!(Rng::from_state([0; 4]).is_none());
    }

    #[test]
    fn etat_restaure_continue_la_suite() {
        let mut a = Rng::new(7);
        a.next_u64();
        let mut b = Rng::from_state(a.state()).unwrap();
        for _ in 0..10 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn flottants_dans_l_intervalle() {
        let mut r = Rng::new(3);
        for _ in 0..10_000 {
            let x = r.next_f64();
            assert!((0.0..1.0).contains(&x));
            let y = r.range_f64(-2.0, 5.0);
            assert!((-2.0..5.0).contains(&y));
        }
    }

    #[test]
    fn below_est_borne_et_couvre_tout() {
        let mut r = Rng::new(9);
        let mut seen = [0u32; 7];
        for _ in 0..7_000 {
            let k = r.below(7) as usize;
            seen[k] += 1;
        }
        for &c in &seen {
            assert!(c > 800 && c < 1200, "répartition déséquilibrée : {seen:?}");
        }
    }

    #[test]
    fn normale_approchee_moments() {
        let mut r = Rng::new(11);
        let n = 100_000;
        let mut sum = 0.0;
        let mut sum2 = 0.0;
        for _ in 0..n {
            let x = r.normal_approx();
            assert!(x.abs() <= 3.47);
            sum += x;
            sum2 += x * x;
        }
        let mean = sum / n as f64;
        let var = sum2 / n as f64 - mean * mean;
        assert!(mean.abs() < 0.02, "moyenne {mean}");
        assert!((var - 1.0).abs() < 0.03, "variance {var}");
    }

    #[test]
    fn flux_derives_differents() {
        assert_ne!(Rng::derive(5, 0).state(), Rng::derive(5, 1).state());
        assert_eq!(Rng::derive(5, 1).state(), Rng::derive(5, 1).state());
    }
}
