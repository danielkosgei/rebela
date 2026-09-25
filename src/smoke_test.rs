//! Boots the whole game headless (no window, no GPU) with the real plugins
//! and data, and drives it through its states. Catches what unit tests
//! can't: missing resources, conflicting queries, systems that panic when a
//! state or entity isn't there yet.

use std::time::{Duration, Instant};

use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use super::*;
use crate::enemies::Enemy;
use crate::game::AppState;
use crate::player::Player;

fn headless_game() -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .disable::<WinitPlugin>(),
    );
    add_game_plugins(&mut app);
    app.finish();
    app.cleanup();
    app
}

fn state(app: &App) -> AppState {
    *app.world().resource::<State<AppState>>().get()
}

fn count<F: bevy::ecs::query::QueryFilter>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query_filtered::<(), F>().iter(world).count()
}

fn named(app: &mut App, name: &str) -> bool {
    let world = app.world_mut();
    world.query::<&Name>().iter(world).any(|n| n.as_str() == name)
}

fn go_to(app: &mut App, to: AppState) {
    app.world_mut().resource_mut::<NextState<AppState>>().set(to);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(state(app), to);
}

#[test]
fn the_game_boots_plays_and_opens_every_menu() {
    let mut app = headless_game();

    // Assets load asynchronously: give it real time to reach Playing.
    let deadline = Instant::now() + Duration::from_secs(30);
    while state(&app) != AppState::Playing && Instant::now() < deadline {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(state(&app), AppState::Playing, "never finished loading");
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(count::<With<Player>>(&mut app), 1);
    assert_eq!(count::<With<Enemy>>(&mut app), 2);

    go_to(&mut app, AppState::Inventory);
    assert!(named(&mut app, "Inventory screen"));
    go_to(&mut app, AppState::Playing);
    assert!(!named(&mut app, "Inventory screen"), "screen despawns on exit");

    // Talk to the NPC through the real interaction event.
    let player = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<Player>>().single(world).unwrap()
    };
    let hunter = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, n)| n.as_str() == "Old Hunter")
            .map(|(e, _)| e)
            .expect("the level has the Old Hunter")
    };
    app.world_mut().trigger(crate::interaction::Interact {
        entity: hunter,
        actor: player,
    });
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(state(&app), AppState::Dialogue);
    assert!(named(&mut app, "Dialogue"));
    go_to(&mut app, AppState::Playing);
    assert!(!named(&mut app, "Dialogue"));

    go_to(&mut app, AppState::Paused);
    assert!(named(&mut app, "Pause menu"));
    go_to(&mut app, AppState::Playing);
    assert!(!named(&mut app, "Pause menu"));

    for _ in 0..60 {
        app.update();
    }
}
