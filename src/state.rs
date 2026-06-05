use bevy::prelude::*;

/// Global game flow — loading gate, active play, pause overlay.
#[derive(Clone, Copy, Default, Eq, PartialEq, Debug, Hash, States)]
pub enum AppState {
    #[default]
    Loading,
    Playing,
    Paused,
}
