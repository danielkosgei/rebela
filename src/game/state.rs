use bevy::prelude::*;

/// Top-level game state. Game time (`Time<Virtual>`) runs only while
/// `Playing`; every menu state pauses it.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    /// Waiting on the [`LoadingGate`](super::LoadingGate) (data, assets).
    #[default]
    Loading,
    Playing,
    /// The pause menu.
    Paused,
    /// The inventory screen.
    Inventory,
    /// Talking to someone.
    Dialogue,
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
