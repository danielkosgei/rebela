//! Helpers shared by tests.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

/// A headless app with real Avian physics stepping 1/60 s per `update()`,
/// and a 40 × 40 m ground slab with its top at y = 0.
pub fn physics_app() -> App {
    physics_app_with(|_| {})
}

/// Like [`physics_app`], adding the plugins under test before the app is
/// finished (plugins can't be added afterwards).
pub fn physics_app_with(plugins: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::asset::AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::world_serialization::WorldSerializationPlugin,
        PhysicsPlugins::default(),
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        1.0 / 60.0,
    )));
    plugins(&mut app);
    app.finish();
    app.cleanup();

    spawn_solid(&mut app, Vec3::new(40.0, 1.0, 40.0), Transform::from_xyz(0.0, -0.5, 0.0));
    app
}

pub fn spawn_solid(app: &mut App, size: Vec3, transform: Transform) -> Entity {
    app.world_mut()
        .spawn((
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            transform,
        ))
        .id()
}

pub fn run_for(app: &mut App, seconds: f32) {
    for _ in 0..(seconds * 60.0).round() as usize {
        app.update();
    }
}
