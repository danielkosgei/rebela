pub mod components;
pub mod systems;

use bevy::prelude::*;
use systems::*;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_player)
            .add_systems(
                Update,
                (
                    detect_ground,
                    move_player.after(detect_ground),
                    rotate_player_model.after(move_player),
                    update_player_animation,
                ),
            );
    }
}