//! Décision : ce qu'une créature fait à chaque tick, à partir de ce qu'elle perçoit.
//!
//! Le moteur construit une [`Perception`] et la passe à une [`DecisionPolicy`].
//! La politique actuelle, [`RuleBased`], suit des règles simples ; elle pourra être
//! remplacée par un réseau de neurones évolué sans toucher au reste du moteur.

use crate::hex::HexIndex;
use crate::params::BehaviorParams;
use crate::rng::Rng;

/// Ce qu'une créature sait d'un hexagone visible (terre seulement : l'océan n'est
/// jamais présenté).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellView {
    pub hex: HexIndex,
    /// Distance depuis la créature, en hex.
    pub distance: u32,
    /// Biomasse végétale, en E.
    pub biomass: f64,
    /// Nombre d'autres créatures présentes (la créature elle-même exclue).
    pub occupants: u32,
}

/// Perception d'une créature pour un tick.
#[derive(Clone, Copy, Debug)]
pub struct Perception<'a> {
    /// Hexagone où se trouve la créature.
    pub here: HexIndex,
    /// Réserve d'énergie actuelle et maximale, en E.
    pub energy: f64,
    pub energy_capacity: f64,
    /// Hexagones de terre dans le rayon de vision (centre compris), dans l'ordre
    /// fixe de [`crate::hex::HexGrid::disk`].
    pub cells: &'a [CellView],
}

/// Action choisie pour un tick. Le moteur se charge de l'exécuter (déplacement
/// pas à pas limité par les points de mouvement, puis broutage sur place).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Rester sur place et brouter.
    Stay,
    /// Se diriger vers cet hexagone, puis brouter là où l'on s'arrête.
    MoveToward(HexIndex),
}

/// Interface de décision. Une politique doit être déterministe : son seul
/// aléa vient du générateur fourni.
pub trait DecisionPolicy {
    fn decide(&self, perception: &Perception, rng: &mut Rng) -> Action;
}

/// Politique à règles simples : aller vers l'hexagone qui offre le plus de
/// nourriture par occupant, corrigé de la distance ; errer au hasard si rien
/// d'intéressant n'est visible.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleBased {
    pub params: BehaviorParams,
}

impl RuleBased {
    pub fn new(params: BehaviorParams) -> Self {
        RuleBased { params }
    }

    /// Intérêt d'un hexagone, en E.
    pub fn score(&self, c: &CellView) -> f64 {
        c.biomass / (1.0 + c.occupants as f64) - self.params.travel_penalty * c.distance as f64
    }
}

impl DecisionPolicy for RuleBased {
    fn decide(&self, p: &Perception, rng: &mut Rng) -> Action {
        // L'hexagone courant est le candidat par défaut : on ne bouge que pour mieux.
        let mut best = p.here;
        let mut best_score = p
            .cells
            .iter()
            .find(|c| c.hex == p.here)
            .map_or(f64::NEG_INFINITY, |c| self.score(c));
        for c in p.cells {
            let s = self.score(c);
            if s > best_score {
                best_score = s;
                best = c.hex;
            }
        }
        if best_score >= self.params.min_interest {
            return if best == p.here {
                Action::Stay
            } else {
                Action::MoveToward(best)
            };
        }
        // Rien d'intéressant : errance vers un voisin de terre au hasard.
        let neighbors = p.cells.iter().filter(|c| c.distance == 1).count() as u64;
        if neighbors == 0 {
            return Action::Stay;
        }
        let k = rng.below(neighbors) as usize;
        let target = p
            .cells
            .iter()
            .filter(|c| c.distance == 1)
            .nth(k)
            .map(|c| c.hex)
            .unwrap_or(p.here);
        Action::MoveToward(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(hex: HexIndex, distance: u32, biomass: f64, occupants: u32) -> CellView {
        CellView {
            hex,
            distance,
            biomass,
            occupants,
        }
    }

    fn perception(cells: &[CellView]) -> Perception<'_> {
        Perception {
            here: 0,
            energy: 10.0,
            energy_capacity: 40.0,
            cells,
        }
    }

    #[test]
    fn reste_si_le_plus_riche_est_ici() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [
            cell(0, 0, 20.0, 0),
            cell(1, 1, 21.0, 0),
            cell(2, 2, 15.0, 0),
        ];
        let mut rng = Rng::new(1);
        assert_eq!(policy.decide(&perception(&cells), &mut rng), Action::Stay);
    }

    #[test]
    fn va_vers_la_nourriture() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 1.0, 0), cell(1, 1, 3.0, 0), cell(2, 2, 30.0, 0)];
        let mut rng = Rng::new(1);
        assert_eq!(
            policy.decide(&perception(&cells), &mut rng),
            Action::MoveToward(2)
        );
    }

    #[test]
    fn evite_la_foule() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 20.0, 4), cell(1, 1, 18.0, 0)];
        let mut rng = Rng::new(1);
        assert_eq!(
            policy.decide(&perception(&cells), &mut rng),
            Action::MoveToward(1)
        );
    }

    #[test]
    fn erre_quand_tout_est_vide() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [
            cell(0, 0, 0.0, 0),
            cell(1, 1, 0.1, 0),
            cell(2, 1, 0.1, 0),
            cell(3, 2, 0.2, 0),
        ];
        let mut rng = Rng::new(5);
        let mut seen = [false; 4];
        for _ in 0..50 {
            match policy.decide(&perception(&cells), &mut rng) {
                Action::MoveToward(h) => seen[h as usize] = true,
                Action::Stay => panic!("devrait errer"),
            }
        }
        assert_eq!(seen, [false, true, true, false]);
    }

    #[test]
    fn isole_reste_sur_place() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 0.0, 0)];
        let mut rng = Rng::new(5);
        assert_eq!(policy.decide(&perception(&cells), &mut rng), Action::Stay);
    }
}
