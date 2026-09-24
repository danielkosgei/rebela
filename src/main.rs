use bevy::prelude::*;

mod camera;
mod combat;
mod data;
mod game;
mod items;
mod player;
mod save;
mod stats;
mod world;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Rebela".into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            game::GamePlugin,
            save::SavePlugin,
            items::ItemsPlugin,
            stats::StatsPlugin,
            combat::CombatPlugin,
            world::WorldPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
        ))
        .run();
}
