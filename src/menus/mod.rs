//! Full-screen menus. Each is shown while its `AppState` is active and is
//! built from the `ui` kit.

mod dialogue;
mod inventory;
mod pause;

use bevy::prelude::*;

pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((pause::plugin, inventory::plugin, dialogue::plugin));
    }
}
