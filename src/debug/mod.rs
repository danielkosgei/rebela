use avian3d::prelude::LinearVelocity;
use bevy::color::palettes::css::{GREEN, RED, YELLOW};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use crate::camera::components::OrbitCamera;
use crate::state::AppState;
use crate::player::anim_blend::dominant_locomotion_label;
use crate::player::components::{
    GroundedState, JumpState, LocomotionAnimBlend, LocomotionDebug, Player, PlayerAnimState,
    SprintState,
};
use crate::player::input::PlayerInput;

#[derive(Resource, Default)]
pub struct DebugHudVisible(pub bool);

#[derive(Component)]
struct DebugHudText;

#[derive(Component)]
struct FpsCounterText;

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugHudVisible>()
            .add_systems(Startup, (spawn_fps_counter, spawn_debug_hud))
            .add_systems(Update, update_fps_counter)
            .add_systems(
                Update,
                (
                    toggle_debug_hud,
                    update_debug_hud.after(toggle_debug_hud),
                    draw_locomotion_gizmos.after(toggle_debug_hud),
                    draw_camera_gizmos.after(toggle_debug_hud),
                )
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

fn spawn_fps_counter(mut commands: Commands) {
    commands.spawn((
        FpsCounterText,
        Text::new("FPS: --"),
        TextFont {
            font_size: 28.0,
            ..default()
        },
        TextColor(Color::srgb(0.35, 1.0, 0.45)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(12.0),
            ..default()
        },
    ));
}

fn update_fps_counter(
    diagnostics: Res<DiagnosticsStore>,
    mut text: Query<&mut Text, With<FpsCounterText>>,
) {
    let Ok(mut text) = text.single_mut() else {
        return;
    };
    let Some(fps) = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
    else {
        return;
    };
    **text = format!("FPS: {fps:.0}");
}

fn spawn_debug_hud(mut commands: Commands) {
    commands.spawn((
        DebugHudText,
        Text::new("Locomotion debug (G) | tuning (F3) | shoulder (C) | zoom (V)"),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::srgba(0.9, 0.95, 1.0, 0.92)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(48.0),
            left: Val::Px(12.0),
            display: Display::None,
            ..default()
        },
    ));
}

fn toggle_debug_hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut visible: ResMut<DebugHudVisible>,
    mut hud: Query<&mut Node, With<DebugHudText>>,
) {
    if !keys.just_pressed(KeyCode::KeyG) {
        return;
    }
    visible.0 = !visible.0;
    for mut node in &mut hud {
        node.display = if visible.0 {
            Display::Flex
        } else {
            Display::None
        };
    }
}

fn update_debug_hud(
    visible: Res<DebugHudVisible>,
    mut text: Query<&mut Text, With<DebugHudText>>,
    player: Query<
        (
            &LinearVelocity,
            &PlayerAnimState,
            &LocomotionAnimBlend,
            &GroundedState,
            &JumpState,
            &SprintState,
        ),
        With<Player>,
    >,
    input: Res<PlayerInput>,
) {
    if !visible.0 {
        return;
    }
    let Ok((vel, anim, blend, grounded, jump, sprint)) = player.single() else {
        return;
    };
    let Ok(mut text) = text.single_mut() else {
        return;
    };

    let speed_h = Vec2::new(vel.x, vel.z).length();
    let slope_deg = grounded.slope_angle.to_degrees();

    let loco_label = dominant_locomotion_label(blend);
    **text = format!(
        "speed: {speed_h:.2} m/s\n\
         anim: {:?} | blend: {loco_label}\n\
         weights: idle={:.2} jog={:.2} run={:.2} crouch_i={:.2} crouch_w={:.2}\n\
         grounded: {} | slope: {slope_deg:.1}°\n\
         fall_peak: {:.2} m/s | airborne: {:.2}s\n\
         sprint bleed: {:.2}s | stop: {:.2}s\n\
         input: {} | gizmos: wish=green vel=cyan\n\
         camera: pivot=magenta arm=white",
        anim.current,
        blend.idle,
        blend.walk,
        blend.sprint,
        blend.crouch_idle,
        blend.crouch_walk,
        grounded.is_grounded,
        jump.max_fall_speed,
        jump.airborne_time,
        sprint.bleed_timer,
        sprint.stop_timer,
        if input.using_gamepad { "gamepad" } else { "keyboard" },
    );
}

fn draw_locomotion_gizmos(
    visible: Res<DebugHudVisible>,
    mut gizmos: Gizmos,
    player: Query<
        (
            &Transform,
            &LinearVelocity,
            &GroundedState,
            &LocomotionDebug,
        ),
        With<Player>,
    >,
) {
    if !visible.0 {
        return;
    }
    let Ok((transform, velocity, grounded, loco)) = player.single() else {
        return;
    };

    let origin = transform.translation + Vec3::Y * 0.15;
    let vel_h = Vec3::new(velocity.x, 0.0, velocity.z);
    let speed_h = vel_h.length();

    if loco.wish_dir.length_squared() > 0.01 {
        gizmos.arrow(origin, origin + loco.wish_dir.normalize() * 1.4, GREEN);
    }

    if speed_h > 0.05 {
        gizmos.arrow(
            origin + Vec3::Y * 0.05,
            origin + Vec3::Y * 0.05 + vel_h.normalize() * speed_h.min(3.0),
            Color::srgb(0.2, 0.85, 0.95),
        );
    }

    if grounded.is_grounded && grounded.ground_normal.length_squared() > 0.01 {
        gizmos.arrow(
            origin - Vec3::Y * 0.1,
            origin - Vec3::Y * 0.1 + grounded.ground_normal * 0.9,
            YELLOW,
        );
    }

    if grounded.is_grounded {
        gizmos.sphere(origin, 0.08, Color::NONE);
        gizmos.sphere(origin, 0.08, RED.with_alpha(0.35));
    }
}

fn draw_camera_gizmos(
    visible: Res<DebugHudVisible>,
    mut gizmos: Gizmos,
    cameras: Query<(&Transform, &OrbitCamera), Without<Player>>,
) {
    if !visible.0 {
        return;
    }
    let Ok((cam_transform, orbit)) = cameras.single() else {
        return;
    };

    let pivot = orbit.last_pivot;
    let cam_pos = cam_transform.translation;
    let magenta = Color::srgb(0.9, 0.35, 0.95);

    gizmos.sphere(pivot, 0.1, Color::NONE);
    gizmos.sphere(pivot, 0.1, magenta.with_alpha(0.45));
    gizmos.line(pivot, cam_pos, Color::srgb(0.95, 0.95, 0.95));
}
