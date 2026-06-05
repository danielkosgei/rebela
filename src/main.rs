use avian3d::prelude::*;
use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;

mod animation;
mod camera;
mod debug;
mod diagnostics;
mod game;
mod player;
mod state;
mod tuning;
mod vfx;
mod world;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(FrameTimeDiagnosticsPlugin::default())
        .add_plugins(PhysicsPlugins::default())
        .add_plugins((
            tuning::TuningPlugin,
            diagnostics::DiagnosticsPlugin,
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
