use std::collections::HashSet;

use bevy::prelude::*;

use super::AppState;

/// Anything that must finish before play starts registers here by name and
/// clears itself when done. The app leaves `Loading` once nothing is pending.
#[derive(Resource, Default)]
pub struct LoadingGate {
    pending: HashSet<&'static str>,
}

impl LoadingGate {
    pub fn begin(&mut self, task: &'static str) {
        self.pending.insert(task);
    }

    pub fn finish(&mut self, task: &'static str) {
        self.pending.remove(task);
    }

    pub fn is_clear(&self) -> bool {
        self.pending.is_empty()
    }
}

pub(super) fn advance_when_loaded(gate: Res<LoadingGate>, mut next: ResMut<NextState<AppState>>) {
    if gate.is_clear() {
        next.set(AppState::Playing);
    }
}
