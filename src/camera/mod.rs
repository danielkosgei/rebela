pub mod components;
pub mod systems;

use bevy::prelude::*;
use systems::*;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        // PostStartup guarantees player is already spawned
        app.add_systems(PostStartup, spawn_camera)
            .add_systems(Update, (orbit_camera, grab_mouse));
    }
}