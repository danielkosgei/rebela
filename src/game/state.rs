use bevy::prelude::*;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    /// Waiting on the [`LoadingGate`](super::LoadingGate) (data, assets).
    #[default]
    Loading,
    Playing,
    Paused,
}

pub(super) fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    match state.get() {
        AppState::Playing => next.set(AppState::Paused),
        AppState::Paused => next.set(AppState::Playing),
        AppState::Loading => {}
    }
}

pub(super) fn on_enter_playing() {
    info!("entered Playing");
}

pub(super) fn pause_time(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

pub(super) fn resume_time(mut time: ResMut<Time<Virtual>>) {
    time.unpause();
}
