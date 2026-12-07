//! Décision : ce qu'une créature fait à chaque tick, à partir de ce qu'elle perçoit.
//!
//! Le moteur construit une [`Perception`] (hexagones et créatures visibles, déjà
//! filtrées par le camouflage) et la passe à une [`DecisionPolicy`]. La politique
//! actuelle, [`RuleBased`], suit des règles simples ; elle pourra être remplacée
//! par un réseau de neurones évolué sans toucher au reste du moteur.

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

/// Ce qu'une créature sait d'une autre créature qu'elle a repérée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreatureView {
    /// Emplacement de l'autre créature dans le tableau du monde (valable pendant le tick).
    pub slot: u32,
    pub hex: HexIndex,
    pub distance: u32,
    /// Proche parent (pas de prédation entre proches).
    pub kin: bool,
    /// Carnivore capable de la chasser avec une chance au-dessus du seuil de menace.
    pub threat: bool,
    /// Probabilité de succès si la créature attaque celle-ci.
    pub hunt_success: f64,
    /// Énergie que la créature gagnerait en la tuant (digestion et place disponible
    /// comprises), en E.
    pub gain: f64,
}

/// Ce que la créature sait d'elle-même.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelfView {
    pub energy: f64,
    pub energy_capacity: f64,
    pub plant_efficiency: f64,
    /// Prudence : `1 − agressivité`.
    pub prudence: f64,
    /// Coût d'une tentative d'attaque, en E.
    pub attack_cost: f64,
}

/// Perception d'une créature pour un tick.
#[derive(Clone, Copy, Debug)]
pub struct Perception<'a> {
    /// Hexagone où se trouve la créature.
    pub here: HexIndex,
    pub me: SelfView,
    /// Hexagones de terre dans le rayon de vision (centre compris), par distance
    /// croissante puis dans l'ordre fixe de [`crate::hex::HexGrid::disk`].
    pub cells: &'a [CellView],
    /// Créatures repérées, dans le même ordre que les hexagones.
    pub others: &'a [CreatureView],
}

/// Action choisie pour un tick. Le moteur l'exécute : déplacement pas à pas limité
/// par les points de mouvement, attaque éventuelle, puis broutage sur place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Rester sur place et brouter.
    Stay,
    /// Se diriger vers cet hexagone, puis brouter là où l'on s'arrête.
    MoveToward(HexIndex),
    /// Poursuivre la créature de cet emplacement et l'attaquer si elle est à portée.
    Hunt(u32),
    /// S'éloigner de cet hexagone (menace).
    Flee(HexIndex),
}

/// Interface de décision. Une politique doit être déterministe : son seul aléa
/// vient du générateur fourni.
pub trait DecisionPolicy {
    fn decide(&self, perception: &Perception, rng: &mut Rng) -> Action;
}

/// Politique à règles simples :
/// 1. si une menace est repérée, fuir avec une probabilité égale à la prudence ;
/// 2. sinon comparer la meilleure nourriture végétale visible et la meilleure proie
///    (si la créature a faim), chacune corrigée de la distance, et choisir la
///    meilleure ;
/// 3. si rien n'est intéressant, errer vers un voisin au hasard.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleBased {
    pub params: BehaviorParams,
}

impl RuleBased {
    pub fn new(params: BehaviorParams) -> Self {
        RuleBased { params }
    }

    /// Intérêt d'un hexagone pour brouter, en E.
    pub fn plant_score(&self, me: &SelfView, c: &CellView) -> f64 {
        c.biomass * me.plant_efficiency / (1.0 + c.occupants as f64)
            - self.params.travel_penalty * c.distance as f64
    }

    /// Intérêt d'une proie, en E (gain espéré moins coûts).
    pub fn prey_score(&self, me: &SelfView, o: &CreatureView) -> f64 {
        o.hunt_success * o.gain - me.attack_cost - self.params.travel_penalty * o.distance as f64
    }
}

impl DecisionPolicy for RuleBased {
    fn decide(&self, p: &Perception, rng: &mut Rng) -> Action {
        let me = &p.me;

        // 1. Fuite devant la menace la plus proche.
        if let Some(t) = p.others.iter().find(|o| o.threat) {
            if rng.chance(me.prudence) {
                return Action::Flee(t.hex);
            }
        }

        // 2a. Meilleure nourriture végétale : l'hexagone courant par défaut.
        let mut best_plant = p.here;
        let mut best_plant_score = p
            .cells
            .iter()
            .find(|c| c.hex == p.here)
            .map_or(f64::NEG_INFINITY, |c| self.plant_score(me, c));
        for c in p.cells {
            let s = self.plant_score(me, c);
            if s > best_plant_score {
                best_plant_score = s;
                best_plant = c.hex;
            }
        }

        // 2b. Meilleure proie, seulement en cas de faim.
        let hungry = me.energy < self.params.hunger_threshold * me.energy_capacity;
        let mut best_prey = None;
        let mut best_prey_score = f64::NEG_INFINITY;
        if hungry {
            for o in p.others.iter().filter(|o| !o.kin) {
                let s = self.prey_score(me, o);
                if s > best_prey_score {
                    best_prey_score = s;
                    best_prey = Some(o.slot);
                }
            }
        }

        let min = self.params.min_interest;
        if let Some(slot) = best_prey {
            if best_prey_score >= min && best_prey_score > best_plant_score {
                return Action::Hunt(slot);
            }
        }
        if best_plant_score >= min {
            return if best_plant == p.here {
                Action::Stay
            } else {
                Action::MoveToward(best_plant)
            };
        }

        // 3. Rien d'intéressant : errance vers un voisin de terre au hasard.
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

    fn me(energy: f64, plant_efficiency: f64, prudence: f64) -> SelfView {
        SelfView {
            energy,
            energy_capacity: 40.0,
            plant_efficiency,
            prudence,
            attack_cost: 0.5,
        }
    }

    fn other(slot: u32, distance: u32, threat: bool, success: f64, gain: f64) -> CreatureView {
        CreatureView {
            slot,
            hex: 100 + slot,
            distance,
            kin: false,
            threat,
            hunt_success: success,
            gain,
        }
    }

    fn herbivore<'a>(cells: &'a [CellView], others: &'a [CreatureView]) -> Perception<'a> {
        Perception {
            here: 0,
            me: me(10.0, 1.0, 0.5),
            cells,
            others,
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
        assert_eq!(
            policy.decide(&herbivore(&cells, &[]), &mut rng),
            Action::Stay
        );
    }

    #[test]
    fn va_vers_la_nourriture() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 1.0, 0), cell(1, 1, 3.0, 0), cell(2, 2, 30.0, 0)];
        let mut rng = Rng::new(1);
        assert_eq!(
            policy.decide(&herbivore(&cells, &[]), &mut rng),
            Action::MoveToward(2)
        );
    }

    #[test]
    fn evite_la_foule() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 20.0, 4), cell(1, 1, 18.0, 0)];
        let mut rng = Rng::new(1);
        assert_eq!(
            policy.decide(&herbivore(&cells, &[]), &mut rng),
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
            match policy.decide(&herbivore(&cells, &[]), &mut rng) {
                Action::MoveToward(h) => seen[h as usize] = true,
                a => panic!("devrait errer : {a:?}"),
            }
        }
        assert_eq!(seen, [false, true, true, false]);
    }

    #[test]
    fn la_prudence_fait_fuir() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 20.0, 0)];
        let others = [other(1, 2, true, 0.5, 0.0)];
        let mut rng = Rng::new(2);
        let mut p = herbivore(&cells, &others);
        p.me.prudence = 1.0;
        assert_eq!(policy.decide(&p, &mut rng), Action::Flee(101));
        p.me.prudence = 0.0;
        assert_eq!(policy.decide(&p, &mut rng), Action::Stay);
        // Avec une prudence de 0.5, fuite environ une fois sur deux.
        p.me.prudence = 0.5;
        let flees = (0..2000)
            .filter(|_| matches!(policy.decide(&p, &mut rng), Action::Flee(_)))
            .count();
        assert!((800..1200).contains(&flees), "{flees}");
    }

    #[test]
    fn un_carnivore_affame_chasse() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 20.0, 0), cell(1, 1, 20.0, 0)];
        let others = [other(1, 1, false, 0.1, 30.0), other(2, 2, false, 0.6, 40.0)];
        let mut rng = Rng::new(3);
        let p = Perception {
            here: 0,
            me: me(10.0, 0.0, 0.5),
            cells: &cells,
            others: &others,
        };
        assert_eq!(policy.decide(&p, &mut rng), Action::Hunt(2));
        // Rassasié : ne chasse pas.
        let p2 = Perception {
            me: me(39.0, 0.0, 0.5),
            ..p
        };
        assert!(!matches!(policy.decide(&p2, &mut rng), Action::Hunt(_)));
        // Jamais un proche parent.
        let mut kin = others;
        kin[0].kin = true;
        kin[1].kin = true;
        let p3 = Perception { others: &kin, ..p };
        assert!(!matches!(policy.decide(&p3, &mut rng), Action::Hunt(_)));
    }

    #[test]
    fn un_herbivore_prefere_brouter() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 30.0, 0)];
        // Une « proie » sans intérêt pour un herbivore (gain nul : il ne digère pas la viande).
        let others = [other(1, 1, false, 0.5, 0.0)];
        let mut rng = Rng::new(3);
        assert_eq!(
            policy.decide(&herbivore(&cells, &others), &mut rng),
            Action::Stay
        );
    }

    #[test]
    fn isole_reste_sur_place() {
        let policy = RuleBased::new(BehaviorParams::default());
        let cells = [cell(0, 0, 0.0, 0)];
        let mut rng = Rng::new(5);
        assert_eq!(
            policy.decide(&herbivore(&cells, &[]), &mut rng),
            Action::Stay
        );
    }
}
