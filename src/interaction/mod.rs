//! Interacting with things in the world: doors, signs, chests, NPCs...
//!
//! Anything with an [`Interactable`] can be interacted with. Each frame an
//! actor's [`Interactor`] picks one focus: in range, roughly where the camera
//! looks, and not behind a wall. Pressing interact triggers an [`Interact`]
//! event on the focus; features react with a global observer that checks for
//! their own component (e.g. `Door`), so behaviour is data on the entity and
//! survives save/load without re-attaching per-entity observers.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::camera::OrbitCamera;
use crate::game::GameSet;

pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, read_interact_input.in_set(GameSet::Input))
            .add_systems(
                Update,
                (update_focus, trigger_interaction)
                    .chain()
                    .in_set(GameSet::Simulation),
            );
    }
}

#[derive(Component, Debug, Clone)]
pub struct Interactable {
    /// Verb shown in the prompt, e.g. "Open" or "Read".
    pub prompt: String,
    /// Maximum distance from the actor, in metres.
    pub range: f32,
    /// Point to measure range and line of sight to, in the entity's local
    /// space (e.g. the middle of a door rather than its hinge).
    pub point: Vec3,
}

impl Interactable {
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            range: 2.5,
            point: Vec3::ZERO,
        }
    }

    pub fn with_point(mut self, point: Vec3) -> Self {
        self.point = point;
        self
    }
}

/// Something that can interact (the player; later maybe companions).
#[derive(Component, Debug, Default)]
pub struct Interactor {
    /// What would be interacted with right now, if anything.
    pub focus: Option<Entity>,
    /// Latched interact press, consumed by `trigger_interaction`.
    requested: bool,
}

/// `actor` interacted with `entity`.
#[derive(EntityEvent, Debug, Clone)]
pub struct Interact {
    pub entity: Entity,
    pub actor: Entity,
}

/// Height of the actor's eyes above its collider centre, for line of sight.
const EYE_HEIGHT: f32 = 0.6;
/// Within this distance, direction doesn't matter.
const CLOSE_RANGE: f32 = 1.0;
/// Widest angle from the view direction a target can be at, in radians.
const MAX_ANGLE: f32 = 1.3;

pub struct Candidate {
    pub entity: Entity,
    pub point: Vec3,
    pub range: f32,
}

/// Best target for an actor at `origin` looking along `forward` (horizontal).
/// Prefers close targets near the centre of view; `visible` is checked only
/// for candidates that otherwise qualify, cheapest first.
pub fn pick_focus(
    origin: Vec3,
    forward: Vec3,
    candidates: impl IntoIterator<Item = Candidate>,
    mut visible: impl FnMut(&Candidate) -> bool,
) -> Option<Entity> {
    let forward = forward.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let mut scored: Vec<(f32, Candidate)> = candidates
        .into_iter()
        .filter_map(|c| {
            let to = c.point - origin;
            let distance = to.length();
            if distance > c.range {
                return None;
            }
            let angle = forward.angle_between(to.with_y(0.0).normalize_or(forward));
            if distance > CLOSE_RANGE && angle > MAX_ANGLE {
                return None;
            }
            Some((distance * (1.0 + angle), c))
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    scored
        .into_iter()
        .find(|(_, c)| visible(c))
        .map(|(_, c)| c.entity)
}

fn read_interact_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut interactors: Query<&mut Interactor>,
) {
    let pressed = keys.just_pressed(KeyCode::KeyE)
        || gamepads
            .iter()
            .any(|g| g.just_pressed(GamepadButton::West));
    if pressed {
        for mut interactor in &mut interactors {
            interactor.requested = true;
        }
    }
}

fn update_focus(
    mut actors: Query<(Entity, &GlobalTransform, &mut Interactor)>,
    targets: Query<(Entity, &GlobalTransform, &Interactable)>,
    collider_of: Query<&ColliderOf>,
    camera: Query<&OrbitCamera>,
    spatial: SpatialQuery,
) {
    let yaw = camera.single().map(|c| c.yaw).unwrap_or(0.0);
    let forward = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;

    for (actor, actor_transform, mut interactor) in &mut actors {
        let origin = actor_transform.translation();
        let eye = origin + Vec3::Y * EYE_HEIGHT;
        let candidates = targets
            .iter()
            .filter(|(entity, ..)| *entity != actor)
            .map(|(entity, transform, interactable)| Candidate {
                entity,
                point: transform.transform_point(interactable.point),
                range: interactable.range,
            });

        let focus = pick_focus(origin, forward, candidates, |c| {
            let to = c.point - eye;
            let Ok(dir) = Dir3::new(to) else { return true };
            let hit = spatial.cast_ray(
                eye,
                dir,
                to.length(),
                true,
                &SpatialQueryFilter::from_excluded_entities([actor]),
            );
            // Clear if nothing is in the way, or what's in the way is the
            // target itself (or one of its colliders).
            hit.is_none_or(|hit| {
                hit.entity == c.entity
                    || collider_of.get(hit.entity).is_ok_and(|of| of.body == c.entity)
            })
        });
        // Only write on change, so UI can react to `Changed<Interactor>`.
        if interactor.focus != focus {
            interactor.focus = focus;
        }
    }
}

fn trigger_interaction(mut actors: Query<(Entity, &mut Interactor)>, mut commands: Commands) {
    for (actor, mut interactor) in &mut actors {
        if !interactor.requested {
            continue;
        }
        interactor.requested = false;
        if let Some(target) = interactor.focus {
            commands.trigger(Interact {
                entity: target,
                actor,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entities(n: usize) -> Vec<Entity> {
        let mut world = World::new();
        (0..n).map(|_| world.spawn_empty().id()).collect()
    }

    fn candidate(entity: Entity, point: Vec3) -> Candidate {
        Candidate {
            entity,
            point,
            range: 2.5,
        }
    }

    const FORWARD: Vec3 = Vec3::NEG_Z;

    #[test]
    fn picks_the_nearest_target_in_view() {
        let e = entities(2);
        let focus = pick_focus(
            Vec3::ZERO,
            FORWARD,
            [candidate(e[0], Vec3::new(0.0, 0.0, -2.0)), candidate(e[1], Vec3::new(0.0, 0.0, -1.2))],
            |_| true,
        );
        assert_eq!(focus, Some(e[1]));
    }

    #[test]
    fn prefers_what_is_ahead_over_what_is_to_the_side() {
        let e = entities(2);
        let focus = pick_focus(
            Vec3::ZERO,
            FORWARD,
            // e0 is closer but ~60° off to the side; e1 is dead ahead.
            [candidate(e[0], Vec3::new(1.0, 0.0, -0.6)), candidate(e[1], Vec3::new(0.0, 0.0, -1.6))],
            |_| true,
        );
        assert_eq!(focus, Some(e[1]));
    }

    #[test]
    fn ignores_targets_out_of_range() {
        let e = entities(1);
        let focus = pick_focus(Vec3::ZERO, FORWARD, [candidate(e[0], Vec3::new(0.0, 0.0, -3.0))], |_| true);
        assert_eq!(focus, None);
    }

    #[test]
    fn ignores_targets_behind_unless_very_close() {
        let e = entities(2);
        let behind = pick_focus(Vec3::ZERO, FORWARD, [candidate(e[0], Vec3::new(0.0, 0.0, 2.0))], |_| true);
        assert_eq!(behind, None);
        let touching = pick_focus(Vec3::ZERO, FORWARD, [candidate(e[1], Vec3::new(0.0, 0.0, 0.8))], |_| true);
        assert_eq!(touching, Some(e[1]));
    }

    #[test]
    fn falls_back_to_the_next_target_when_the_best_is_hidden() {
        let e = entities(2);
        let focus = pick_focus(
            Vec3::ZERO,
            FORWARD,
            [candidate(e[0], Vec3::new(0.0, 0.0, -1.2)), candidate(e[1], Vec3::new(0.0, 0.0, -2.0))],
            |c| c.entity != e[0],
        );
        assert_eq!(focus, Some(e[1]));
    }
}
