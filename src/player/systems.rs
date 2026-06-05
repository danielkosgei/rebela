use std::time::Duration;

use avian3d::math::{AdjustPrecision, AsF32};
use avian3d::prelude::*;
use bevy::animation::graph::AnimationNodeIndex;
use bevy::prelude::*;
use bevy_animation::transition::AnimationTransitions;

use crate::animation::PlayerAnimations;
use crate::camera::components::OrbitCamera;
use crate::player::components::{
    CrouchBlend, CrouchState, GroundDetection, GroundedState, JumpState, LastPlayedAnim,
    LocomotionDebug, Player, PlayerAnim, PlayerAnimState, PlayerAnimTimers, PlayerMesh,
    PlayerVisual, Speed, SprintState,
};
use crate::player::input::PlayerInput;

const CAPSULE_RADIUS: f32 = 0.3;
const CAPSULE_HALF_HEIGHT_STAND: f32 = 0.5;
const CAPSULE_HALF_HEIGHT_CROUCH: f32 = 0.25;
const GROUND_EPSILON: f32 = 0.02;

const MESH_Y_OFFSET_STAND: f32 = -0.55;
const MESH_Y_OFFSET_CROUCH: f32 = -0.30;

const GRAVITY: f32 = -20.0;
const JUMP_VELOCITY: f32 = 8.0;
const JUMP_VELOCITY_SPRINT: f32 = 9.0;

// --- Locomotion polish (done) ---
// Walk/Sprint/Crouch: clip speed scaling, crossfades, strafe/backward speed factors.
// Sprint: momentum bleed, hysteresis, slower sprint turns.
// Jump: crossfades, buffered re-jump, sprint height bonus, ceiling bonk, interruptible land, fall-loop threshold.
// Crouch: height lerp, crossfades, clip speed scaling, ceiling blocks stand.
// Roll: crossfades, crouch-roll, interruptible recovery, roll_move_timer split.
// World: slope-aware grounding, autostep, slope slide callback.
// --- Deferred ---
// Gamepad, stamina, VFX/SFX, FOV bump, i-frames, toggle sprint/crouch, backward/strafe clips,
// sprint stop clip, land VFX/SFX.

const WALK_SPEED: f32 = 4.5;
const SPRINT_SPEED: f32 = 9.0;
const CROUCH_SPEED: f32 = 2.0;
const CROUCH_CENTER_DROP: f32 = CAPSULE_HALF_HEIGHT_STAND - CAPSULE_HALF_HEIGHT_CROUCH;
const GROUND_ACCEL: f32 = 40.0;
const SPRINT_ACCEL: f32 = 55.0;
const CROUCH_ACCEL: f32 = 28.0;
const AIR_ACCEL: f32 = 12.0;
const GROUND_DECEL: f32 = 30.0;
const AIR_DECEL: f32 = 2.0;
/// Brief post-land input stabilization (0.0 = instant sprint out of land).
const LAND_RECOVERY_TIME: f32 = 0.0;
/// Max time land oneshot influences FSM when player holds no input.
const LAND_ANIM_MAX_TIME: f32 = 0.20;
const ROLL_COOLDOWN: f32 = 1.0;
const ROLL_SPEED: f32 = 10.0;
const ROLL_MOVE_FRACTION: f32 = 0.72;
const ROLL_FACE_SLERP: f32 = 40.0;
const COYOTE_TIME: f32 = 0.12;
const JUMP_BUFFER: f32 = 0.10;
const JUMP_CUT_MULTIPLIER: f32 = 0.45;
const JUMP_APEX_VY: f32 = 0.5;
const LAND_VY_THRESHOLD: f32 = 2.0;
const HEAVY_LAND_SPEED: f32 = 12.0;
const SOFT_LAND_MAX_FALL: f32 = 4.0;
const MEDIUM_LAND_MAX_FALL: f32 = 12.0;
const FACE_SLERP: f32 = 20.0;
const SPRINT_FACE_SLERP: f32 = 12.0;
const SPRINT_BLEED_TIME: f32 = 0.25;
const SPRINT_STOP_MIN_SPEED: f32 = 5.0;
const SPRINT_STOP_TIME: f32 = 0.22;
const SPRINT_STOP_DECEL: f32 = 50.0;
const COAST_GROUND_DECEL: f32 = 8.0;
const SLOPE_UP_MAX_SLOW: f32 = 0.45;
const SLOPE_DOWN_MAX_BOOST: f32 = 0.12;
const SPRINT_HYSTERESIS_SPEED: f32 = 3.0;
const STRAFE_SPEED_FACTOR: f32 = 0.75;
const BACKWARD_SPEED_FACTOR: f32 = 0.55;
const FALL_LOOP_MIN_TIME: f32 = 0.15;
const CROUCH_BLEND_TIME: f32 = 0.15;
const STEP_HEIGHT: f32 = 0.35;
const STEP_PROBE_DISTANCE: f32 = 0.4;
const WALK_ANIM_THRESHOLD: f32 = 0.2;
const SPRINT_ANIM_THRESHOLD: f32 = 0.1;
const CLIP_SPEED_MIN: f32 = 0.6;
const CLIP_SPEED_MAX: f32 = 1.4;

struct VelocityDecomposition {
    normal_part: Vec3,
    horizontal_tangent: Vec3,
    vertical_tangent: Vec3,
}

fn ceiling_blocks_stand(
    spatial_query: &SpatialQuery,
    entity: Entity,
    transform: &Transform,
) -> bool {
    spatial_query
        .cast_ray(
            transform.translation.adjust_precision(),
            Dir3::Y,
            (CROUCH_CENTER_DROP + GROUND_EPSILON).adjust_precision(),
            true,
            &SpatialQueryFilter::default().with_excluded_entities([entity]),
        )
        .is_some()
}

fn medium_land_duration(fall_speed: f32) -> f32 {
    let t = ((fall_speed - SOFT_LAND_MAX_FALL) / (MEDIUM_LAND_MAX_FALL - SOFT_LAND_MAX_FALL))
        .clamp(0.0, 1.0);
    f32::lerp(0.08, LAND_ANIM_MAX_TIME, t)
}

fn slope_speed_multiplier(
    ground_normal: Vec3,
    wish_dir: Vec3,
    max_angle: f32,
    slope_angle: f32,
) -> f32 {
    if slope_angle < 0.02 || wish_dir.length_squared() < 0.01 {
        return 1.0;
    }
    let wish = wish_dir.normalize();
    let uphill = Vec3::new(ground_normal.x, 0.0, ground_normal.z);
    if uphill.length_squared() < 0.001 {
        return 1.0;
    }
    let uphill = uphill.normalize();
    let slope_t = (slope_angle / max_angle).clamp(0.0, 1.0);
    let dot = wish.dot(uphill);
    if dot > 0.2 {
        1.0 - SLOPE_UP_MAX_SLOW * slope_t * dot
    } else if dot < -0.2 {
        1.0 + SLOPE_DOWN_MAX_BOOST * slope_t * (-dot)
    } else {
        1.0
    }
}

fn ground_ray_length(crouch_blend: f32) -> f32 {
    let half_height = CAPSULE_HALF_HEIGHT_STAND
        + (CAPSULE_HALF_HEIGHT_CROUCH - CAPSULE_HALF_HEIGHT_STAND) * crouch_blend;
    half_height + CAPSULE_RADIUS + GROUND_EPSILON
}

fn oneshot_duration(anim: &PlayerAnim, animations: &PlayerAnimations) -> Option<f32> {
    match anim {
        PlayerAnim::JumpStart => Some(animations.jump_start_duration),
        PlayerAnim::JumpLand => Some(animations.jump_land_duration.min(LAND_ANIM_MAX_TIME)),
        PlayerAnim::Roll => Some(animations.roll_duration),
        _ => None,
    }
}

fn can_interrupt_oneshot(
    current: &PlayerAnim,
    in_roll_move: bool,
    timers: &PlayerAnimTimers,
    locomotion_intent: bool,
    grounded: bool,
) -> bool {
    if !grounded || !locomotion_intent {
        return false;
    }
    match current {
        PlayerAnim::JumpLand => timers.land_recovery_timer <= 0.0,
        // Recovery tail only — never interrupt during the roll dodge burst.
        PlayerAnim::Roll => !in_roll_move,
        PlayerAnim::JumpStart => true,
        _ => false,
    }
}

fn grounded_locomotion_anim(
    roll_pressed: bool,
    wants_crouch: bool,
    sprint_intent: bool,
    has_input: bool,
    has_forward_input: bool,
    is_crouching: bool,
) -> PlayerAnim {
    if roll_pressed {
        return PlayerAnim::Roll;
    }
    if wants_crouch || is_crouching {
        if has_input {
            return PlayerAnim::CrouchWalk;
        }
        return PlayerAnim::CrouchIdle;
    }
    if sprint_intent && has_forward_input && has_input {
        return PlayerAnim::Sprint;
    }
    if has_input {
        return PlayerAnim::Walk;
    }
    PlayerAnim::Idle
}

fn clear_roll_oneshot(timers: &mut PlayerAnimTimers) {
    timers.oneshot_timer = 0.0;
    timers.roll_move_timer = 0.0;
    timers.roll_direction = Vec3::ZERO;
}

fn is_loop_anim(anim: &PlayerAnim) -> bool {
    matches!(
        anim,
        PlayerAnim::Idle
            | PlayerAnim::Walk
            | PlayerAnim::Sprint
            | PlayerAnim::CrouchIdle
            | PlayerAnim::CrouchWalk
            | PlayerAnim::JumpLoop
    )
}

fn transition_duration(from: Option<&PlayerAnim>, to: &PlayerAnim) -> Duration {
    let secs = match (from, to) {
        (None, _) => 0.0,
        (Some(PlayerAnim::Roll), PlayerAnim::JumpStart) => 0.08,
        (Some(PlayerAnim::Roll), _)
            if matches!(
                to,
                PlayerAnim::Idle
                    | PlayerAnim::Walk
                    | PlayerAnim::Sprint
                    | PlayerAnim::CrouchIdle
                    | PlayerAnim::CrouchWalk
            ) =>
        {
            0.12
        }
        (Some(_), PlayerAnim::JumpStart) | (Some(_), PlayerAnim::Roll) => 0.05,
        (Some(PlayerAnim::JumpLoop), PlayerAnim::JumpLand)
        | (Some(PlayerAnim::JumpStart), PlayerAnim::JumpLand) => 0.08,
        (Some(PlayerAnim::JumpLand), _)
        | (Some(PlayerAnim::JumpStart), PlayerAnim::Sprint)
        | (Some(PlayerAnim::JumpStart), PlayerAnim::Walk)
        | (Some(PlayerAnim::JumpStart), PlayerAnim::CrouchWalk)
        | (Some(PlayerAnim::JumpStart), PlayerAnim::CrouchIdle) => 0.08,
        (Some(PlayerAnim::Walk), PlayerAnim::Sprint)
        | (Some(PlayerAnim::Sprint), PlayerAnim::Walk) => 0.12,
        (Some(PlayerAnim::CrouchIdle), PlayerAnim::CrouchWalk)
        | (Some(PlayerAnim::CrouchWalk), PlayerAnim::CrouchIdle) => 0.12,
        (Some(_), to) if is_loop_anim(to) => 0.15,
        _ => 0.1,
    };
    Duration::from_secs_f32(secs)
}

fn decompose_hit_velocity(velocity: Vec3, normal: Vec3, up: Vec3) -> VelocityDecomposition {
    let normal = normal.normalize_or_zero();
    let normal_part = normal * normal.dot(velocity);
    let tangent_part = velocity - normal_part;

    let horizontal_tangent_dir = normal.cross(up).normalize_or_zero();
    let horizontal_tangent = horizontal_tangent_dir * tangent_part.dot(horizontal_tangent_dir);
    let vertical_tangent = tangent_part - horizontal_tangent;

    VelocityDecomposition {
        normal_part,
        horizontal_tangent,
        vertical_tangent,
    }
}

fn split_into_components(v: Vec3, up: Vec3) -> [Vec3; 2] {
    let vertical_component = up * v.dot(up);
    let horizontal_component = v - vertical_component;
    [horizontal_component, vertical_component]
}

fn try_autostep(
    spatial_query: &SpatialQuery,
    entity: Entity,
    transform: &Transform,
    wish_dir: Vec3,
) -> Option<f32> {
    if wish_dir.length_squared() < 0.01 {
        return None;
    }
    let filter = SpatialQueryFilter::default().with_excluded_entities([entity]);
    let fwd = Dir3::new(wish_dir.normalize()).ok()?;
    let origin = transform.translation.adjust_precision();

    let foot_origin = origin + Vec3::new(0.0, -0.15, 0.0);
    if spatial_query
        .cast_ray(
            foot_origin,
            fwd,
            STEP_PROBE_DISTANCE.adjust_precision(),
            true,
            &filter,
        )
        .is_none()
    {
        return None;
    }

    let high_origin = origin + Vec3::new(0.0, STEP_HEIGHT, 0.0);
    if spatial_query
        .cast_ray(
            high_origin,
            fwd,
            STEP_PROBE_DISTANCE.adjust_precision(),
            true,
            &filter,
        )
        .is_some()
    {
        return None;
    }

    let ahead = high_origin + wish_dir.adjust_precision() * (STEP_PROBE_DISTANCE * 0.85);
    let hit = spatial_query.cast_ray(
        ahead,
        Dir3::NEG_Y,
        (STEP_HEIGHT + 0.15).adjust_precision(),
        true,
        &filter,
    )?;
    let ground_y = ahead.y - hit.distance;
    let step_up = ground_y - origin.y;
    if step_up > 0.02 && step_up <= STEP_HEIGHT + 0.05 {
        Some(step_up.adjust_precision())
    } else {
        None
    }
}

fn apply_crouch_blend(
    crouch_blend: &mut CrouchBlend,
    crouch_state: &mut CrouchState,
    target: f32,
    dt: f32,
    transform: &mut Transform,
    entity: Entity,
    visual: &PlayerVisual,
    commands: &mut Commands,
) {
    let prev_t = crouch_blend.t;
    if crouch_blend.t < target {
        crouch_blend.t = (crouch_blend.t + dt / CROUCH_BLEND_TIME).min(target);
    } else if crouch_blend.t > target {
        crouch_blend.t = (crouch_blend.t - dt / CROUCH_BLEND_TIME).max(target);
    }

    let delta_drop = CROUCH_CENTER_DROP * (crouch_blend.t - prev_t);
    transform.translation.y -= delta_drop;

    let mesh_y = MESH_Y_OFFSET_STAND.lerp(MESH_Y_OFFSET_CROUCH, crouch_blend.t);
    commands
        .entity(visual.mesh)
        .insert(Transform::from_xyz(0.0, mesh_y, 0.0));

    let logical_crouch = crouch_blend.t > 0.5;
    crouch_state.is_crouching = logical_crouch;

    if crouch_blend.t >= 1.0 && !crouch_state.collider_is_crouch {
        crouch_state.collider_is_crouch = true;
        commands
            .entity(entity)
            .insert(Collider::capsule(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT_CROUCH));
    } else if crouch_blend.t <= 0.0 && crouch_state.collider_is_crouch {
        crouch_state.collider_is_crouch = false;
        commands
            .entity(entity)
            .insert(Collider::capsule(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT_STAND));
    }
}

pub fn spawn_player(mut commands: Commands, asset_server: Res<AssetServer>) {
    let player = commands
        .spawn((
            Player,
            Speed {
                walk: WALK_SPEED,
                sprint: SPRINT_SPEED,
                crouch: CROUCH_SPEED,
            },
            PlayerAnimState::default(),
            LastPlayedAnim::default(),
            PlayerAnimTimers::default(),
            JumpState::default(),
            CrouchState::default(),
            GroundedState::default(),
            RigidBody::Kinematic,
            Collider::capsule(CAPSULE_RADIUS, CAPSULE_HALF_HEIGHT_STAND),
            CustomPositionIntegration,
            LinearVelocity::default(),
            Transform::from_xyz(0.0, 3.0, 0.0),
            TransformInterpolation,
            Visibility::Visible,
        ))
        .id();

    commands.entity(player).insert((
        CrouchBlend::default(),
        SprintState::default(),
        GroundDetection::default(),
        LocomotionDebug::default(),
    ));

    let mesh = commands
        .spawn((
            PlayerMesh,
            SceneRoot(asset_server.load(
                bevy::gltf::GltfAssetLabel::Scene(0).from_asset(crate::game::MODEL_GLTF),
            )),
            Transform::from_xyz(0.0, MESH_Y_OFFSET_STAND, 0.0),
        ))
        .id();

    commands.entity(player).add_child(mesh);
    commands.entity(player).insert(PlayerVisual { mesh });
}

pub fn detect_ground(
    mut query: Query<
        (Entity, &Transform, &CrouchBlend, &GroundDetection, &mut GroundedState),
        With<Player>,
    >,
    spatial_query: SpatialQuery,
) {
    for (entity, transform, crouch_blend, ground_detection, mut grounded) in &mut query {
        let hit = spatial_query.cast_ray(
            transform.translation.adjust_precision(),
            Dir3::NEG_Y,
            ground_ray_length(crouch_blend.t).adjust_precision(),
            true,
            &SpatialQueryFilter::default().with_excluded_entities([entity]),
        );
        if let Some(h) = hit {
            let normal = h.normal.f32().normalize_or_zero();
            let slope = Vec3::Y.angle_between(normal);
            grounded.is_grounded = slope <= ground_detection.max_angle;
            if grounded.is_grounded {
                grounded.ground_normal = normal;
                grounded.slope_angle = slope;
            } else {
                grounded.ground_normal = Vec3::Y;
                grounded.slope_angle = 0.0;
            }
        } else {
            grounded.is_grounded = false;
            grounded.ground_normal = Vec3::Y;
            grounded.slope_angle = 0.0;
        }
    }
}

pub fn move_player(
    mut player_input: ResMut<PlayerInput>,
    mut query: Query<
        (
            Entity,
            &mut Transform,
            &Speed,
            &mut PlayerAnimState,
            &mut PlayerAnimTimers,
            &mut JumpState,
            &mut CrouchState,
            &mut CrouchBlend,
            &mut SprintState,
            &mut LocomotionDebug,
            &GroundDetection,
            &GroundedState,
            &mut LinearVelocity,
            &Collider,
            &PlayerVisual,
        ),
        With<Player>,
    >,
    camera_query: Query<&OrbitCamera>,
    animations: Option<Res<PlayerAnimations>>,
    time: Res<Time<Fixed>>,
    move_and_slide: MoveAndSlide,
    spatial_query: SpatialQuery,
    mut commands: Commands,
) {
    let Ok((
        entity,
        mut transform,
        speed,
        mut anim_state,
        mut timers,
        mut jump_state,
        mut crouch_state,
        mut crouch_blend,
        mut sprint_state,
        mut loco_debug,
        ground_detection,
        grounded,
        mut velocity,
        collider,
        visual,
    )) = query.single_mut()
    else {
        return;
    };
    let Ok(orbit) = camera_query.single() else {
        return;
    };
    let dt = time.delta_secs();
    let anim_at_start = anim_state.current.clone();

    if timers.oneshot_timer > 0.0 {
        timers.oneshot_timer = (timers.oneshot_timer - dt).max(0.0);
    }
    if timers.roll_move_timer > 0.0 {
        timers.roll_move_timer = (timers.roll_move_timer - dt).max(0.0);
    }
    if timers.roll_cooldown > 0.0 {
        timers.roll_cooldown = (timers.roll_cooldown - dt).max(0.0);
    }
    if timers.land_recovery_timer > 0.0 {
        timers.land_recovery_timer = (timers.land_recovery_timer - dt).max(0.0);
    }

    let in_roll_anim =
        matches!(anim_state.current, PlayerAnim::Roll) && timers.oneshot_timer > 0.0;
    let in_roll_move = in_roll_anim && timers.roll_move_timer > 0.0;
    let in_land_oneshot =
        matches!(anim_state.current, PlayerAnim::JumpLand) && timers.oneshot_timer > 0.0;
    let in_land_recovery = in_land_oneshot && timers.land_recovery_timer > 0.0;
    let pending_land = grounded.is_grounded
        && jump_state.airborne
        && matches!(
            anim_state.current,
            PlayerAnim::JumpLoop | PlayerAnim::JumpStart
        );
    let pending_roll_land = pending_land
        && jump_state.max_fall_speed >= HEAVY_LAND_SPEED
        && timers.roll_cooldown <= 0.0;
    let hard_locomotion_locked = in_roll_move;
    let input_locked = in_roll_move || in_land_recovery;

    let wants_crouch = !input_locked && player_input.crouch;
    let jump_pressed = !input_locked && player_input.jump_buffered;
    let wants_sprint = !input_locked && player_input.sprint;
    let roll_wants = !in_roll_anim
        && player_input.roll_buffered
        && timers.roll_cooldown <= 0.0
        && grounded.is_grounded;

    let mut crouch_target = if wants_crouch && !jump_pressed && grounded.is_grounded {
        1.0
    } else {
        0.0
    };
    if crouch_blend.t > 0.5 && crouch_target < 1.0 && grounded.is_grounded {
        if ceiling_blocks_stand(&spatial_query, entity, &transform) {
            crouch_target = 1.0;
        }
    }

    let roll_blocked_by_ceiling = roll_wants
        && crouch_blend.t > 0.5
        && ceiling_blocks_stand(&spatial_query, entity, &transform);
    if roll_wants && crouch_blend.t > 0.5 && !roll_blocked_by_ceiling {
        crouch_target = 0.0;
    }
    let roll_pressed = roll_wants && !roll_blocked_by_ceiling;

    apply_crouch_blend(
        &mut crouch_blend,
        &mut crouch_state,
        crouch_target,
        dt,
        &mut transform,
        entity,
        visual,
        &mut commands,
    );
    let is_crouching = crouch_state.is_crouching;

    let input = player_input.move_axis;
    let has_input = input != Vec2::ZERO;
    let has_forward_input = input.y > 0.0;

    let horizontal_speed = Vec2::new(velocity.x, velocity.z).length();

    let sprint_input = wants_sprint
        && has_forward_input
        && has_input
        && !is_crouching
        && grounded.is_grounded;
    let can_enter_sprint = sprint_input
        && (horizontal_speed > SPRINT_HYSTERESIS_SPEED || sprint_state.was_sprinting);

    if can_enter_sprint {
        sprint_state.was_sprinting = true;
        sprint_state.bleed_timer = 0.0;
        sprint_state.stop_timer = 0.0;
    } else {
        if sprint_state.was_sprinting
            && horizontal_speed > SPRINT_STOP_MIN_SPEED
            && !player_input.sprint
        {
            sprint_state.stop_timer = SPRINT_STOP_TIME;
        }
        if sprint_state.was_sprinting
            && sprint_state.bleed_timer <= 0.0
            && horizontal_speed > 0.5
        {
            sprint_state.bleed_timer = SPRINT_BLEED_TIME;
        }
        sprint_state.was_sprinting = false;
    }

    if sprint_state.bleed_timer > 0.0 {
        sprint_state.bleed_timer = (sprint_state.bleed_timer - dt).max(0.0);
    }
    if sprint_state.stop_timer > 0.0 {
        sprint_state.stop_timer = (sprint_state.stop_timer - dt).max(0.0);
    }
    let in_sprint_stop = sprint_state.stop_timer > 0.0 && !can_enter_sprint;
    let coasting = sprint_state.bleed_timer > 0.0;

    let effective_sprint = can_enter_sprint || (coasting && !is_crouching);

    let yaw_rot = Quat::from_rotation_y(orbit.yaw);
    let wish_dir = if has_input {
        let n = input.normalize();
        yaw_rot * Vec3::new(n.x, 0.0, -n.y)
    } else {
        Vec3::ZERO
    };
    loco_debug.wish_dir = wish_dir;

    let mut target_speed = if is_crouching {
        speed.crouch
    } else if effective_sprint {
        if sprint_state.bleed_timer > 0.0 && !can_enter_sprint {
            let bleed_t = sprint_state.bleed_timer / SPRINT_BLEED_TIME;
            speed.walk + (speed.sprint - speed.walk) * bleed_t
        } else {
            speed.sprint
        }
    } else {
        speed.walk
    };

    let speed_factor = if input.y < 0.0 {
        BACKWARD_SPEED_FACTOR
    } else if input.x.abs() > input.y.abs() {
        STRAFE_SPEED_FACTOR
    } else {
        1.0
    };
    target_speed *= speed_factor;
    if grounded.is_grounded && has_input && wish_dir.length_squared() > 0.01 {
        target_speed *= slope_speed_multiplier(
            grounded.ground_normal,
            wish_dir,
            ground_detection.max_angle,
            grounded.slope_angle,
        );
    }

    let sprint_intent = wants_sprint && has_forward_input && has_input && !is_crouching;
    let locomotion_intent = has_input
        || wants_sprint
        || wants_crouch
        || jump_pressed
        || jump_state.jump_buffer > 0.0
        || roll_pressed;
    let interrupt_oneshot = can_interrupt_oneshot(
        &anim_state.current,
        in_roll_move,
        &timers,
        locomotion_intent,
        grounded.is_grounded,
    );

    // Buffered re-jump when Space is held through landing.
    if matches!(anim_at_start, PlayerAnim::JumpLand)
        && player_input.jump_held
        && (interrupt_oneshot || timers.oneshot_timer <= 0.0)
    {
        jump_state.jump_buffer = JUMP_BUFFER;
    }

    // --- Horizontal movement ---
    if hard_locomotion_locked && !in_roll_move && !roll_pressed {
        velocity.x = 0.0;
        velocity.z = 0.0;
    } else if in_roll_move || roll_pressed {
        let roll_dir = if roll_pressed {
            if wish_dir.length_squared() > 0.01 {
                wish_dir.normalize()
            } else {
                transform.forward().with_y(0.0).normalize_or_zero()
            }
        } else {
            timers.roll_direction
        };
        if roll_dir.length_squared() > 0.01 {
            velocity.x = roll_dir.x * ROLL_SPEED;
            velocity.z = roll_dir.z * ROLL_SPEED;
        }
    } else if has_input {
        let accel = if grounded.is_grounded {
            if effective_sprint {
                SPRINT_ACCEL
            } else if is_crouching {
                CROUCH_ACCEL
            } else {
                GROUND_ACCEL
            }
        } else {
            AIR_ACCEL
        };
        let tv = wish_dir * target_speed;
        velocity.x += (tv.x - velocity.x) * (accel * dt).min(1.0);
        velocity.z += (tv.z - velocity.z) * (accel * dt).min(1.0);
    } else if grounded.is_grounded {
        let decel_rate = if in_sprint_stop {
            SPRINT_STOP_DECEL
        } else if coasting && horizontal_speed > speed.walk {
            COAST_GROUND_DECEL
        } else {
            GROUND_DECEL
        };
        let decel = (decel_rate * dt).min(1.0);
        velocity.x *= 1.0 - decel;
        velocity.z *= 1.0 - decel;
        if Vec2::new(velocity.x, velocity.z).length() < 0.01 {
            velocity.x = 0.0;
            velocity.z = 0.0;
        }
    } else {
        let decel = (AIR_DECEL * dt).min(1.0);
        velocity.x *= 1.0 - decel;
        velocity.z *= 1.0 - decel;
    }

    // --- Coyote time + jump buffer ---
    if !grounded.is_grounded {
        jump_state.airborne = true;
        jump_state.airborne_time += dt;
        if velocity.y < 0.0 {
            jump_state.max_fall_speed = jump_state.max_fall_speed.max(-velocity.y);
        }
    } else {
        jump_state.airborne_time = 0.0;
    }
    if grounded.is_grounded {
        jump_state.coyote_timer = COYOTE_TIME;
    } else {
        jump_state.coyote_timer = (jump_state.coyote_timer - dt).max(0.0);
    }
    if jump_pressed {
        jump_state.jump_buffer = JUMP_BUFFER;
        player_input.jump_buffered = false;
    }

    let can_jump =
        (grounded.is_grounded || jump_state.coyote_timer > 0.0) && crouch_blend.t < 0.5;
    let should_jump = can_jump && jump_state.jump_buffer > 0.0;
    let just_jumped = should_jump;
    let sprint_takeoff = effective_sprint || sprint_state.bleed_timer > 0.0;

    // --- Vertical ---
    if should_jump {
        velocity.y = if sprint_takeoff {
            JUMP_VELOCITY_SPRINT
        } else {
            JUMP_VELOCITY
        };
        jump_state.jump_buffer = 0.0;
        jump_state.coyote_timer = 0.0;
        jump_state.active = true;
        if sprint_takeoff {
            sprint_state.bleed_timer = SPRINT_BLEED_TIME;
        }
        if crouch_blend.t > 0.0 {
            apply_crouch_blend(
                &mut crouch_blend,
                &mut crouch_state,
                0.0,
                dt,
                &mut transform,
                entity,
                visual,
                &mut commands,
            );
        }
    } else if player_input.jump_released && velocity.y > JUMP_APEX_VY {
        velocity.y *= JUMP_CUT_MULTIPLIER;
    } else {
        jump_state.jump_buffer = (jump_state.jump_buffer - dt).max(0.0);
        let ascending_jump = jump_state.active && velocity.y > 0.0;
        if grounded.is_grounded && !ascending_jump {
            velocity.y = velocity.y.min(0.0).max(-2.0);
        } else {
            velocity.y = (velocity.y + GRAVITY * dt).max(-30.0);
        }
    }

    // --- Autostep ---
    if grounded.is_grounded
        && has_input
        && !in_roll_move
        && !just_jumped
        && velocity.y <= 0.0
    {
        if let Some(step_up) = try_autostep(&spatial_query, entity, &transform, wish_dir) {
            transform.translation.y += step_up;
        }
    }

    let up = Vec3::Y;
    let max_slope = ground_detection.max_angle;
    let mut hit_ground_or_ceiling = false;
    let mut ceiling_bonked = false;
    let slide_velocity = velocity.0;

    // --- MoveAndSlide with slope + ceiling handling ---
    let result = move_and_slide.move_and_slide(
        &collider,
        transform.translation.adjust_precision(),
        transform.rotation.adjust_precision(),
        slide_velocity.adjust_precision(),
        time.delta(),
        &MoveAndSlideConfig::default(),
        &SpatialQueryFilter::default().with_excluded_entities([entity]),
        |hit| {
            let normal = hit.normal.adjust_precision().f32();
            let angle = up.angle_between(normal);
            let is_ground = angle <= max_slope;
            let is_ceiling = is_ground && up.dot(normal) < -0.5;

            if is_ceiling && velocity.y > 0.0 {
                velocity.y = 0.0;
                ceiling_bonked = true;
            }

            let lin_vel = hit.velocity.f32();
            let [horizontal_component, vertical_component] = split_into_components(lin_vel, up);

            let horizontal_velocity_decomposition =
                decompose_hit_velocity(horizontal_component, normal, up);
            let decomposition = decompose_hit_velocity(lin_vel, normal, up);

            let slipping_intent =
                up.dot(horizontal_velocity_decomposition.vertical_tangent) < -0.001;
            let slipping = up.dot(decomposition.vertical_tangent) < -0.001;
            let climbing_intent = up.dot(vertical_component) > 0.0;
            let climbing = up.dot(decomposition.vertical_tangent) > 0.0;

            let projected = if !is_ground && climbing && !climbing_intent {
                decomposition.horizontal_tangent + decomposition.normal_part
            } else if is_ground && slipping && !slipping_intent {
                decomposition.horizontal_tangent + decomposition.normal_part
            } else {
                decomposition.horizontal_tangent
                    + decomposition.vertical_tangent
                    + decomposition.normal_part
            };

            *hit.velocity = projected.adjust_precision();

            if is_ground || is_ceiling {
                hit_ground_or_ceiling = true;
            }

            MoveAndSlideHitResponse::Accept
        },
    );

    transform.translation = result.position.f32();

    if hit_ground_or_ceiling {
        let velocity_along_up = velocity.dot(up);
        let new_velocity_along_up = result.projected_velocity.f32().dot(up);
        velocity.0 += (new_velocity_along_up - velocity_along_up) * up;
    }

    if hard_locomotion_locked || in_roll_move || roll_pressed {
        velocity.x = if in_roll_move || roll_pressed {
            velocity.x
        } else {
            0.0
        };
        velocity.z = if in_roll_move || roll_pressed {
            velocity.z
        } else {
            0.0
        };
    } else if has_input || !grounded.is_grounded {
        velocity.x = result.projected_velocity.f32().x;
        velocity.z = result.projected_velocity.f32().z;
    } else {
        let decel_rate = if in_sprint_stop {
            SPRINT_STOP_DECEL
        } else if coasting && horizontal_speed > speed.walk {
            COAST_GROUND_DECEL
        } else {
            GROUND_DECEL
        };
        let decel = (decel_rate * dt).min(1.0);
        velocity.x *= 1.0 - decel;
        velocity.z *= 1.0 - decel;
        if Vec2::new(velocity.x, velocity.z).length() < 0.01 {
            velocity.x = 0.0;
            velocity.z = 0.0;
        }
    }

    if roll_pressed {
        player_input.roll_buffered = false;
    }

    let jump_velocity = if sprint_takeoff {
        JUMP_VELOCITY_SPRINT
    } else {
        JUMP_VELOCITY
    };
    if just_jumped {
        velocity.y = jump_velocity;
        if grounded.is_grounded {
            transform.translation.y += 0.12;
        }
    } else if ceiling_bonked {
        velocity.y = 0.0;
    } else if result.projected_velocity.f32().y < velocity.y
        && !(jump_state.active && velocity.y > 0.0)
    {
        velocity.y = result.projected_velocity.f32().y;
    }

    if jump_state.active && grounded.is_grounded && velocity.y <= 0.0 && !just_jumped {
        jump_state.active = false;
        if matches!(
            anim_state.current,
            PlayerAnim::JumpStart | PlayerAnim::JumpLoop
        ) {
            timers.oneshot_timer = 0.0;
        }
    }

    // --- Facing ---
    let face_dir = if in_roll_move || roll_pressed {
        if roll_pressed && wish_dir.length_squared() > 0.01 {
            wish_dir
        } else if timers.roll_direction.length_squared() > 0.01 {
            timers.roll_direction
        } else {
            Vec3::new(velocity.x, 0.0, velocity.z)
        }
    } else if wish_dir.length_squared() > 0.01 {
        wish_dir
    } else {
        Vec3::ZERO
    };
    if face_dir.length_squared() > 0.01 {
        let yaw = (-face_dir.z).atan2(face_dir.x) - std::f32::consts::FRAC_PI_2;
        let face_rate = if in_roll_move || roll_pressed {
            ROLL_FACE_SLERP
        } else if effective_sprint {
            SPRINT_FACE_SLERP
        } else {
            FACE_SLERP
        };
        transform.rotation = transform.rotation.slerp(
            Quat::from_rotation_y(yaw),
            face_rate * dt,
        );
    }

    let in_oneshot = timers.oneshot_timer > 0.0;
    let horizontal_speed = Vec2::new(velocity.x, velocity.z).length();
    let show_sprint_anim = !is_crouching
        && !in_sprint_stop
        && horizontal_speed > SPRINT_ANIM_THRESHOLD
        && ((can_enter_sprint && has_forward_input) || coasting);
    let show_walk_anim = !is_crouching
        && horizontal_speed > WALK_ANIM_THRESHOLD
        && !show_sprint_anim
        && (has_input || in_sprint_stop || (grounded.is_grounded && coasting));
    let show_crouch_walk =
        is_crouching && has_input && horizontal_speed > WALK_ANIM_THRESHOLD;

    let at_apex = velocity.y <= JUMP_APEX_VY;
    let jump_takeoff = just_jumped && jump_state.active;
    let landing = !jump_takeoff
        && grounded.is_grounded
        && jump_state.airborne
        && velocity.y <= LAND_VY_THRESHOLD
        && matches!(
            anim_state.current,
            PlayerAnim::JumpLoop | PlayerAnim::JumpStart
        );
    let roll_landing = pending_roll_land && landing;
    let soft_land = landing && jump_state.max_fall_speed < SOFT_LAND_MAX_FALL;
    if soft_land {
        jump_state.last_land_impact = jump_state.max_fall_speed;
        jump_state.active = false;
        jump_state.airborne = false;
        jump_state.max_fall_speed = 0.0;
        timers.oneshot_timer = 0.0;
    }

    // --- Animation FSM (priority tiers) ---
    // 1. JumpStart  2. Roll burst  3. JumpLand  4. Airborne  5. Roll oneshot  6. Interrupt locomotion  7. Oneshot hold  8. Locomotion
    let desired = if jump_takeoff {
        PlayerAnim::JumpStart
    } else if roll_landing {
        PlayerAnim::Roll
    } else if landing && !soft_land {
        PlayerAnim::JumpLand
    } else if !grounded.is_grounded {
        let fall_ready = jump_state.airborne_time >= FALL_LOOP_MIN_TIME
            || jump_state.max_fall_speed > 2.0
            || jump_state.active;
        match &anim_state.current {
            PlayerAnim::JumpStart if at_apex => PlayerAnim::JumpLoop,
            PlayerAnim::JumpStart => PlayerAnim::JumpStart,
            PlayerAnim::JumpLand => PlayerAnim::JumpLoop,
            _ if fall_ready => PlayerAnim::JumpLoop,
            _ => PlayerAnim::Idle,
        }
    } else if in_roll_move || roll_pressed {
        PlayerAnim::Roll
    } else if interrupt_oneshot {
        grounded_locomotion_anim(
            roll_pressed,
            wants_crouch,
            sprint_intent || effective_sprint,
            has_input,
            has_forward_input,
            is_crouching,
        )
    } else if in_oneshot {
        anim_state.current.clone()
    } else if show_crouch_walk {
        PlayerAnim::CrouchWalk
    } else if is_crouching {
        PlayerAnim::CrouchIdle
    } else if show_sprint_anim {
        PlayerAnim::Sprint
    } else if show_walk_anim {
        PlayerAnim::Walk
    } else {
        PlayerAnim::Idle
    };

    if anim_state.current != desired {
        let exiting_roll = matches!(anim_state.current, PlayerAnim::Roll)
            && desired != PlayerAnim::Roll;
        let interrupting_oneshot = matches!(
            anim_state.current,
            PlayerAnim::JumpLand | PlayerAnim::Roll | PlayerAnim::JumpStart
        ) && !matches!(desired, PlayerAnim::JumpLand | PlayerAnim::Roll);
        if interrupting_oneshot {
            timers.oneshot_timer = 0.0;
            timers.land_recovery_timer = 0.0;
        }
        if exiting_roll {
            clear_roll_oneshot(&mut timers);
        }

        if let Some(anims) = animations.as_ref() {
            if desired == PlayerAnim::JumpLand {
                let fall_speed = jump_state.max_fall_speed;
                let cap = medium_land_duration(fall_speed);
                timers.land_fall_speed = fall_speed;
                timers.oneshot_timer = anims.jump_land_duration.min(cap);
                timers.land_recovery_timer = LAND_RECOVERY_TIME;
            } else if let Some(dur) = oneshot_duration(&desired, anims) {
                timers.oneshot_timer = dur;
            } else {
                timers.oneshot_timer = 0.0;
            }
        }
        if desired == PlayerAnim::JumpLoop && anim_state.current == PlayerAnim::JumpStart {
            timers.oneshot_timer = 0.0;
        }
        if desired == PlayerAnim::JumpLand {
            jump_state.last_land_impact = jump_state.max_fall_speed;
            jump_state.active = false;
            jump_state.airborne = false;
            jump_state.max_fall_speed = 0.0;
        }
        if anim_state.current == PlayerAnim::Roll && desired != PlayerAnim::Roll {
            timers.roll_direction = Vec3::ZERO;
            if has_input && wish_dir.length_squared() > 0.01 {
                let speed_h = Vec2::new(velocity.x, velocity.z).length();
                if speed_h > 0.01 {
                    let dir = wish_dir.normalize();
                    velocity.x = dir.x * speed_h.min(target_speed);
                    velocity.z = dir.z * speed_h.min(target_speed);
                }
            }
        }
        if desired == PlayerAnim::Roll {
            jump_state.shake_roll = true;
            timers.roll_cooldown = ROLL_COOLDOWN;
            let move_time = animations
                .as_ref()
                .map(|a| (a.roll_duration * ROLL_MOVE_FRACTION).max(0.1))
                .unwrap_or(0.5);
            timers.roll_move_timer = move_time;
            let roll_dir = if roll_landing {
                let h = Vec3::new(velocity.x, 0.0, velocity.z);
                if h.length_squared() > 0.01 {
                    h.normalize()
                } else {
                    transform.forward().with_y(0.0).normalize_or_zero()
                }
            } else if wish_dir.length_squared() > 0.01 {
                wish_dir.normalize()
            } else {
                transform.forward().with_y(0.0).normalize_or_zero()
            };
            timers.roll_direction = roll_dir;
            if roll_landing {
                jump_state.last_land_impact = jump_state.max_fall_speed;
                jump_state.active = false;
                jump_state.airborne = false;
                jump_state.max_fall_speed = 0.0;
            }
        }
        anim_state.current = desired;
    }
}

fn anim_node(animations: &PlayerAnimations, anim: &PlayerAnim) -> AnimationNodeIndex {
    match anim {
        PlayerAnim::Idle => animations.idle,
        PlayerAnim::Walk => animations.walk,
        PlayerAnim::Sprint => animations.sprint,
        PlayerAnim::CrouchIdle => animations.crouch_idle,
        PlayerAnim::CrouchWalk => animations.crouch_walk,
        PlayerAnim::JumpStart => animations.jump_start,
        PlayerAnim::JumpLoop => animations.jump_loop,
        PlayerAnim::JumpLand => animations.jump_land,
        PlayerAnim::Roll => animations.roll,
    }
}

fn drive_animation(
    transitions: &mut AnimationTransitions,
    player: &mut AnimationPlayer,
    animations: &PlayerAnimations,
    anim: &PlayerAnim,
    prev: Option<&PlayerAnim>,
) {
    let node = anim_node(animations, anim);
    let duration = transition_duration(prev, anim);
    let active = transitions.play(player, node, duration);
    if is_loop_anim(anim) {
        active.repeat();
    }
}

pub fn update_player_animation(
    mut player_query: Query<(Entity, &PlayerAnimState, &mut LastPlayedAnim), With<Player>>,
    animations: Option<Res<PlayerAnimations>>,
    children: Query<&Children>,
    mut anim_players: Query<(
        &mut AnimationPlayer,
        &mut AnimationTransitions,
        &AnimationGraphHandle,
    )>,
) {
    let Some(animations) = animations else {
        return;
    };
    let Ok((player_entity, state, mut last_played)) = player_query.single_mut() else {
        return;
    };

    if last_played.anim.as_ref() == Some(&state.current) {
        return;
    }

    let prev = last_played.anim.as_ref();

    for child in children.iter_descendants(player_entity) {
        if let Ok((mut player, mut transitions, _)) = anim_players.get_mut(child) {
            drive_animation(
                &mut transitions,
                &mut player,
                &animations,
                &state.current,
                prev,
            );
        }
    }

    last_played.anim = Some(state.current.clone());
}

pub fn update_animation_speed(
    player_query: Query<(&PlayerAnimState, &PlayerAnimTimers), With<Player>>,
    velocity_query: Query<&LinearVelocity, With<Player>>,
    animations: Option<Res<PlayerAnimations>>,
    children: Query<&Children>,
    player_entity: Query<Entity, With<Player>>,
    mut anim_players: Query<(&mut AnimationPlayer, &AnimationTransitions)>,
) {
    let Some(animations) = animations else {
        return;
    };
    let Ok((state, timers)) = player_query.single() else {
        return;
    };
    let Ok(lin_vel) = velocity_query.single() else {
        return;
    };
    let Ok(player_entity) = player_entity.single() else {
        return;
    };

    let horizontal_speed = Vec2::new(lin_vel.x, lin_vel.z).length();
    let (node, speed_scale) = match state.current {
        PlayerAnim::Walk => (
            animations.walk,
            (horizontal_speed / WALK_SPEED).clamp(CLIP_SPEED_MIN, CLIP_SPEED_MAX),
        ),
        PlayerAnim::Sprint => (
            animations.sprint,
            (horizontal_speed / SPRINT_SPEED).clamp(CLIP_SPEED_MIN, CLIP_SPEED_MAX),
        ),
        PlayerAnim::CrouchWalk => (
            animations.crouch_walk,
            (horizontal_speed / CROUCH_SPEED).clamp(CLIP_SPEED_MIN, CLIP_SPEED_MAX),
        ),
        PlayerAnim::JumpLand if timers.land_fall_speed > 0.0 => (
            animations.jump_land,
            (timers.land_fall_speed / MEDIUM_LAND_MAX_FALL).clamp(CLIP_SPEED_MIN, CLIP_SPEED_MAX),
        ),
        _ => return,
    };

    for child in children.iter_descendants(player_entity) {
        if let Ok((mut player, transitions)) = anim_players.get_mut(child) {
            if transitions.get_main_animation() != Some(node) {
                continue;
            }
            if let Some(active) = player.animation_mut(node) {
                active.set_speed(speed_scale);
            }
        }
    }
}
