use bevy::prelude::*;

mod data;
mod game;
mod items;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Rebela".into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((game::GamePlugin, items::ItemsPlugin))
        .run();
}
