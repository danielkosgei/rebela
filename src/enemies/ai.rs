//! Enemy behaviour: a small state machine that decides where to move and
//! when to attack. The decision is a pure function of positions and ranges
//! ([`decide`]); the system around it only reads the world and applies the
//! result through the same `MovementIntent` the player's input uses.

use bevy::prelude::*;

use crate::abilities::{AbilityDef, Casting, UseAbility};
use crate::combat::{Dead, Faction};
use crate::data::Registry;
use crate::player::MovementIntent;

use super::{Enemy, EnemyDef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiState {
    #[default]
    Idle,
    Chase,
    Attack,
    /// Going home after losing the target; ignores it until back.
    Return,
}

#[derive(Component, Debug, Clone)]
pub struct EnemyAi {
    pub home: Vec3,
    pub state: AiState,
}

impl EnemyAi {
    pub fn new(home: Vec3) -> Self {
        Self {
            home,
            state: AiState::Idle,
        }
    }
}

pub struct Senses {
    pub position: Vec3,
    pub home: Vec3,
    /// Position of the nearest living enemy of this entity, if any.
    pub target: Option<Vec3>,
    pub aggro_range: f32,
    pub attack_range: f32,
}

/// How far from home an enemy will chase before giving up.
pub const LEASH_FACTOR: f32 = 2.0;
/// Close enough to home to count as back.
const HOME_TOLERANCE: f32 = 0.75;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    pub state: AiState,
    /// Where to walk this frame, if anywhere.
    pub move_toward: Option<Vec3>,
    /// Where to face while standing still.
    pub face: Option<Vec3>,
}

pub fn decide(state: AiState, senses: &Senses) -> Decision {
    let flat = |a: Vec3, b: Vec3| (a - b).with_y(0.0).length();
    let from_home = flat(senses.position, senses.home);
    let leash = senses.aggro_range * LEASH_FACTOR;

    let go_home = |state| Decision {
        state,
        move_toward: (from_home > HOME_TOLERANCE).then_some(senses.home),
        face: None,
    };

    if state == AiState::Return {
        return if from_home > HOME_TOLERANCE {
            go_home(AiState::Return)
        } else {
            go_home(AiState::Idle)
        };
    }

    let Some(target) = senses.target else {
        return if from_home > HOME_TOLERANCE {
            go_home(AiState::Return)
        } else {
            go_home(AiState::Idle)
        };
    };
    let to_target = flat(senses.position, target);
    let engaged = matches!(state, AiState::Chase | AiState::Attack);

    if engaged && from_home > leash {
        return go_home(AiState::Return);
    }
    if to_target <= senses.attack_range {
        return Decision {
            state: AiState::Attack,
            move_toward: None,
            face: Some(target),
        };
    }
    if engaged || to_target <= senses.aggro_range {
        return Decision {
            state: AiState::Chase,
            move_toward: Some(target),
            face: None,
        };
    }
    go_home(AiState::Idle)
}

pub(super) fn run_enemy_ai(
    enemy_defs: Res<Registry<EnemyDef>>,
    abilities: Res<Registry<AbilityDef>>,
    targets: Query<(&Transform, &Faction), (Without<Dead>, Without<Enemy>)>,
    mut enemies: Query<
        (
            Entity,
            &Enemy,
            &mut EnemyAi,
            &mut Transform,
            &mut MovementIntent,
            &Faction,
            Has<Casting>,
        ),
        Without<Dead>,
    >,
    mut commands: Commands,
) {
    for (entity, enemy, mut ai, mut transform, mut intent, faction, casting) in &mut enemies {
        let Some(def) = enemy_defs.get(&enemy.def) else {
            continue;
        };
        let attack_range = abilities.get(&def.ability).map_or(1.5, |a| a.range * 0.8);

        let position = transform.translation;
        let target = targets
            .iter()
            .filter(|(_, f)| *f != faction)
            .map(|(t, _)| t.translation)
            .min_by(|a, b| a.distance_squared(position).total_cmp(&b.distance_squared(position)));

        let decision = decide(
            ai.state,
            &Senses {
                position,
                home: ai.home,
                target,
                aggro_range: def.aggro_range,
                attack_range,
            },
        );
        ai.state = decision.state;

        // Committed to an attack: stand still until it's done.
        intent.direction = match decision.move_toward {
            Some(to) if !casting => (to - position).with_y(0.0).normalize_or_zero(),
            _ => Vec3::ZERO,
        };
        if let Some(face) = decision.face
            && !casting
        {
            let look = (face - position).with_y(0.0);
            if look.length_squared() > 0.001 {
                transform.look_to(look, Vec3::Y);
            }
        }
        if decision.state == AiState::Attack && !casting {
            commands.trigger(UseAbility {
                entity,
                ability: def.ability.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn senses(position: Vec3, target: Option<Vec3>) -> Senses {
        Senses {
            position,
            home: Vec3::ZERO,
            target,
            aggro_range: 10.0,
            attack_range: 1.5,
        }
    }

    #[test]
    fn idles_when_nothing_is_near() {
        let d = decide(AiState::Idle, &senses(Vec3::ZERO, Some(Vec3::new(30.0, 0.0, 0.0))));
        assert_eq!(d.state, AiState::Idle);
        assert_eq!(d.move_toward, None);
    }

    #[test]
    fn chases_a_target_that_comes_into_aggro_range() {
        let target = Vec3::new(8.0, 0.0, 0.0);
        let d = decide(AiState::Idle, &senses(Vec3::ZERO, Some(target)));
        assert_eq!(d.state, AiState::Chase);
        assert_eq!(d.move_toward, Some(target));
    }

    #[test]
    fn attacks_when_in_reach_without_moving() {
        let target = Vec3::new(1.0, 0.0, 0.0);
        let d = decide(AiState::Chase, &senses(Vec3::ZERO, Some(target)));
        assert_eq!(d.state, AiState::Attack);
        assert_eq!(d.move_toward, None);
        assert_eq!(d.face, Some(target));
    }

    #[test]
    fn keeps_chasing_past_aggro_range_until_the_leash() {
        // Target now 12 m away (beyond aggro 10) but the wolf is only 5 m from home.
        let d = decide(
            AiState::Chase,
            &senses(Vec3::new(5.0, 0.0, 0.0), Some(Vec3::new(17.0, 0.0, 0.0))),
        );
        assert_eq!(d.state, AiState::Chase);
    }

    #[test]
    fn gives_up_and_returns_home_beyond_the_leash() {
        let d = decide(
            AiState::Chase,
            &senses(Vec3::new(21.0, 0.0, 0.0), Some(Vec3::new(22.0, 0.0, 0.0))),
        );
        assert_eq!(d.state, AiState::Return);
        assert_eq!(d.move_toward, Some(Vec3::ZERO));
    }

    #[test]
    fn ignores_the_target_while_returning_then_idles_at_home() {
        let near_target = Some(Vec3::new(6.0, 0.0, 0.0));
        let d = decide(AiState::Return, &senses(Vec3::new(5.0, 0.0, 0.0), near_target));
        assert_eq!(d.state, AiState::Return);

        let d = decide(AiState::Return, &senses(Vec3::new(0.2, 0.0, 0.0), near_target));
        assert_eq!(d.state, AiState::Idle);
    }

    #[test]
    fn goes_home_when_the_target_is_gone() {
        let d = decide(AiState::Attack, &senses(Vec3::new(4.0, 0.0, 0.0), None));
        assert_eq!(d.state, AiState::Return);
    }
}
