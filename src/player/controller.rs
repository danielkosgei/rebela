//! Kinematic character controller.
//!
//! Each fixed step: probe for walkable ground, turn the [`MovementIntent`]
//! into a velocity ([`step_velocity`], pure and unit-tested), then move with
//! Avian's move-and-slide so the capsule slides along walls and slopes instead
//! of stopping dead or tunnelling.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::stats::{Stat, Stats};

use super::MovementIntent;

/// Movement tuning. Walk speed itself is the `MoveSpeed` stat.
#[derive(Component, Debug, Clone)]
pub struct CharacterController {
    /// Steepest walkable slope, in radians.
    pub max_slope: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub terminal_speed: f32,
    /// How fast horizontal velocity approaches the target (m/s²).
    pub ground_accel: f32,
    pub air_accel: f32,
    pub sprint_multiplier: f32,
    /// A jump still works this long after walking off a ledge.
    pub coyote_time: f32,
    /// A jump pressed this long before landing still happens on landing.
    pub jump_buffer: f32,
    /// How far below the capsule to look for ground.
    pub ground_probe: f32,
}

impl Default for CharacterController {
    fn default() -> Self {
        Self {
            max_slope: 45f32.to_radians(),
            jump_speed: 6.0,
            gravity: 20.0,
            terminal_speed: 40.0,
            ground_accel: 60.0,
            air_accel: 15.0,
            sprint_multiplier: 1.6,
            coyote_time: 0.12,
            jump_buffer: 0.15,
            ground_probe: 0.1,
        }
    }
}

#[derive(Component, Debug, Clone)]
pub struct CharacterState {
    pub grounded: bool,
    /// Normal of the ground under the character (up when airborne).
    pub ground_normal: Vec3,
    /// Seconds since the character was last grounded.
    pub airborne_time: f32,
    /// Remaining time a buffered jump press stays valid.
    pub jump_buffer: f32,
}

impl Default for CharacterState {
    fn default() -> Self {
        Self {
            grounded: false,
            ground_normal: Vec3::Y,
            airborne_time: 0.0,
            jump_buffer: 0.0,
        }
    }
}

/// Next velocity for one fixed step. `state.grounded`/`ground_normal` must
/// already reflect this step's ground probe.
pub fn step_velocity(
    velocity: Vec3,
    intent: &MovementIntent,
    walk_speed: f32,
    config: &CharacterController,
    state: &mut CharacterState,
    dt: f32,
) -> Vec3 {
    if intent.jump {
        state.jump_buffer = config.jump_buffer;
    }
    state.airborne_time = if state.grounded {
        0.0
    } else {
        state.airborne_time + dt
    };

    let speed = walk_speed * if intent.sprint { config.sprint_multiplier } else { 1.0 };
    let target = intent.direction.with_y(0.0).clamp_length_max(1.0) * speed;
    let accel = if state.grounded {
        config.ground_accel
    } else {
        config.air_accel
    };
    let horizontal = velocity.with_y(0.0).move_towards(target, accel * dt);

    let can_jump = state.grounded || state.airborne_time <= config.coyote_time;
    let mut next = if state.jump_buffer > 0.0 && can_jump {
        state.jump_buffer = 0.0;
        state.grounded = false;
        // Past coyote time, so the same jump can't fire twice in the air.
        state.airborne_time = config.coyote_time + dt;
        horizontal.with_y(config.jump_speed)
    } else if state.grounded {
        // Follow the ground: tilt horizontal motion onto the slope plane so
        // walking downhill doesn't launch the character off the surface.
        let n = state.ground_normal;
        horizontal - n * horizontal.dot(n)
    } else {
        let fall = (velocity.y - config.gravity * dt).max(-config.terminal_speed);
        horizontal.with_y(fall)
    };

    state.jump_buffer = (state.jump_buffer - dt).max(0.0);
    if !next.is_finite() {
        next = Vec3::ZERO;
    }
    next
}

pub(crate) fn move_characters(
    mut characters: Query<(
        Entity,
        &mut Transform,
        &mut LinearVelocity,
        &Collider,
        &Stats,
        &CharacterController,
        &mut CharacterState,
        &mut MovementIntent,
    )>,
    move_and_slide: MoveAndSlide,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    for (entity, mut transform, mut velocity, collider, stats, config, mut state, mut intent) in
        &mut characters
    {
        let filter = SpatialQueryFilter::from_excluded_entities([entity]);

        // Ground probe: grounded when a walkable surface is just below and we
        // aren't moving away from it (e.g. at the start of a jump).
        let ground = move_and_slide.spatial_query.cast_shape(
            collider,
            transform.translation,
            transform.rotation,
            Dir3::NEG_Y,
            &ShapeCastConfig::from_max_distance(config.ground_probe),
            &filter,
        );
        let (grounded, normal) = match ground {
            Some(hit) => {
                // normal1 is the surface that was hit (normal2 is our capsule).
                let normal = hit.normal1.normalize_or(Vec3::Y);
                let walkable = normal.angle_between(Vec3::Y) <= config.max_slope;
                (walkable && velocity.dot(normal) <= 0.1, normal)
            }
            None => (false, Vec3::Y),
        };
        state.grounded = grounded;
        state.ground_normal = if grounded { normal } else { Vec3::Y };

        let desired = step_velocity(
            velocity.0,
            &intent,
            stats.get(Stat::MoveSpeed),
            config,
            &mut state,
            dt,
        );
        intent.jump = false;

        let output = move_and_slide.move_and_slide(
            collider,
            transform.translation,
            transform.rotation,
            desired,
            time.delta(),
            &MoveAndSlideConfig::default(),
            &filter,
            |_| MoveAndSlideHitResponse::Accept,
        );
        transform.translation = output.position;
        velocity.0 = output.projected_velocity;

        // Face the direction of travel.
        let facing = desired.with_y(0.0);
        if facing.length_squared() > 0.01 {
            let target = Transform::IDENTITY.looking_to(facing, Vec3::Y).rotation;
            transform.rotation = transform.rotation.slerp(target, (12.0 * dt).min(1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn grounded() -> CharacterState {
        CharacterState {
            grounded: true,
            ..default()
        }
    }

    fn walk(direction: Vec3) -> MovementIntent {
        MovementIntent {
            direction,
            ..default()
        }
    }

    fn step(v: Vec3, intent: &MovementIntent, state: &mut CharacterState) -> Vec3 {
        step_velocity(v, intent, 5.0, &CharacterController::default(), state, DT)
    }

    #[test]
    fn accelerates_toward_walk_speed_without_overshooting() {
        let mut state = grounded();
        let intent = walk(Vec3::NEG_Z);
        let mut v = Vec3::ZERO;
        v = step(v, &intent, &mut state);
        assert!(v.z < 0.0 && v.length() < 5.0, "ramps up: {v}");
        for _ in 0..120 {
            v = step(v, &intent, &mut state);
        }
        assert!((v.length() - 5.0).abs() < 1e-4, "settles at walk speed: {v}");
    }

    #[test]
    fn sprint_uses_multiplier() {
        let mut state = grounded();
        let intent = MovementIntent {
            direction: Vec3::X,
            sprint: true,
            ..default()
        };
        let mut v = Vec3::ZERO;
        for _ in 0..120 {
            v = step(v, &intent, &mut state);
        }
        assert!((v.length() - 8.0).abs() < 1e-4);
    }

    #[test]
    fn gravity_applies_only_in_the_air() {
        let mut state = grounded();
        assert_eq!(step(Vec3::ZERO, &walk(Vec3::ZERO), &mut state).y, 0.0);

        let mut state = CharacterState::default();
        let v = step(Vec3::ZERO, &walk(Vec3::ZERO), &mut state);
        assert!(v.y < 0.0);
    }

    #[test]
    fn jump_only_from_ground_or_within_coyote_time() {
        let jump = MovementIntent {
            jump: true,
            ..default()
        };

        let mut state = grounded();
        assert_eq!(step(Vec3::ZERO, &jump, &mut state).y, 6.0);

        // Walked off a ledge a moment ago: still allowed.
        let mut state = CharacterState {
            airborne_time: 0.05,
            ..default()
        };
        assert_eq!(step(Vec3::ZERO, &jump, &mut state).y, 6.0);

        // Long airborne: not allowed.
        let mut state = CharacterState {
            airborne_time: 1.0,
            ..default()
        };
        assert!(step(Vec3::ZERO, &jump, &mut state).y < 6.0);
    }

    #[test]
    fn no_double_jump_through_coyote_time() {
        let jump = MovementIntent {
            jump: true,
            ..default()
        };
        let mut state = grounded();
        step(Vec3::ZERO, &jump, &mut state);
        state.grounded = false;
        let v = step(Vec3::Y * 6.0, &jump, &mut state);
        assert!(v.y < 6.0, "second jump must not fire: {v}");
    }

    #[test]
    fn buffered_jump_fires_on_landing() {
        let config = CharacterController::default();
        let mut state = CharacterState {
            airborne_time: 1.0,
            ..default()
        };
        let press = MovementIntent {
            jump: true,
            ..default()
        };
        step(Vec3::NEG_Y, &press, &mut state);

        // Lands a few frames later, within the buffer window.
        state.grounded = true;
        let v = step_velocity(Vec3::ZERO, &walk(Vec3::ZERO), 5.0, &config, &mut state, DT);
        assert_eq!(v.y, config.jump_speed);
    }

    #[test]
    fn grounded_motion_follows_the_slope() {
        let slope = Quat::from_rotation_x(20f32.to_radians()) * Vec3::Y;
        let mut state = CharacterState {
            grounded: true,
            ground_normal: slope,
            ..default()
        };
        let v = step(Vec3::NEG_Z * 5.0, &walk(Vec3::NEG_Z), &mut state);
        assert!(v.dot(slope).abs() < 1e-4, "moves along the surface: {v}");
    }
}
