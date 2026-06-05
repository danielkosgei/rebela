use bevy::prelude::*;

/// Snapshot of player input collected before the fixed timestep loop each frame.
///
/// One-shot actions (`jump_buffered`, `roll_buffered`) latch until consumed in
/// `move_player` so presses are not dropped when FixedUpdate skips a render frame.
#[derive(Resource, Default, Clone)]
pub struct PlayerInput {
    pub move_axis: Vec2,
    pub sprint: bool,
    pub crouch: bool,
    /// Latched jump press — cleared when `move_player` consumes it.
    pub jump_buffered: bool,
    pub jump_held: bool,
    pub jump_released: bool,
    /// Latched roll press — cleared when `move_player` consumes it.
    pub roll_buffered: bool,
}

pub fn collect_player_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut input: ResMut<PlayerInput>,
) {
    let mut move_axis = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        move_axis.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) {
        move_axis.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        move_axis.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        move_axis.x += 1.0;
    }

    if keys.just_pressed(KeyCode::Space) {
        input.jump_buffered = true;
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        input.roll_buffered = true;
    }

    input.move_axis = move_axis;
    input.sprint = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    input.crouch = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    input.jump_held = keys.pressed(KeyCode::Space);
    input.jump_released = keys.just_released(KeyCode::Space);
}
