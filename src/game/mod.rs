//! App-level plumbing: top-level state, system ordering and the loading gate.

mod loading;
mod state;

pub use loading::LoadingGate;
pub use state::AppState;

use bevy::prelude::*;

/// Coarse ordering for gameplay systems in `Update`. Feature plugins put their
/// systems in one of these sets instead of ordering against each other.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameSet {
    /// Read devices and turn them into intent.
    Input,
    /// Mutate game state: movement, combat, stats.
    Simulation,
    /// Derive visuals and UI from game state.
    Presentation,
}

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .init_resource::<LoadingGate>()
            .configure_sets(
                Update,
                (GameSet::Input, GameSet::Simulation, GameSet::Presentation)
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                Update,
                (
                    loading::advance_when_loaded.run_if(in_state(AppState::Loading)),
                    state::toggle_pause,
                ),
            )
            .add_systems(OnEnter(AppState::Playing), state::on_enter_playing)
            .add_systems(OnEnter(AppState::Paused), state::pause_time)
            .add_systems(OnExit(AppState::Paused), state::resume_time);
    }
}
