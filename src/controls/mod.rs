//! Player controls as named actions (bevy_enhanced_input).
//!
//! Every binding lives in this file: gameplay code reads actions like
//! [`Move`] or reacts to `Start<Attack>`, never to keys or buttons, so
//! rebinding is a data change here and gamepads come for free.
//!
//! Two contexts:
//! - [`Gameplay`], on the player: active only while playing.
//! - [`MenuControls`], on a standalone entity: active only while a menu is
//!   open. Opening the inventory therefore stops the character reacting.
//!
//! Toggle actions use `require_reset`, so the press that opens a menu isn't
//! seen again as "close" by the menu context on the next frame.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;

use crate::game::AppState;

pub struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EnhancedInputPlugin)
            .add_input_context::<Gameplay>()
            .add_input_context::<MenuControls>()
            .add_systems(Startup, spawn_menu_controls)
            .add_systems(OnEnter(AppState::Playing), activate_contexts)
            .add_systems(OnEnter(AppState::Paused), activate_contexts)
            .add_systems(OnEnter(AppState::Inventory), activate_contexts)
            .add_systems(OnEnter(AppState::Dialogue), activate_contexts)
            .add_observer(open_pause_menu)
            .add_observer(open_inventory)
            .add_observer(close_menu)
            .add_observer(close_inventory);
    }
}

/// Input context for controlling the character. Lives on the player.
#[derive(Component, Debug, Default)]
pub struct Gameplay;

/// Input context while a menu is open.
#[derive(Component, Debug, Default)]
pub struct MenuControls;

// Gameplay actions.

/// Desired movement relative to the camera, length 0..=1.
#[derive(InputAction)]
#[action_output(Vec2)]
pub struct Move;

/// Camera rotation this frame, in radians (x = yaw, y = pitch; +y looks down).
#[derive(InputAction)]
#[action_output(Vec2)]
pub struct Look;

/// Camera zoom this frame; positive zooms in.
#[derive(InputAction)]
#[action_output(f32)]
pub struct Zoom;

#[derive(InputAction)]
#[action_output(bool)]
pub struct Jump;

#[derive(InputAction)]
#[action_output(bool)]
pub struct Sprint;

#[derive(InputAction)]
#[action_output(bool)]
pub struct Attack;

#[derive(InputAction)]
#[action_output(bool)]
pub struct Interact;

#[derive(InputAction)]
#[action_output(bool)]
pub struct OpenInventory;

#[derive(InputAction)]
#[action_output(bool)]
pub struct Pause;

#[derive(InputAction)]
#[action_output(bool)]
pub struct QuickSave;

#[derive(InputAction)]
#[action_output(bool)]
pub struct QuickLoad;

// Menu actions.

/// Leave the current menu and resume play.
#[derive(InputAction)]
#[action_output(bool)]
pub struct Back;

#[derive(InputAction)]
#[action_output(bool)]
pub struct CloseInventory;

/// Radians of camera turn per pixel of mouse movement.
const MOUSE_SENSITIVITY: f32 = 0.003;
/// Radians per second of camera turn at full stick deflection.
const STICK_SENSITIVITY: f32 = 2.5;

fn toggle() -> ActionSettings {
    ActionSettings {
        require_reset: true,
        ..default()
    }
}

/// The gameplay context and all its bindings, for the player entity.
pub fn gameplay_controls() -> impl Bundle {
    (
        Gameplay,
        actions!(Gameplay[
            (
                Action::<Move>::new(),
                DeadZone::default(),
                Bindings::spawn((Cardinal::wasd_keys(), Axial::left_stick())),
            ),
            (
                Action::<Look>::new(),
                bindings![
                    (Binding::mouse_motion(), Scale::splat(MOUSE_SENSITIVITY)),
                    (
                        GamepadAxis::RightStickX,
                        DeadZone::default(),
                        DeltaScale::default(),
                        Scale::splat(STICK_SENSITIVITY),
                    ),
                    (
                        GamepadAxis::RightStickY,
                        SwizzleAxis::YXZ,
                        Negate::all(),
                        DeadZone::default(),
                        DeltaScale::default(),
                        Scale::splat(STICK_SENSITIVITY),
                    ),
                ],
            ),
            (
                Action::<Zoom>::new(),
                bindings![(Binding::mouse_wheel(), SwizzleAxis::YXZ)],
            ),
            (Action::<Jump>::new(), bindings![KeyCode::Space, GamepadButton::South]),
            (Action::<Sprint>::new(), bindings![KeyCode::ShiftLeft, GamepadButton::LeftThumb]),
            (Action::<Attack>::new(), bindings![MouseButton::Left, GamepadButton::RightTrigger2]),
            (Action::<Interact>::new(), bindings![KeyCode::KeyE, GamepadButton::West]),
            (
                Action::<OpenInventory>::new(),
                toggle(),
                bindings![KeyCode::KeyI, KeyCode::Tab, GamepadButton::Select],
            ),
            (
                Action::<Pause>::new(),
                toggle(),
                bindings![KeyCode::Escape, GamepadButton::Start],
            ),
            (Action::<QuickSave>::new(), bindings![KeyCode::F5]),
            (Action::<QuickLoad>::new(), bindings![KeyCode::F9]),
        ]),
    )
}

fn spawn_menu_controls(mut commands: Commands) {
    commands.spawn((
        Name::new("Menu controls"),
        MenuControls,
        ContextActivity::<MenuControls>::INACTIVE,
        actions!(MenuControls[
            (
                Action::<Back>::new(),
                toggle(),
                bindings![KeyCode::Escape, GamepadButton::East, GamepadButton::Start],
            ),
            (
                Action::<CloseInventory>::new(),
                toggle(),
                bindings![KeyCode::KeyI, KeyCode::Tab, GamepadButton::Select],
            ),
        ]),
    ));
}

/// Gameplay controls work only while playing; menu controls only in menus.
fn activate_contexts(
    mut commands: Commands,
    state: Res<State<AppState>>,
    gameplay: Query<Entity, With<Gameplay>>,
    menus: Query<Entity, With<MenuControls>>,
) {
    let playing = *state.get() == AppState::Playing;
    let in_menu = matches!(
        state.get(),
        AppState::Paused | AppState::Inventory | AppState::Dialogue
    );
    for entity in &gameplay {
        commands
            .entity(entity)
            .insert(ContextActivity::<Gameplay>::new(playing));
    }
    for entity in &menus {
        commands
            .entity(entity)
            .insert(ContextActivity::<MenuControls>::new(in_menu));
    }
}

fn open_pause_menu(_: On<Start<Pause>>, mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Paused);
}

fn open_inventory(_: On<Start<OpenInventory>>, mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Inventory);
}

fn close_menu(_: On<Start<Back>>, mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Playing);
}

fn close_inventory(
    _: On<Start<CloseInventory>>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
) {
    if *state.get() == AppState::Inventory {
        next.set(AppState::Playing);
    }
}
