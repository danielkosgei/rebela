use avian3d::prelude::*;
use bevy::prelude::*;

mod animation;
mod camera;
mod player;
mod world;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(PhysicsPlugins::default())
        // Uncomment to see collider outlines while developing:
        .add_plugins(PhysicsDebugPlugin::default())
        .add_plugins((
            world::WorldPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
            animation::AnimationPlugin,
        ))
        .run();
}