use bevy::prelude::*;

mod combat;
mod data;
mod game;
mod items;
mod save;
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
        .add_plugins((
            game::GamePlugin,
            save::SavePlugin,
            items::ItemsPlugin,
            stats::StatsPlugin,
            combat::CombatPlugin,
        ))
        .run();
}
