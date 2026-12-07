//! Grille hexagonale « pointy-top ».
//!
//! - Les coordonnées publiques sont **axiales** `(q, r)`.
//! - Le stockage est un **tableau plat** d'une grille rectangulaire `width × height`
//!   en lignes décalées « odd-r » (les lignes impaires sont décalées d'un demi-hexagone
//!   vers la droite). L'index d'un hexagone est `row * width + col`.
//! - Le **bouclage horizontal** (optionnel) relie la colonne `width - 1` à la colonne 0.
//!   Il n'y a jamais de bouclage vertical (les pôles sont des bords).
//!
//! Tous les parcours (voisins, disques) suivent un ordre fixe, documenté ci-dessous.

/// Index d'un hexagone dans les tableaux plats.
pub type HexIndex = u32;

/// Valeur sentinelle « pas de voisin » dans la table des voisins.
pub const NO_HEX: HexIndex = u32::MAX;

/// Coordonnées axiales d'un hexagone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Axial {
    pub q: i32,
    pub r: i32,
}

impl Axial {
    pub const fn new(q: i32, r: i32) -> Self {
        Axial { q, r }
    }

    /// Distance hexagonale sans bouclage.
    pub fn distance(self, other: Axial) -> u32 {
        let dq = self.q - other.q;
        let dr = self.r - other.r;
        ((dq.abs() + (dq + dr).abs() + dr.abs()) / 2) as u32
    }
}

/// Les six directions axiales, dans l'ordre utilisé partout :
/// est, nord-est, nord-ouest, ouest, sud-ouest, sud-est
/// (le « nord » est la ligne d'index inférieur).
pub const DIRECTIONS: [Axial; 6] = [
    Axial::new(1, 0),
    Axial::new(1, -1),
    Axial::new(0, -1),
    Axial::new(-1, 0),
    Axial::new(-1, 1),
    Axial::new(0, 1),
];

/// √3 / 2 : hauteur d'une ligne d'hexagones pour une largeur d'hexagone égale à 1.
pub const ROW_HEIGHT: f64 = 0.866_025_403_784_438_6;

/// Grille hexagonale rectangulaire.
#[derive(Clone, Debug)]
pub struct HexGrid {
    width: u32,
    height: u32,
    wrap_x: bool,
    /// Table précalculée des 6 voisins de chaque hexagone (`NO_HEX` si hors carte).
    neighbors: Vec<[HexIndex; 6]>,
}

impl HexGrid {
    /// Crée une grille. `width` et `height` doivent être ≥ 2.
    pub fn new(width: u32, height: u32, wrap_x: bool) -> Self {
        assert!(width >= 2 && height >= 2, "grille trop petite");
        assert!(
            (width as u64) * (height as u64) < NO_HEX as u64,
            "grille trop grande"
        );
        let mut grid = HexGrid {
            width,
            height,
            wrap_x,
            neighbors: Vec::new(),
        };
        let n = grid.len();
        let mut neighbors = Vec::with_capacity(n);
        for i in 0..n as HexIndex {
            let a = grid.to_axial(i);
            let mut row = [NO_HEX; 6];
            for (slot, d) in row.iter_mut().zip(DIRECTIONS.iter()) {
                if let Some(j) = grid.from_axial(Axial::new(a.q + d.q, a.r + d.r)) {
                    *slot = j;
                }
            }
            neighbors.push(row);
        }
        grid.neighbors = neighbors;
        grid
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn wrap_x(&self) -> bool {
        self.wrap_x
    }

    /// Nombre total d'hexagones.
    pub fn len(&self) -> usize {
        (self.width * self.height) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Index à partir de (colonne, ligne) de la grille décalée.
    pub fn index(&self, col: u32, row: u32) -> HexIndex {
        debug_assert!(col < self.width && row < self.height);
        row * self.width + col
    }

    /// (colonne, ligne) d'un index.
    pub fn col_row(&self, i: HexIndex) -> (u32, u32) {
        (i % self.width, i / self.width)
    }

    /// Coordonnées axiales d'un index. Avec le bouclage, la colonne reste dans `[0, width)`.
    pub fn to_axial(&self, i: HexIndex) -> Axial {
        let (col, row) = self.col_row(i);
        let (col, row) = (col as i32, row as i32);
        Axial::new(col - (row - (row & 1)) / 2, row)
    }

    /// Index d'une coordonnée axiale, ou `None` si elle est hors de la carte.
    /// Avec le bouclage horizontal, toute colonne est ramenée dans la carte.
    pub fn from_axial(&self, a: Axial) -> Option<HexIndex> {
        if a.r < 0 || a.r >= self.height as i32 {
            return None;
        }
        let mut col = a.q + (a.r - (a.r & 1)) / 2;
        let w = self.width as i32;
        if self.wrap_x {
            col = col.rem_euclid(w);
        } else if col < 0 || col >= w {
            return None;
        }
        Some(self.index(col as u32, a.r as u32))
    }

    /// Les 6 voisins, dans l'ordre de [`DIRECTIONS`] ; `NO_HEX` pour un voisin hors carte.
    #[inline]
    pub fn neighbors(&self, i: HexIndex) -> &[HexIndex; 6] {
        &self.neighbors[i as usize]
    }

    /// Distance hexagonale entre deux index, en tenant compte du bouclage.
    pub fn distance(&self, a: HexIndex, b: HexIndex) -> u32 {
        let pa = self.to_axial(a);
        let pb = self.to_axial(b);
        let d = pa.distance(pb);
        if !self.wrap_x {
            return d;
        }
        let w = self.width as i32;
        let left = pa.distance(Axial::new(pb.q - w, pb.r));
        let right = pa.distance(Axial::new(pb.q + w, pb.r));
        d.min(left).min(right)
    }

    /// Rayon maximal pour lequel un disque ne se recouvre pas lui-même par bouclage.
    pub fn max_disk_radius(&self) -> u32 {
        if self.wrap_x {
            (self.width - 1) / 2
        } else {
            u32::MAX
        }
    }

    /// Comme [`Self::disk`] suivi d'un tri stable par distance, mais sans tri :
    /// `offsets` vient de [`sorted_disk_offsets`] pour le même rayon. L'ordre de
    /// `disk` ne dépend que des décalages axiaux, donc l'ordre trié est le même pour
    /// tous les centres.
    pub fn disk_sorted(
        &self,
        center: HexIndex,
        radius: u32,
        offsets: &[(i32, i32, u32)],
        out: &mut Vec<(HexIndex, u32)>,
    ) {
        assert!(
            radius <= self.max_disk_radius(),
            "rayon trop grand pour la carte"
        );
        out.clear();
        let c = self.to_axial(center);
        for &(dq, dr, d) in offsets {
            if let Some(i) = self.from_axial(Axial::new(c.q + dq, c.r + dr)) {
                out.push((i, d));
            }
        }
    }

    /// Remplit `out` avec les hexagones à distance ≤ `radius` de `center`, et leur distance.
    ///
    /// Ordre : lignes de haut en bas (`dr` de `-radius` à `radius`), puis `dq` croissant.
    /// Le centre est donc au milieu de la liste, pas en premier.
    /// Avec le bouclage, `radius` doit être ≤ [`Self::max_disk_radius`].
    pub fn disk(&self, center: HexIndex, radius: u32, out: &mut Vec<(HexIndex, u32)>) {
        assert!(
            radius <= self.max_disk_radius(),
            "rayon trop grand pour la carte"
        );
        out.clear();
        let c = self.to_axial(center);
        let r = radius as i32;
        for dr in -r..=r {
            let q_min = (-r).max(-dr - r);
            let q_max = r.min(-dr + r);
            for dq in q_min..=q_max {
                if let Some(i) = self.from_axial(Axial::new(c.q + dq, c.r + dr)) {
                    let d = ((dq.abs() + (dq + dr).abs() + dr.abs()) / 2) as u32;
                    out.push((i, d));
                }
            }
        }
    }

    /// Position du centre de l'hexagone dans un repère cartésien où un hexagone
    /// a une largeur de 1 : `x ∈ [0, width + 0.5)`, `y = ligne × √3/2`.
    pub fn center(&self, i: HexIndex) -> (f64, f64) {
        let (col, row) = self.col_row(i);
        let x = col as f64 + if row & 1 == 1 { 0.5 } else { 0.0 };
        (x, row as f64 * ROW_HEIGHT)
    }

    /// Latitude normalisée de la ligne : 0 à l'équateur (milieu), 1 aux pôles (bords).
    pub fn latitude(&self, i: HexIndex) -> f64 {
        let (_, row) = self.col_row(i);
        let y = (row as f64 + 0.5) / self.height as f64; // dans (0, 1)
        let lat = 2.0 * y - 1.0;
        lat.abs()
    }
}

/// Décalages axiaux `(dq, dr, distance)` d'un disque de rayon `radius`, dans l'ordre
/// de [`HexGrid::disk`] trié (de façon stable) par distance croissante.
pub fn sorted_disk_offsets(radius: u32) -> Vec<(i32, i32, u32)> {
    let r = radius as i32;
    let mut out = Vec::new();
    for dr in -r..=r {
        let q_min = (-r).max(-dr - r);
        let q_max = r.min(-dr + r);
        for dq in q_min..=q_max {
            let d = ((dq.abs() + (dq + dr).abs() + dr.abs()) / 2) as u32;
            out.push((dq, dr, d));
        }
    }
    out.sort_by_key(|&(_, _, d)| d);
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn disque_trie_identique_au_tri_du_disque() {
        for wrap in [false, true] {
            let g = HexGrid::new(17, 11, wrap);
            for radius in 0..=4 {
                let offsets = sorted_disk_offsets(radius);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                for c in 0..g.len() as HexIndex {
                    g.disk(c, radius, &mut a);
                    a.sort_by_key(|&(_, d)| d);
                    g.disk_sorted(c, radius, &offsets, &mut b);
                    assert_eq!(a, b);
                }
            }
        }
    }
    use super::*;

    #[test]
    fn axial_aller_retour() {
        for &wrap in &[false, true] {
            let g = HexGrid::new(7, 5, wrap);
            for i in 0..g.len() as HexIndex {
                assert_eq!(g.from_axial(g.to_axial(i)), Some(i));
            }
        }
    }

    #[test]
    fn voisins_sans_bouclage() {
        let g = HexGrid::new(5, 4, false);
        // Coin haut-gauche (ligne paire) : seulement est, sud-est.
        let n = g.neighbors(g.index(0, 0));
        let valid: Vec<_> = n.iter().filter(|&&x| x != NO_HEX).collect();
        assert_eq!(valid.len(), 2);
        // Hexagone intérieur sur une ligne impaire : 6 voisins à distance 1.
        let c = g.index(2, 1);
        for &j in g.neighbors(c) {
            assert_ne!(j, NO_HEX);
            assert_eq!(g.distance(c, j), 1);
        }
        // Voisins d'une ligne impaire (décalée vers la droite).
        let n = g.neighbors(c);
        assert_eq!(n[0], g.index(3, 1)); // est
        assert_eq!(n[1], g.index(3, 0)); // nord-est
        assert_eq!(n[2], g.index(2, 0)); // nord-ouest
        assert_eq!(n[3], g.index(1, 1)); // ouest
        assert_eq!(n[4], g.index(2, 2)); // sud-ouest
        assert_eq!(n[5], g.index(3, 2)); // sud-est
    }

    #[test]
    fn voisinage_symetrique() {
        for &wrap in &[false, true] {
            let g = HexGrid::new(6, 5, wrap);
            for i in 0..g.len() as HexIndex {
                for &j in g.neighbors(i) {
                    if j != NO_HEX {
                        assert!(g.neighbors(j).contains(&i));
                    }
                }
            }
        }
    }

    #[test]
    fn bouclage_horizontal() {
        let g = HexGrid::new(6, 4, true);
        let left = g.index(0, 2);
        let right = g.index(5, 2);
        assert!(g.neighbors(left).contains(&right));
        assert_eq!(g.distance(left, right), 1);
        let g2 = HexGrid::new(6, 4, false);
        assert_eq!(g2.distance(g2.index(0, 2), g2.index(5, 2)), 5);
        // Pas de bouclage vertical.
        assert!(
            g.neighbors(g.index(2, 0))
                .iter()
                .filter(|&&x| x == NO_HEX)
                .count()
                == 2
        );
    }

    #[test]
    fn distance_est_une_metrique() {
        let g = HexGrid::new(9, 7, true);
        let n = g.len() as HexIndex;
        for a in 0..n {
            assert_eq!(g.distance(a, a), 0);
            for b in 0..n {
                assert_eq!(g.distance(a, b), g.distance(b, a));
            }
        }
        for a in (0..n).step_by(5) {
            for b in (0..n).step_by(3) {
                for c in (0..n).step_by(7) {
                    assert!(g.distance(a, c) <= g.distance(a, b) + g.distance(b, c));
                }
            }
        }
    }

    #[test]
    fn disque_complet_et_coherent() {
        let g = HexGrid::new(20, 20, false);
        let mut out = Vec::new();
        let c = g.index(10, 10);
        for radius in 0..4 {
            g.disk(c, radius, &mut out);
            assert_eq!(out.len() as u32, 1 + 3 * radius * (radius + 1));
            for &(i, d) in &out {
                assert_eq!(g.distance(c, i), d);
                assert!(d <= radius);
            }
            let mut ids: Vec<_> = out.iter().map(|x| x.0).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), out.len());
        }
    }

    #[test]
    fn disque_avec_bouclage_et_bord() {
        let g = HexGrid::new(9, 6, true);
        let mut out = Vec::new();
        let c = g.index(0, 0);
        g.disk(c, 3, &mut out);
        let mut ids: Vec<_> = out.iter().map(|x| x.0).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), out.len(), "pas de doublon");
        for &(i, d) in &out {
            assert_eq!(g.distance(c, i), d);
        }
        // Les lignes au-dessus de la ligne 0 n'existent pas : 1 + 3·3·4 - (lignes coupées).
        assert_eq!(out.len(), 4 + 5 + 6 + 7);
    }

    #[test]
    fn latitude() {
        let g = HexGrid::new(4, 10, false);
        assert!(g.latitude(g.index(0, 0)) > 0.85);
        assert!(g.latitude(g.index(0, 5)) < 0.15);
        assert!((g.latitude(g.index(0, 4)) - g.latitude(g.index(0, 5))).abs() < 1e-12);
    }
}
