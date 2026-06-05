use bevy::{
    input::mouse::MouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::camera::components::OrbitCamera;
use crate::player::components::Player;

pub fn spawn_camera(mut commands: Commands, player_query: Query<Entity, With<Player>>) {
    let Ok(player) = player_query.single() else { return; };
    commands.spawn((
        Camera3d::default(),
        Transform::default(),
        OrbitCamera {
            target: player,
            distance: 5.0,
            yaw: 0.0,
            pitch: 0.5,
        },
    ));
}

pub fn orbit_camera(
    mut mouse_motion: MessageReader<MouseMotion>,
    // Without<Player> prevents Transform conflict with rotate_player_model
    mut camera_query: Query<(&mut Transform, &mut OrbitCamera), Without<Player>>,
    player_query: Query<&Transform, (With<Player>, Without<OrbitCamera>)>,
) {
    let Ok((mut cam_transform, mut orbit)) = camera_query.single_mut() else { return; };
    let Ok(player_transform) = player_query.single() else { return; };

    for event in mouse_motion.read() {
        orbit.yaw   -= event.delta.x * 0.005;
        orbit.pitch -= event.delta.y * 0.005;
        orbit.pitch  = orbit.pitch.clamp(-0.9, 1.2);
    }

    let offset = Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0)
        * Vec3::new(0.0, 0.0, orbit.distance);

    let target_pos = player_transform.translation;
    cam_transform.translation = target_pos + offset;
    cam_transform.look_at(target_pos + Vec3::Y * 0.5, Vec3::Y);
}

pub fn grab_mouse(
    mut cursor_options: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    let Ok(mut cursor) = cursor_options.single_mut() else { return; };

    if mouse.just_pressed(MouseButton::Right) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}