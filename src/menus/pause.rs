//! The pause menu: resume, save, load, quit.

use std::path::Path;

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};

use crate::game::AppState;
use crate::hud::Notify;
use crate::save::{QUICKSAVE_PATH, load_from_path, save_to_path};
use crate::ui;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::Paused), spawn_pause_menu);
}

fn spawn_pause_menu(mut commands: Commands) {
    commands.spawn((
        Name::new("Pause menu"),
        ui::screen(AppState::Paused),
        children![(
            ui::panel(),
            children![
                ui::title("Paused"),
                (ui::button("Resume"), observe(resume)),
                (ui::button("Save"), observe(save)),
                (ui::button("Load"), observe(load)),
                (ui::button("Quit"), observe(quit)),
            ],
        )],
    ));
}

fn resume(_: On<Activate>, mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Playing);
}

fn save(_: On<Activate>, mut commands: Commands) {
    commands.queue(|world: &mut World| {
        let message = match save_to_path(world, Path::new(QUICKSAVE_PATH)) {
            Ok(()) => "Game saved".to_string(),
            Err(err) => format!("Save failed: {err}"),
        };
        world.trigger(Notify(message));
    });
}

fn load(_: On<Activate>, mut commands: Commands) {
    commands.queue(|world: &mut World| {
        match load_from_path(world, Path::new(QUICKSAVE_PATH)) {
            Ok(()) => {
                world.trigger(Notify("Game loaded".into()));
                world.resource_mut::<NextState<AppState>>().set(AppState::Playing);
            }
            Err(err) => world.trigger(Notify(format!("Load failed: {err}"))),
        }
    });
}

fn quit(_: On<Activate>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}
