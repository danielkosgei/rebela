use std::f32::consts::PI;

use avian3d::math::AdjustPrecision;
use avian3d::prelude::*;
use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    post_process::bloom::Bloom,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::camera::components::{CameraShake, OrbitCamera};
use crate::player::components::{CrouchBlend, GroundedState, JumpState, Player, SprintState};

const ORBIT_MOUSE_SENSITIVITY: f32 = 0.005;
const PITCH_MIN: f32 = -0.30;
const PITCH_MAX: f32 = 1.10;
const DISTANCE_PRESETS: [f32; 3] = [3.5, 5.0, 7.0];
const DISTANCE_SCROLL_MIN: f32 = 3.0;
const DISTANCE_SCROLL_MAX: f32 = 8.0;
const DISTANCE_SCROLL_SPEED: f32 = 0.35;
const CAMERA_COLLISION_MARGIN: f32 = 0.25;
const CAMERA_COLLISION_SMOOTH: f32 = 12.0;
const MIN_ARM_LENGTH: f32 = 1.0;
const MIN_CAMERA_HEIGHT_ABOVE_GROUND: f32 = 0.35;
const LOOK_AT_HEIGHT_OFFSET: f32 = 0.2;
const GROUND_RAY_LENGTH: f32 = 12.0;
const YAW_SMOOTH_BASE: f32 = 24.0;
const YAW_SMOOTH_SPRINT: f32 = 6.0;
const PIVOT_HEIGHT_SMOOTH: f32 = 14.0;
const SPRINT_FOV: f32 = 68.0_f32.to_radians();
const SPRINT_FOV_SPEED_THRESHOLD: f32 = 6.5;
const FOV_SMOOTH: f32 = 10.0;
const FOV_RELEASE_SPEED: f32 = 3.5;
const SHAKE_MIN_FALL: f32 = 2.5;
const SHAKE_MAX_FALL: f32 = 12.0;
const SHAKE_INTENSITY_MIN: f32 = 0.03;
const SHAKE_INTENSITY_MAX: f32 = 0.16;
const SHAKE_DURATION_MIN: f32 = 0.08;
const SHAKE_DURATION_MAX: f32 = 0.24;
const HEAVY_LAND_SPEED: f32 = 12.0;
const HEAVY_LAND_INTENSITY_MUL: f32 = 1.45;
const HEAVY_LAND_DURATION_MUL: f32 = 1.25;
const ROLL_SHAKE_INTENSITY: f32 = 0.14;
const ROLL_SHAKE_DURATION: f32 = 0.22;

fn orbit_rotation(yaw: f32, pitch: f32) -> Quat {
    Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0)
}

fn lerp_angle(from: f32, to: f32, t: f32) -> f32 {
    let mut diff = to - from;
    while diff > PI {
        diff -= PI * 2.0;
    }
    while diff < -PI {
        diff += PI * 2.0;
    }
    from + diff * t
}

fn camera_pivot(player_pos: Vec3, orbit: &OrbitCamera) -> Vec3 {
    let yaw_rot = Quat::from_rotation_y(orbit.smoothed_yaw);
    player_pos
        + Vec3::Y * orbit.current_pivot_height
        + yaw_rot * Vec3::new(orbit.shoulder_offset * orbit.shoulder_side, 0.0, 0.0)
}

fn camera_arm_offset(orbit: &OrbitCamera, distance: f32) -> Vec3 {
    orbit_rotation(orbit.smoothed_yaw, orbit.pitch) * Vec3::new(0.0, 0.0, distance)
}

fn cycle_distance_preset(orbit: &mut OrbitCamera) {
    let current_idx = DISTANCE_PRESETS
        .iter()
        .position(|&d| (d - orbit.distance).abs() < 0.05)
        .unwrap_or(1);
    let next = (current_idx + 1) % DISTANCE_PRESETS.len();
    orbit.distance = DISTANCE_PRESETS[next];
    orbit.effective_distance = orbit.distance;
}

pub fn spawn_camera(mut commands: Commands, player_query: Query<Entity, With<Player>>) {
    let Ok(player) = player_query.single() else {
        return;
    };
    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        Projection::from(PerspectiveProjection {
            fov: PerspectiveProjection::default().fov,
            ..default()
        }),
        Transform::from_xyz(0.0, 14.0, 22.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y),
        DistanceFog {
            color: Color::srgba(0.42, 0.52, 0.62, 1.0),
            directional_light_color: Color::srgba(1.0, 0.93, 0.82, 0.55),
            directional_light_exponent: 28.0,
            falloff: FogFalloff::from_visibility_colors(
                42.0,
                Color::srgb(0.38, 0.48, 0.58),
                Color::srgb(0.72, 0.8, 0.94),
            ),
        },
        Bloom::NATURAL,
        Tonemapping::TonyMcMapface,
        OrbitCamera::new(player),
        CameraShake::default(),
    ));
}

fn land_shake_from_impact(fall_speed: f32) -> (f32, f32) {
    let t = ((fall_speed - SHAKE_MIN_FALL) / (SHAKE_MAX_FALL - SHAKE_MIN_FALL)).clamp(0.0, 1.0);
    let mut intensity = f32::lerp(SHAKE_INTENSITY_MIN, SHAKE_INTENSITY_MAX, t);
    let mut duration = f32::lerp(SHAKE_DURATION_MIN, SHAKE_DURATION_MAX, t);
    if fall_speed >= HEAVY_LAND_SPEED {
        intensity *= HEAVY_LAND_INTENSITY_MUL;
        duration *= HEAVY_LAND_DURATION_MUL;
    }
    (intensity, duration)
}

fn shake_offset(elapsed: f32, intensity: f32) -> Vec3 {
    Vec3::new(
        (elapsed * 47.0).sin() * intensity,
        (elapsed * 53.0).sin() * intensity * 0.55,
        (elapsed * 41.0).cos() * intensity * 0.25,
    )
}

/// Orbit yaw/pitch, V-key presets, scroll zoom, shoulder swap — before fixed timestep.
pub fn rotate_orbit_camera(
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    keys: Res<ButtonInput<KeyCode>>,
    mut orbit_query: Query<&mut OrbitCamera>,
) {
    let Ok(mut orbit) = orbit_query.single_mut() else {
        return;
    };

    if keys.just_pressed(KeyCode::KeyV) {
        cycle_distance_preset(&mut orbit);
    }

    if keys.just_pressed(KeyCode::KeyC) {
        orbit.shoulder_side *= -1.0;
    }

    if mouse_scroll.delta.y != 0.0 {
        orbit.distance = (orbit.distance - mouse_scroll.delta.y * DISTANCE_SCROLL_SPEED)
            .clamp(DISTANCE_SCROLL_MIN, DISTANCE_SCROLL_MAX);
        orbit.effective_distance = orbit.effective_distance.min(orbit.distance);
    }

    let delta = mouse_motion.delta;
    if delta != Vec2::ZERO {
        orbit.yaw -= delta.x * ORBIT_MOUSE_SENSITIVITY;
        orbit.pitch =
            (orbit.pitch - delta.y * ORBIT_MOUSE_SENSITIVITY).clamp(PITCH_MIN, PITCH_MAX);
    }
}

/// Smooth camera yaw (sprint turn lag) and pivot height (crouch).
pub fn smooth_camera_follow(
    time: Res<Time>,
    mut orbit_query: Query<&mut OrbitCamera>,
    player_query: Query<(&CrouchBlend, &SprintState, &LinearVelocity), With<Player>>,
) {
    let Ok(mut orbit) = orbit_query.single_mut() else {
        return;
    };
    let Ok((crouch_blend, sprint_state, velocity)) = player_query.get(orbit.target) else {
        return;
    };

    let dt = time.delta_secs();
    let pivot_alpha = 1.0 - (-PIVOT_HEIGHT_SMOOTH * dt).exp();
    let target_pivot = f32::lerp(
        orbit.pivot_height_stand,
        orbit.pivot_height_crouch,
        crouch_blend.t,
    );
    orbit.current_pivot_height = orbit.current_pivot_height.lerp(target_pivot, pivot_alpha);

    let speed_h = Vec2::new(velocity.x, velocity.z).length();
    let sprinting = sprint_state.bleed_timer > 0.0 || speed_h > SPRINT_FOV_SPEED_THRESHOLD;
    let turn = orbit.yaw - orbit.prev_yaw;
    orbit.prev_yaw = orbit.yaw;

    let yaw_smooth = if sprinting && turn.abs() > 0.001 {
        YAW_SMOOTH_SPRINT
    } else {
        YAW_SMOOTH_BASE
    };
    let yaw_alpha = 1.0 - (-yaw_smooth * dt).exp();
    orbit.smoothed_yaw = lerp_angle(orbit.smoothed_yaw, orbit.yaw, yaw_alpha);
}

/// Spring-arm wall collision — adjusts effective_distance before positioning.
pub fn resolve_camera_collision(
    time: Res<Time>,
    spatial_query: SpatialQuery,
    mut orbit_query: Query<&mut OrbitCamera>,
    player_query: Query<&Transform, With<Player>>,
) {
    let Ok(mut orbit) = orbit_query.single_mut() else {
        return;
    };
    let Ok(player_transform) = player_query.get(orbit.target) else {
        return;
    };

    let pivot = camera_pivot(player_transform.translation, &orbit);
    let arm = camera_arm_offset(&orbit, orbit.distance);
    let arm_len = arm.length();
    if arm_len < 0.01 {
        return;
    }

    let filter = SpatialQueryFilter::default().with_excluded_entities([orbit.target]);
    let target_distance = if let Some(hit) = spatial_query.cast_ray(
        pivot.adjust_precision(),
        Dir3::new_unchecked((arm / arm_len).adjust_precision()),
        arm_len.adjust_precision(),
        true,
        &filter,
    ) {
        (hit.distance - CAMERA_COLLISION_MARGIN).clamp(MIN_ARM_LENGTH, orbit.distance)
    } else {
        orbit.distance
    };

    let alpha = 1.0 - (-CAMERA_COLLISION_SMOOTH * time.delta_secs()).exp();
    orbit.effective_distance = orbit.effective_distance.lerp(target_distance, alpha);
}

/// Follow the interpolated player with over-the-shoulder framing.
pub fn translate_orbit_camera(
    mut camera_query: Query<(&mut Transform, &mut OrbitCamera), Without<Player>>,
    player_query: Query<&Transform, (With<Player>, Without<OrbitCamera>)>,
    spatial_query: SpatialQuery,
) {
    let Ok((mut cam_transform, mut orbit)) = camera_query.single_mut() else {
        return;
    };
    let Ok(player_transform) = player_query.get(orbit.target) else {
        return;
    };

    let pivot = camera_pivot(player_transform.translation, &orbit);
    orbit.last_pivot = pivot;

    let mut cam_pos = pivot + camera_arm_offset(&orbit, orbit.effective_distance);
    let filter = SpatialQueryFilter::default().with_excluded_entities([orbit.target]);
    if let Some(hit) = spatial_query.cast_ray(
        cam_pos.adjust_precision(),
        Dir3::NEG_Y,
        GROUND_RAY_LENGTH.adjust_precision(),
        true,
        &filter,
    ) {
        let ground_y = cam_pos.y - hit.distance;
        cam_pos.y = cam_pos.y.max(ground_y + MIN_CAMERA_HEIGHT_ABOVE_GROUND);
    }

    cam_transform.translation = cam_pos;
    cam_transform.look_at(pivot + Vec3::Y * LOOK_AT_HEIGHT_OFFSET, Vec3::Y);
}

/// Trigger shake from landing impact and apply decaying offset to the camera.
pub fn apply_camera_shake(
    time: Res<Time>,
    mut camera_query: Query<(&mut Transform, &mut CameraShake, &OrbitCamera), With<Camera3d>>,
    mut player_query: Query<&mut JumpState, With<Player>>,
) {
    let Ok((mut cam_transform, mut shake, orbit)) = camera_query.single_mut() else {
        return;
    };

    if let Ok(mut jump_state) = player_query.get_mut(orbit.target) {
        if jump_state.shake_roll {
            shake.intensity = ROLL_SHAKE_INTENSITY;
            shake.duration = ROLL_SHAKE_DURATION;
            shake.timer = ROLL_SHAKE_DURATION;
            jump_state.shake_roll = false;
        } else if jump_state.last_land_impact >= SHAKE_MIN_FALL {
            let (intensity, duration) = land_shake_from_impact(jump_state.last_land_impact);
            shake.intensity = intensity;
            shake.duration = duration;
            shake.timer = duration;
            jump_state.last_land_impact = 0.0;
        }
    }

    if shake.timer <= 0.0 {
        return;
    }

    shake.timer = (shake.timer - time.delta_secs()).max(0.0);
    let elapsed = shake.duration - shake.timer;
    let fade = if shake.duration > 0.0 {
        (shake.timer / shake.duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    cam_transform.translation += shake_offset(elapsed, shake.intensity * fade);
}

/// Widen FOV while sprinting; sticky through sprint jumps until grounded and slow.
pub fn update_sprint_fov(
    time: Res<Time>,
    mut camera_query: Query<(&mut Projection, &mut OrbitCamera), With<Camera3d>>,
    player_query: Query<
        (&SprintState, &GroundedState, &JumpState, &LinearVelocity),
        With<Player>,
    >,
) {
    let Ok((mut projection, mut orbit)) = camera_query.single_mut() else {
        return;
    };
    let Ok((sprint_state, grounded, jump_state, velocity)) = player_query.get(orbit.target) else {
        return;
    };

    let Projection::Perspective(perspective) = projection.as_mut() else {
        return;
    };

    let speed_h = Vec2::new(velocity.x, velocity.z).length();
    if sprint_state.bleed_timer > 0.0
        || speed_h > SPRINT_FOV_SPEED_THRESHOLD
        || (jump_state.airborne && speed_h > 4.0)
    {
        orbit.fov_boost = true;
    }
    if grounded.is_grounded && speed_h < 3.5 && sprint_state.bleed_timer <= 0.0 {
        orbit.fov_boost = false;
    }

    let default_fov = PerspectiveProjection::default().fov;
    let target_fov = if orbit.fov_boost { SPRINT_FOV } else { default_fov };
    let smooth = if orbit.fov_boost { FOV_SMOOTH } else { FOV_RELEASE_SPEED };
    let alpha = 1.0 - (-smooth * time.delta_secs()).exp();
    perspective.fov = perspective.fov.lerp(target_fov, alpha);
}

pub fn grab_mouse(
    mut cursor_options: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    let Ok(mut cursor) = cursor_options.single_mut() else {
        return;
    };

    if mouse.just_pressed(MouseButton::Right) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
}
