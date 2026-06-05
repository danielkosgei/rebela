pub mod components;
pub mod systems;

use avian3d::prelude::TransformEasingSystems;
use bevy::prelude::*;

use crate::state::AppState;
use systems::*;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (grab_mouse, update_sprint_fov).run_if(in_state(AppState::Playing)),
        )
            .add_systems(
                RunFixedMainLoop,
                (
                    rotate_orbit_camera
                        .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                        .run_if(in_state(AppState::Playing)),
                    (
                        smooth_camera_follow,
                        resolve_camera_collision,
                        translate_orbit_camera,
                        apply_camera_shake.after(translate_orbit_camera),
                    )
                        .chain()
                        .after(TransformEasingSystems::Ease)
                        .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop)
                        .run_if(in_state(AppState::Playing)),
                ),
            );
    }
}
