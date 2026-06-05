use bevy::prelude::*;

#[derive(Component)]
pub struct OrbitCamera {
    pub target: Entity,
    /// Immediate bearing — used by player movement input.
    pub yaw: f32,
    pub pitch: f32,
    /// Smoothed bearing — used for camera positioning (lags on fast sprint turns).
    pub smoothed_yaw: f32,
    pub prev_yaw: f32,
    /// User-selected arm length (V cycles presets).
    pub distance: f32,
    /// Smoothed arm length after wall collision.
    pub effective_distance: f32,
    /// Stand / crouch pivot heights above player feet.
    pub pivot_height_stand: f32,
    pub pivot_height_crouch: f32,
    /// Smoothed pivot height (follows crouch blend).
    pub current_pivot_height: f32,
    /// Over-the-shoulder horizontal offset in camera-yaw space.
    pub shoulder_offset: f32,
    /// 1.0 = right shoulder, -1.0 = left.
    pub shoulder_side: f32,
    /// Updated each frame for debug gizmos.
    pub last_pivot: Vec3,
    /// Sticky sprint FOV — held through sprint jumps until grounded and slow.
    pub fov_boost: bool,
}

/// Brief positional shake applied after landing.
#[derive(Component, Default)]
pub struct CameraShake {
    pub timer: f32,
    pub duration: f32,
    pub intensity: f32,
}

impl OrbitCamera {
    pub fn new(target: Entity) -> Self {
        Self {
            target,
            yaw: 0.0,
            pitch: 0.5,
            smoothed_yaw: 0.0,
            prev_yaw: 0.0,
            distance: 5.0,
            effective_distance: 5.0,
            pivot_height_stand: 1.4,
            pivot_height_crouch: 0.85,
            current_pivot_height: 1.4,
            shoulder_offset: 0.45,
            shoulder_side: 1.0,
            last_pivot: Vec3::ZERO,
            fov_boost: false,
        }
    }
}
