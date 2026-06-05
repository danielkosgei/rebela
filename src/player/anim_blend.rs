use avian3d::prelude::LinearVelocity;
use bevy::animation::graph::AnimationNodeIndex;
use bevy::prelude::*;
use bevy_animation::transition::AnimationTransitions;

use crate::animation::PlayerAnimations;
use crate::player::components::{
    LocomotionAnimBlend, Player, PlayerAnim, PlayerAnimState, PlayerAnimTimers,
};
use crate::tuning::LocomotionTuning;

pub fn is_oneshot_anim(anim: &PlayerAnim) -> bool {
    matches!(
        anim,
        PlayerAnim::JumpStart | PlayerAnim::JumpLoop | PlayerAnim::JumpLand | PlayerAnim::Roll
    )
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < f32::EPSILON {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn compute_locomotion_blend(
    horizontal_speed: f32,
    crouch_t: f32,
    sprinting: bool,
    tuning: &LocomotionTuning,
) -> LocomotionAnimBlend {
    let crouch = crouch_t.clamp(0.0, 1.0);
    let stand = 1.0 - crouch;
    let speed = horizontal_speed.max(0.0);

    let walk_ramp = smoothstep(
        tuning.walk_anim_threshold,
        tuning.walk_speed * 0.28,
        speed,
    );
    let walk_amount = if walk_ramp > 0.3 {
        walk_ramp.max(0.96)
    } else {
        walk_ramp
    };

    // Sprint uses faster jog playback — Sprint_Loop looks unnatural on this rig.
    let sprint_gate = if sprinting {
        smoothstep(
            tuning.walk_speed * tuning.sprint_anim_threshold,
            tuning.sprint_speed * 0.9,
            speed,
        )
        .max(0.92)
    } else {
        0.0
    };

    let idle = stand * (1.0 - walk_amount);
    let walk = stand * walk_amount;
    let sprint = sprint_gate;

    let crouch_move = smoothstep(
        tuning.walk_anim_threshold,
        tuning.crouch_speed,
        speed,
    );
    let crouch_idle = crouch * (1.0 - crouch_move);
    let crouch_walk = crouch * crouch_move;

    LocomotionAnimBlend {
        idle,
        walk,
        sprint,
        crouch_idle,
        crouch_walk,
        layer: 1.0,
    }
}

pub fn lerp_locomotion_blend(
    current: &LocomotionAnimBlend,
    target: &LocomotionAnimBlend,
    dt: f32,
    rate: f32,
) -> LocomotionAnimBlend {
    let t = (rate * dt).min(1.0);
    LocomotionAnimBlend {
        idle: current.idle.lerp(target.idle, t),
        walk: current.walk.lerp(target.walk, t),
        sprint: current.sprint.lerp(target.sprint, t),
        crouch_idle: current.crouch_idle.lerp(target.crouch_idle, t),
        crouch_walk: current.crouch_walk.lerp(target.crouch_walk, t),
        layer: current.layer.lerp(target.layer, t),
    }
}

pub fn dominant_locomotion_label(blend: &LocomotionAnimBlend) -> &'static str {
    if blend.sprint > 0.45 && blend.walk > 0.2 {
        return "run";
    }
    let weights = [
        ("idle", blend.idle),
        ("jog", blend.walk),
        ("crouch_idle", blend.crouch_idle),
        ("crouch_walk", blend.crouch_walk),
    ];
    weights
        .into_iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(name, _)| name)
        .unwrap_or("locomotion")
}

pub fn init_locomotion_clips(player: &mut AnimationPlayer, animations: &PlayerAnimations) {
    let clips = [
        (animations.idle, 1.0),
        (animations.walk, 0.0),
        (animations.sprint, 0.0),
        (animations.crouch_idle, 0.0),
        (animations.crouch_walk, 0.0),
    ];
    for (node, weight) in clips {
        let active = player.play(node);
        active.repeat();
        active.set_weight(weight);
    }
}

pub fn sync_locomotion_anim_weights(
    player_query: Query<(Entity, &LocomotionAnimBlend), With<Player>>,
    animations: Option<Res<PlayerAnimations>>,
    children: Query<&Children>,
    mut anim_players: Query<&mut AnimationPlayer>,
) {
    let Some(animations) = animations else {
        return;
    };
    let Ok((player_entity, blend)) = player_query.single() else {
        return;
    };

    let layer = blend.layer;
    let weights = [
        (animations.idle, blend.idle * layer),
        (animations.walk, blend.walk * layer),
        (animations.sprint, 0.0),
        (animations.crouch_idle, blend.crouch_idle * layer),
        (animations.crouch_walk, blend.crouch_walk * layer),
    ];

    for child in children.iter_descendants(player_entity) {
        let Ok(mut player) = anim_players.get_mut(child) else {
            continue;
        };
        for (node, weight) in weights {
            if !player.is_playing_animation(node) {
                let active = player.play(node);
                active.repeat();
                active.set_weight(weight);
            } else if let Some(active) = player.animation_mut(node) {
                active.set_weight(weight);
            }
        }
    }
}

fn land_playback_speed(
    fall_speed: f32,
    play_time: f32,
    jump_land_duration: f32,
    tuning: &LocomotionTuning,
) -> f32 {
    let fall_t = ((fall_speed - tuning.soft_land_max_fall)
        / (tuning.medium_land_max_fall - tuning.soft_land_max_fall))
        .clamp(0.0, 1.0);
    let visible_fraction = f32::lerp(0.3, 0.8, fall_t);
    let speed = (visible_fraction * jump_land_duration) / play_time.max(0.05);
    speed.clamp(1.0, 4.0)
}

/// Match clip cadence to ground speed; capped so gaits stay natural-looking.
fn gait_playback_rate(speed: f32, nominal: f32, weight: f32, max_scale: f32) -> f32 {
    if weight < 0.2 || nominal < f32::EPSILON {
        return 1.0;
    }
    (speed / nominal).clamp(0.94, max_scale)
}

/// Jog at cruise speed; blends toward a faster run cadence when sprinting.
fn jog_playback_rate(
    horizontal_speed: f32,
    blend: &LocomotionAnimBlend,
    tuning: &LocomotionTuning,
) -> f32 {
    let move_weight = blend.walk.max(blend.sprint);
    if move_weight < 0.2 {
        return 1.0;
    }
    const JOG_MAX: f32 = 1.16;
    const RUN_MAX: f32 = 1.32;
    let cruise = gait_playback_rate(
        horizontal_speed,
        tuning.walk_speed,
        move_weight,
        JOG_MAX,
    );
    if blend.sprint < 0.1 {
        return cruise;
    }
    let run = (horizontal_speed / tuning.walk_speed).clamp(1.06, RUN_MAX);
    f32::lerp(cruise, run, blend.sprint)
}

pub fn update_blended_animation_speed(
    player_query: Query<(&LocomotionAnimBlend, &PlayerAnimState, &PlayerAnimTimers), With<Player>>,
    velocity_query: Query<&LinearVelocity, With<Player>>,
    animations: Option<Res<PlayerAnimations>>,
    tuning: Res<LocomotionTuning>,
    children: Query<&Children>,
    player_entity: Query<Entity, With<Player>>,
    mut anim_players: Query<(&mut AnimationPlayer, &AnimationTransitions)>,
) {
    let Some(animations) = animations else {
        return;
    };
    let Ok((blend, state, timers)) = player_query.single() else {
        return;
    };
    let Ok(lin_vel) = velocity_query.single() else {
        return;
    };
    let Ok(player_entity) = player_entity.single() else {
        return;
    };

    let horizontal_speed = Vec2::new(lin_vel.x, lin_vel.z).length();

    if is_oneshot_anim(&state.current) {
        if state.current == PlayerAnim::JumpLand && timers.land_fall_speed > 0.0 {
            let node = animations.jump_land;
            let play_time = timers.oneshot_timer.max(0.05);
            let speed_scale = land_playback_speed(
                timers.land_fall_speed,
                play_time,
                animations.jump_land_duration,
                &tuning,
            );
            for child in children.iter_descendants(player_entity) {
                if let Ok((mut player, transitions)) = anim_players.get_mut(child) {
                    if transitions.get_main_animation() == Some(node) {
                        if let Some(active) = player.animation_mut(node) {
                            active.set_speed(speed_scale);
                        }
                    }
                }
            }
        }
        return;
    }

    let jog_rate = jog_playback_rate(horizontal_speed, &blend, &tuning);

    let speed_entries: &[(AnimationNodeIndex, f32, f32)] = &[
        (animations.idle, blend.idle, 1.0),
        (animations.walk, blend.walk, jog_rate),
        (animations.crouch_idle, blend.crouch_idle, 1.0),
        (
            animations.crouch_walk,
            blend.crouch_walk,
            gait_playback_rate(
                horizontal_speed,
                tuning.crouch_speed,
                blend.crouch_walk,
                1.16,
            ),
        ),
    ];

    for child in children.iter_descendants(player_entity) {
        let Ok((mut player, _)) = anim_players.get_mut(child) else {
            continue;
        };
        for (node, weight, speed) in speed_entries {
            if *weight < 0.05 {
                continue;
            }
            if let Some(active) = player.animation_mut(*node) {
                active.set_speed(*speed);
            }
        }
    }
}
