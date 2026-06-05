use bevy::prelude::*;

#[derive(Component)]
pub struct OrbitCamera {
    pub target: Entity,
    pub distance: f32,
    pub yaw: f32, // horizontal rotation
    pub pitch: f32, // vertical rotation
}