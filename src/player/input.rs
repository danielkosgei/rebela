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
    /// True when the active input device this frame was a gamepad.
    pub using_gamepad: bool,
}

const STICK_DEADZONE: f32 = 0.18;

pub fn collect_player_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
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

    let mut jump_buffered = keys.just_pressed(KeyCode::Space);
    let mut roll_buffered = keys.just_pressed(KeyCode::KeyQ);
    let mut sprint = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let mut crouch = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let mut using_gamepad = false;

    for gamepad in gamepads.iter() {
        let lx = gamepad.get(GamepadAxis::LeftStickX).unwrap_or(0.0);
        let ly = gamepad.get(GamepadAxis::LeftStickY).unwrap_or(0.0);
        let stick = Vec2::new(lx, -ly);
        if stick.length() > STICK_DEADZONE {
            move_axis = stick.normalize();
            using_gamepad = true;
        }

        sprint |= gamepad.pressed(GamepadButton::RightTrigger2);
        crouch |= gamepad.pressed(GamepadButton::LeftTrigger2);
        jump_buffered |= gamepad.just_pressed(GamepadButton::South);
        roll_buffered |= gamepad.just_pressed(GamepadButton::East);
        using_gamepad |= gamepad.pressed(GamepadButton::South)
            || gamepad.pressed(GamepadButton::East)
            || gamepad.pressed(GamepadButton::RightTrigger2)
            || gamepad.pressed(GamepadButton::LeftTrigger2);
    }

    if jump_buffered {
        input.jump_buffered = true;
    }
    if roll_buffered {
        input.roll_buffered = true;
    }

    input.move_axis = move_axis;
    input.sprint = sprint;
    input.crouch = crouch;
    input.jump_held = keys.pressed(KeyCode::Space);
    input.jump_released = keys.just_released(KeyCode::Space);
    input.using_gamepad = using_gamepad;
}
