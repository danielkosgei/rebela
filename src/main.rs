use bevy::prelude::*;

mod abilities;
mod camera;
mod combat;
mod controls;
mod data;
mod enemies;
mod game;
mod hud;
mod interaction;
mod inventory;
mod items;
mod menus;
mod player;
mod save;
#[cfg(test)]
mod smoke_test;
mod stats;
mod story;
#[cfg(test)]
mod test_support;
mod ui;
mod world;

fn main() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Rebela".into(),
            ..default()
        }),
        ..default()
    }));
    add_game_plugins(&mut app);
    app.run();
}

/// Everything that makes up the game, on top of Bevy's plugins. Shared by
/// `main` and the headless smoke test so they can't drift apart.
fn add_game_plugins(app: &mut App) {
    app.add_plugins((ui::UiPlugin, controls::ControlsPlugin, menus::MenusPlugin))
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
            story::StoryPlugin,
            hud::HudPlugin,
        ));
}
