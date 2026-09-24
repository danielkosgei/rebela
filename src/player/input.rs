use bevy::prelude::*;

use crate::camera::OrbitCamera;

use super::Player;

/// What the player wants to do this tick, independent of the device used.
/// Written every frame in `Update`, consumed by the fixed-step controller.
#[derive(Component, Debug, Default, Clone)]
pub struct MovementIntent {
    /// Desired horizontal direction in world space, length 0..=1.
    pub direction: Vec3,
    pub sprint: bool,
    /// Latched on press and cleared by the controller, so a press is never
    /// lost when no fixed step runs during that frame.
    pub jump: bool,
}

const STICK_DEADZONE: f32 = 0.15;

pub(super) fn read_movement_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    camera: Query<&OrbitCamera>,
    mut intent: Single<&mut MovementIntent, With<Player>>,
) {
    let mut axis = Vec2::ZERO;
    for (key, dir) in [
        (KeyCode::KeyW, Vec2::Y),
        (KeyCode::KeyS, Vec2::NEG_Y),
        (KeyCode::KeyA, Vec2::NEG_X),
        (KeyCode::KeyD, Vec2::X),
    ] {
        if keys.pressed(key) {
            axis += dir;
        }
    }
    let mut sprint = keys.pressed(KeyCode::ShiftLeft);
    let mut jump = keys.just_pressed(KeyCode::Space);

    for gamepad in &gamepads {
        let stick = gamepad.left_stick();
        if stick.length() > STICK_DEADZONE {
            axis = stick;
        }
        sprint |= gamepad.pressed(GamepadButton::LeftThumb);
        jump |= gamepad.just_pressed(GamepadButton::South);
    }

    // Movement is relative to where the camera looks, flattened to the ground.
    let yaw = camera.single().map(|c| c.yaw).unwrap_or(0.0);
    let forward = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
    let right = Quat::from_rotation_y(yaw) * Vec3::X;

    intent.direction = (forward * axis.y + right * axis.x).clamp_length_max(1.0);
    intent.sprint = sprint;
    if jump {
        intent.jump = true;
    }
}
