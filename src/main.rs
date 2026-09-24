use bevy::prelude::*;

mod combat;
mod data;
mod game;
mod items;
mod stats;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Rebela".into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((game::GamePlugin, items::ItemsPlugin, combat::CombatPlugin))
        .run();
}
