use bevy::prelude::*;

#[derive(Component)]
pub struct Player;

#[derive(Component)]
pub struct Speed {
    pub walk: f32,
    pub sprint: f32,
    pub crouch: f32,
}

#[derive(Component, Default)]
pub struct GroundedState {
    pub is_grounded: bool,
}

#[derive(Component)]
pub struct PlayerState {
    pub current: PlayerAnim,
    pub is_crouching: bool,
    pub is_sprinting: bool,
    /// Counts down for one-shot animations
    pub oneshot_timer: f32,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            current: PlayerAnim::Idle,
            is_crouching: false,
            is_sprinting: false,
            oneshot_timer: 0.0,
        }
    }
}

#[derive(PartialEq, Clone, Debug)]
pub enum PlayerAnim {
    Idle,
    Walk,
    Sprint,
    CrouchIdle,
    CrouchWalk,
    JumpStart,
    JumpLoop,
    JumpLand,
    Roll,
}

impl PlayerAnim {
    pub fn oneshot_duration(&self) -> Option<f32> {
        match self {
            PlayerAnim::JumpStart => Some(0.35),
            PlayerAnim::JumpLand  => Some(0.5),
            PlayerAnim::Roll      => Some(0.75),
            _ => None,
        }
    }
}