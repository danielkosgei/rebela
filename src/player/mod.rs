pub mod anim_blend;
pub mod components;
pub mod fixed_loop;
pub mod input;
pub mod systems;

use bevy::prelude::*;

use crate::state::AppState;
use fixed_loop::{clear_fixed_timestep_flag, set_fixed_timestep_flag};
use anim_blend::{sync_locomotion_anim_weights, update_blended_animation_speed};
use input::collect_player_input;
use systems::*;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(60.0))
            .init_resource::<input::PlayerInput>()
            .init_resource::<fixed_loop::DidFixedTimestepRunThisFrame>()
            .add_systems(PreUpdate, clear_fixed_timestep_flag)
            .add_systems(FixedPreUpdate, set_fixed_timestep_flag)
            .add_systems(
                RunFixedMainLoop,
                collect_player_input
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                (detect_ground, move_player.after(detect_ground))
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                Update,
                (
                    sync_locomotion_anim_weights,
                    update_player_animation.after(sync_locomotion_anim_weights),
                    update_blended_animation_speed.after(update_player_animation),
                )
                    .run_if(in_state(AppState::Playing)),
            );
    }
}
