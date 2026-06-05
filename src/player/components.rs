use bevy::prelude::*;

#[derive(Component)]
pub struct Player;

/// Visual mesh child of the player capsule.
#[derive(Component)]
pub struct PlayerMesh;

#[derive(Component)]
pub struct PlayerVisual {
    pub mesh: Entity,
}

#[derive(Component, Default)]
pub struct GroundedState {
    pub is_grounded: bool,
    pub ground_normal: Vec3,
    /// Radians from flat (0 = level ground).
    pub slope_angle: f32,
}

/// Updated each frame by move_player; detect_ground reads the previous frame's value.
#[derive(Component, Default)]
pub struct CrouchState {
    pub is_crouching: bool,
    /// Whether the physics collider is currently the crouch size.
    pub collider_is_crouch: bool,
}

/// 0.0 = standing, 1.0 = fully crouched — drives mesh offset and capsule center lerp.
#[derive(Component, Default)]
pub struct CrouchBlend {
    pub t: f32,
}

/// Last wish direction from `move_player` (for debug gizmos).
#[derive(Component, Default)]
pub struct LocomotionDebug {
    pub wish_dir: Vec3,
}

/// Per-frame locomotion clip weights (idle/walk/sprint/crouch blend).
#[derive(Component, Default, Clone, Copy)]
pub struct LocomotionAnimBlend {
    pub idle: f32,
    pub walk: f32,
    /// 0–1 run intensity when sprinting; drives jog playback, not a separate clip weight.
    pub sprint: f32,
    pub crouch_idle: f32,
    pub crouch_walk: f32,
    /// Fades to 0 during jump/roll/land oneshots.
    pub layer: f32,
}

/// Sprint momentum bleed and hysteresis state.
#[derive(Component, Default)]
pub struct SprintState {
    pub was_sprinting: bool,
    pub bleed_timer: f32,
    pub stop_timer: f32,
}

/// Slope-aware ground detection settings.
#[derive(Component)]
pub struct GroundDetection {
    pub max_angle: f32,
}

impl Default for GroundDetection {
    fn default() -> Self {
        Self {
            max_angle: std::f32::consts::FRAC_PI_6,
        }
    }
}

#[derive(Component)]
pub struct PlayerAnimState {
    pub current: PlayerAnim,
}

impl Default for PlayerAnimState {
    fn default() -> Self {
        Self {
            current: PlayerAnim::Locomotion,
        }
    }
}

#[derive(Component, Default)]
pub struct PlayerAnimTimers {
    pub oneshot_timer: f32,
    pub roll_cooldown: f32,
    /// Locked at roll start so direction stays consistent if input is released.
    pub roll_direction: Vec3,
    /// Capsule burst — ends before the roll clip tail to avoid post-roll slide.
    pub roll_move_timer: f32,
    /// Short post-land input gate; separate from cosmetic land anim timer.
    pub land_recovery_timer: f32,
    /// Peak fall speed when the current land oneshot started (clip speed scaling).
    pub land_fall_speed: f32,
    /// Bumped whenever a new oneshot starts so repeat rolls replay their clip.
    pub oneshot_stamp: u32,
}

#[derive(Component, Default)]
pub struct JumpState {
    pub coyote_timer: f32,
    pub jump_buffer: f32,
    /// True from the frame a jump is executed until a grounded landing completes.
    pub active: bool,
    /// True once the player has left the ground (jump or ledge fall); gates landing anim.
    pub airborne: bool,
    /// Seconds spent airborne this stint (for fall-loop threshold).
    pub airborne_time: f32,
    /// Peak downward speed this airborne stint (for hard landing → roll).
    pub max_fall_speed: f32,
    /// Set on landing for camera shake; consumed by camera systems.
    pub last_land_impact: f32,
    /// Set when a roll burst starts; consumed by camera shake.
    pub shake_roll: bool,
}

/// Tracks the last clip driven by update_player_animation to avoid redundant restarts.
#[derive(Component, Default)]
pub struct LastPlayedAnim {
    pub anim: Option<PlayerAnim>,
    pub stamp: u32,
}

#[derive(PartialEq, Clone, Debug)]
pub enum PlayerAnim {
    /// Ground locomotion driven by speed-weighted clip blending.
    Locomotion,
    JumpStart,
    JumpLoop,
    JumpLand,
    Roll,
}
