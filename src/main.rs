use avian3d::prelude::*;
use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;

mod animation;
mod camera;
mod debug;
mod game;
mod player;
mod state;
mod vfx;
mod world;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(FrameTimeDiagnosticsPlugin::default())
        .add_plugins(PhysicsPlugins::default())
        .add_plugins((
            game::GamePlugin,
            world::WorldPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
            animation::AnimationPlugin,
            vfx::VfxPlugin,
            debug::DebugPlugin,
        ))
        .run();
}
