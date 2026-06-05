use bevy::prelude::*;

/// Set each frame in `FixedPreUpdate`; used to gate post-fixed cleanup.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct DidFixedTimestepRunThisFrame(pub bool);

pub fn clear_fixed_timestep_flag(mut flag: ResMut<DidFixedTimestepRunThisFrame>) {
    flag.0 = false;
}

pub fn set_fixed_timestep_flag(mut flag: ResMut<DidFixedTimestepRunThisFrame>) {
    flag.0 = true;
}
