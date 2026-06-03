use bevy::prelude::*;
use three_d_scene::setup;

mod three_d_scene;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, setup)
        .run();
}