//! Third-person orbit camera driven by the `Look` and `Zoom` actions,
//! pulled in when geometry is between it and the player. The cursor is
//! captured while playing and released while paused.

use avian3d::prelude::*;
use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use bevy_enhanced_input::prelude::Action;

use crate::controls::{Look, Zoom};
use crate::game::{AppState, GameSet};
use crate::player::{HALF_HEIGHT, Player};

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .add_systems(OnEnter(AppState::Playing), grab_cursor)
            .add_systems(OnExit(AppState::Playing), release_cursor)
            .add_systems(Update, orbit_input.in_set(GameSet::Input))
            .add_systems(
                Update,
                (
                    follow_target.in_set(GameSet::Presentation),
                    // Re-grab after the window lost focus (alt-tab etc.).
                    grab_cursor
                        .run_if(in_state(AppState::Playing))
                        .run_if(input_just_pressed(MouseButton::Left)),
                ),
            );
    }
}

#[derive(Component, Debug, Clone)]
pub struct OrbitCamera {
    /// Radians around the vertical axis; 0 looks toward -Z.
    pub yaw: f32,
    /// Radians; negative looks down.
    pub pitch: f32,
    pub distance: f32,
    pub min_distance: f32,
    pub max_distance: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.35,
            distance: 7.0,
            min_distance: 2.0,
            max_distance: 14.0,
        }
    }
}

/// Height above the player's feet the camera orbits around.
const PIVOT_HEIGHT: f32 = 1.5;
const PITCH_LIMIT: f32 = 1.4;
/// Radius of the probe that keeps the camera out of walls.
const PROBE_RADIUS: f32 = 0.25;

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Name::new("Camera"),
        Camera3d::default(),
        OrbitCamera::default(),
        Transform::from_xyz(0.0, 4.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn orbit_input(
    look: Single<&Action<Look>>,
    zoom: Single<&Action<Zoom>>,
    cursor: Single<&CursorOptions>,
    mut camera: Single<&mut OrbitCamera>,
) {
    // A free cursor means the window isn't ours to steer (e.g. alt-tabbed).
    if cursor.grab_mode == CursorGrabMode::None {
        return;
    }
    let look = **look;
    camera.yaw -= look.x;
    camera.pitch = (camera.pitch - look.y).clamp(-PITCH_LIMIT, PITCH_LIMIT);

    // Wheels report lines or pixels depending on the device; clamp so a
    // pixel-precise touchpad can't zoom from one end to the other at once.
    let zoom = zoom.clamp(-3.0, 3.0);
    camera.distance =
        (camera.distance * (1.0 - zoom * 0.1)).clamp(camera.min_distance, camera.max_distance);
}

fn follow_target(
    player: Single<(Entity, &Transform), With<Player>>,
    camera: Single<(&OrbitCamera, &mut Transform), Without<Player>>,
    spatial: SpatialQuery,
) {
    let (player, player_transform) = player.into_inner();
    let (orbit, mut transform) = camera.into_inner();

    let pivot = player_transform.translation + Vec3::Y * (PIVOT_HEIGHT - HALF_HEIGHT);
    let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0);
    let back = rotation * Vec3::Z;

    // Pull the camera in front of anything between it and the pivot.
    let distance = spatial
        .cast_shape(
            &Collider::sphere(PROBE_RADIUS),
            pivot,
            Quat::IDENTITY,
            Dir3::new(back).unwrap_or(Dir3::Z),
            &ShapeCastConfig::from_max_distance(orbit.distance),
            &SpatialQueryFilter::from_excluded_entities([player]),
        )
        .map_or(orbit.distance, |hit| hit.distance);

    transform.translation = pivot + back * distance;
    transform.rotation = rotation;
}

fn grab_cursor(mut cursor: Single<&mut CursorOptions>) {
    cursor.visible = false;
    cursor.grab_mode = CursorGrabMode::Locked;
}

fn release_cursor(mut cursor: Single<&mut CursorOptions>) {
    cursor.visible = true;
    cursor.grab_mode = CursorGrabMode::None;
}
