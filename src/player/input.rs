//! Turns control actions into the player's intent. Bindings live in
//! `controls`; nothing here knows about keys or buttons.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use bevy_enhanced_input::prelude::*;

use crate::abilities::{Loadout, UseAbility};
use crate::camera::OrbitCamera;
use crate::combat::Dead;
use crate::controls::{Attack, Jump, Move, Sprint};

use super::Player;

/// What the player wants to do this tick, independent of the device used.
/// Written every frame in `Update`, consumed by the fixed-step controller.
/// Enemy AI writes the same component.
#[derive(Component, Debug, Default, Clone)]
pub struct MovementIntent {
    /// Desired horizontal direction in world space, length 0..=1.
    pub direction: Vec3,
    pub sprint: bool,
    /// Latched on press and cleared by the controller, so a press is never
    /// lost when no fixed step runs during that frame.
    pub jump: bool,
}

pub(super) fn read_movement(
    movement: Single<&Action<Move>>,
    sprint: Single<&Action<Sprint>>,
    camera: Query<&OrbitCamera>,
    player: Single<(&mut MovementIntent, Has<Dead>), With<Player>>,
) {
    let (mut intent, dead) = player.into_inner();
    if dead {
        *intent = MovementIntent::default();
        return;
    }
    let axis: Vec2 = ***movement;

    // Movement is relative to where the camera looks, flattened to the ground.
    let yaw = camera.single().map(|c| c.yaw).unwrap_or(0.0);
    let forward = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
    let right = Quat::from_rotation_y(yaw) * Vec3::X;
    intent.direction = (forward * axis.y + right * axis.x).clamp_length_max(1.0);
    intent.sprint = ***sprint;
}

pub(super) fn jump(jump: On<Start<Jump>>, mut players: Query<&mut MovementIntent, Without<Dead>>) {
    if let Ok(mut intent) = players.get_mut(jump.context) {
        intent.jump = true;
    }
}

/// Swings toward where the camera looks. Ignored while the cursor is free,
/// so the click that re-captures it (after alt-tab) doesn't swing.
pub(super) fn attack(
    attack: On<Start<Attack>>,
    cursor: Single<&CursorOptions>,
    camera: Query<&OrbitCamera>,
    mut players: Query<(&Loadout, &mut Transform), (With<Player>, Without<Dead>)>,
    mut commands: Commands,
) {
    if cursor.grab_mode == CursorGrabMode::None {
        return;
    }
    let Ok((loadout, mut transform)) = players.get_mut(attack.context) else {
        return;
    };
    if let Ok(camera) = camera.single() {
        transform.rotation = Quat::from_rotation_y(camera.yaw);
    }
    commands.trigger(UseAbility {
        entity: attack.context,
        ability: loadout.primary.clone(),
    });
}
