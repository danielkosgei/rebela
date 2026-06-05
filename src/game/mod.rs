use bevy::asset::LoadState;
use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::camera::systems::spawn_camera;
use crate::player::systems::spawn_player;
use crate::state::AppState;

pub const MODEL_GLTF: &str = "model.glb";

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .add_systems(Startup, (queue_loading_assets, spawn_loading_screen))
            .add_systems(
                Update,
                (
                    check_loading_complete.run_if(in_state(AppState::Loading)),
                    toggle_pause,
                ),
            )
            .add_systems(
                OnExit(AppState::Loading),
                (
                    despawn_loading_screen,
                    despawn_loading_spectator,
                    spawn_player,
                    spawn_camera,
                )
                    .chain(),
            )
            .add_systems(OnEnter(AppState::Playing), unpause_cursor)
            .add_systems(OnEnter(AppState::Paused), pause_enter);
    }
}

/// Tracks the player scene until it is resident in [`Assets<Scene>`].
#[derive(Resource)]
pub struct LoadingAssets {
    pub scene: Handle<Scene>,
    pub confirmation_frames: usize,
    pub confirmation_target: usize,
}

const LOADING_CONFIRM_FRAMES: usize = 2;

#[derive(Component)]
struct LoadingScreen;

#[derive(Component)]
struct LoadingSpectator;

#[derive(Component)]
struct PauseOverlay;

fn queue_loading_assets(asset_server: Res<AssetServer>, mut commands: Commands) {
    let scene = asset_server.load(GltfAssetLabel::Scene(0).from_asset(MODEL_GLTF));

    commands.insert_resource(LoadingAssets {
        scene: scene.clone(),
        confirmation_frames: 0,
        confirmation_target: LOADING_CONFIRM_FRAMES,
    });

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 14.0, 22.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y),
        LoadingSpectator,
    ));
}

fn spawn_loading_screen(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            ..default()
        },
        LoadingScreen,
    ));

    commands.spawn((
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(12.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
        LoadingScreen,
        children![
            (
                Text::new("REBELA"),
                TextFont {
                    font_size: 52.0,
                    ..default()
                },
                TextColor(Color::srgb(0.85, 0.88, 0.95)),
            ),
            (
                Text::new("Loading..."),
                TextFont {
                    font_size: 28.0,
                    ..default()
                },
                TextColor(Color::srgb(0.55, 0.6, 0.7)),
            ),
        ],
    ));
}

fn scene_is_ready(asset_server: &AssetServer, scene: &Handle<Scene>, scenes: &Assets<Scene>) -> bool {
    if scenes.get(scene).is_some() {
        return true;
    }
    if asset_server.is_loaded(scene) {
        return true;
    }
    matches!(asset_server.load_state(scene.id()), LoadState::Loaded)
}

fn check_loading_complete(
    asset_server: Res<AssetServer>,
    scenes: Res<Assets<Scene>>,
    mut loading: ResMut<LoadingAssets>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if matches!(asset_server.load_state(loading.scene.id()), LoadState::Failed(_)) {
        error!("Failed to load {MODEL_GLTF}");
        return;
    }

    if !scene_is_ready(&asset_server, &loading.scene, &scenes) {
        loading.confirmation_frames = 0;
        return;
    }

    loading.confirmation_frames += 1;
    if loading.confirmation_frames >= loading.confirmation_target {
        next_state.set(AppState::Playing);
    }
}

fn despawn_loading_screen(mut commands: Commands, loading: Query<Entity, With<LoadingScreen>>) {
    for entity in &loading {
        commands.entity(entity).despawn();
    }
}

fn despawn_loading_spectator(
    mut commands: Commands,
    spectator: Query<Entity, With<LoadingSpectator>>,
) {
    for entity in &spectator {
        commands.entity(entity).despawn();
    }
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    match state.get() {
        AppState::Playing => next_state.set(AppState::Paused),
        AppState::Paused => next_state.set(AppState::Playing),
        AppState::Loading => {}
    }
}

fn pause_enter(mut commands: Commands, mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    if let Ok(mut cursor) = cursor.single_mut() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }

    commands.spawn((
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        PauseOverlay,
        DespawnOnExit(AppState::Paused),
        children![(
            Text::new("PAUSED\nPress Escape to resume"),
            TextFont {
                font_size: 36.0,
                ..default()
            },
            TextColor(Color::srgb(0.9, 0.92, 0.95)),
            TextLayout::new_with_justify(Justify::Center),
        )],
    ));
}

fn unpause_cursor(mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    if let Ok(mut cursor) = cursor.single_mut() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}
