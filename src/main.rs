use bevy::prelude::*;
mod three_d_scene;

use crate::three_d_scene::{grab_mouse, move_player, orbit_camera, setup};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, setup)
        .add_systems(Update, (move_player, orbit_camera, grab_mouse))
        .run();
}