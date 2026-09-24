use bevy::prelude::*;

mod abilities;
mod camera;
mod combat;
mod data;
mod enemies;
mod game;
mod hud;
mod interaction;
mod inventory;
mod items;
mod player;
mod save;
mod stats;
#[cfg(test)]
mod test_support;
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
            abilities::AbilitiesPlugin,
            enemies::EnemiesPlugin,
            world::WorldPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
            interaction::InteractionPlugin,
            inventory::InventoryPlugin,
            hud::HudPlugin,
        ))
        .run();
}
