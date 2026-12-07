//! Hachage de l'état de simulation (FNV-1a 64 bits).
//!
//! Sert au test de déterminisme : deux états identiques bit à bit donnent le même
//! hash. Les flottants sont hachés par leur représentation binaire (`to_bits`).
//! Ce hachage n'a pas de prétention cryptographique.

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// Accumulateur de hash FNV-1a.
#[derive(Clone, Debug)]
pub struct StateHasher {
    h: u64,
}

impl Default for StateHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHasher {
    pub fn new() -> Self {
        StateHasher { h: FNV_OFFSET }
    }

    #[inline]
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.h ^= b as u64;
            self.h = self.h.wrapping_mul(FNV_PRIME);
        }
    }

    #[inline]
    pub fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    #[inline]
    pub fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_f64(&mut self, v: f64) {
        self.write_u64(v.to_bits());
    }

    #[inline]
    pub fn write_bool(&mut self, v: bool) {
        self.write_u8(v as u8);
    }

    pub fn finish(&self) -> u64 {
        self.h
    }
}

/// Un objet dont l'état peut être haché de façon déterministe.
pub trait StateHash {
    fn hash_state(&self, h: &mut StateHasher);

    /// Hash de cet objet seul.
    fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        self.hash_state(&mut h);
        h.finish()
    }
}

impl StateHash for f64 {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_f64(*self);
    }
}

impl<T: StateHash> StateHash for [T] {
    fn hash_state(&self, h: &mut StateHasher) {
        h.write_u64(self.len() as u64);
        for x in self {
            x.hash_state(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vecteurs_fnv1a_connus() {
        let mut h = StateHasher::new();
        h.write_bytes(b"");
        assert_eq!(h.finish(), 0xCBF2_9CE4_8422_2325);
        let mut h = StateHasher::new();
        h.write_bytes(b"a");
        assert_eq!(h.finish(), 0xAF63_DC4C_8601_EC8C);
        let mut h = StateHasher::new();
        h.write_bytes(b"foobar");
        assert_eq!(h.finish(), 0x8594_4171_F739_67E8);
    }

    #[test]
    fn flottants_par_leurs_bits() {
        // 0.0 et -0.0 sont égaux mais n'ont pas la même représentation.
        assert_ne!(0.0f64.state_hash(), (-0.0f64).state_hash());
        assert_eq!(1.5f64.state_hash(), 1.5f64.state_hash());
    }

    #[test]
    fn la_longueur_compte() {
        let a: &[f64] = &[1.0, 2.0];
        let b: &[f64] = &[1.0, 2.0, 0.0];
        assert_ne!(a.state_hash(), b.state_hash());
    }
}
