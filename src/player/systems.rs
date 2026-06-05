use avian3d::prelude::*;
use bevy::prelude::*;

use crate::animation::PlayerAnimations;
use crate::camera::components::OrbitCamera;
use crate::player::components::{GroundedState, Player, PlayerAnim, PlayerState, Speed};

const MESH_Y_OFFSET: f32    = -0.55;
const GRAVITY: f32          = -20.0;
const JUMP_VELOCITY: f32    = 8.0;
const WALK_SPEED: f32       = 4.5;
const SPRINT_SPEED: f32     = 9.0;
const CROUCH_SPEED: f32     = 2.0;
const GROUND_ACCEL: f32     = 40.0;
const AIR_ACCEL: f32        = 8.0;
const GROUND_DECEL: f32     = 30.0;

pub fn spawn_player(mut commands: Commands, asset_server: Res<AssetServer>) {
    let player = commands.spawn((
        Player,
        Speed { walk: WALK_SPEED, sprint: SPRINT_SPEED, crouch: CROUCH_SPEED },
        PlayerState::default(),
        GroundedState::default(),
        RigidBody::Kinematic,
        Collider::capsule(0.3, 0.5),
        CustomPositionIntegration,
        LinearVelocity::default(),
        Transform::from_xyz(0.0, 3.0, 0.0),
        Visibility::Visible,
    )).id();

    let mesh = commands.spawn((
        SceneRoot(asset_server.load("model.glb#Scene0")),
        Transform::from_xyz(0.0, MESH_Y_OFFSET, 0.0),
    )).id();

    commands.entity(player).add_child(mesh);
}

pub fn detect_ground(
    mut query: Query<(Entity, &Transform, &mut GroundedState), With<Player>>,
    spatial_query: SpatialQuery,
) {
    for (entity, transform, mut grounded) in &mut query {
        let hit = spatial_query.cast_ray(
            transform.translation,
            Dir3::NEG_Y,
            0.92,
            true,
            &SpatialQueryFilter::default().with_excluded_entities([entity]),
        );
        grounded.is_grounded = hit.is_some();
    }
}

pub fn move_player(
    keys: Res<ButtonInput<KeyCode>>,
    mut query: Query<
        (Entity, &Transform, &Speed, &mut PlayerState, &GroundedState, &mut LinearVelocity, &Collider),
        With<Player>,
    >,
    camera_query: Query<&OrbitCamera>,
    time: Res<Time>,
    move_and_slide: MoveAndSlide,
    mut commands: Commands,
) {
    let Ok((entity, transform, speed, mut state, grounded, mut velocity, collider)) =
        query.single_mut()
    else { return; };
    let Ok(orbit) = camera_query.single() else { return; };
    let dt = time.delta_secs();

    let is_crouching = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let is_sprinting  = keys.pressed(KeyCode::ShiftLeft) && !is_crouching;
    let jump_pressed  = keys.just_pressed(KeyCode::Space);
    let roll_pressed  = keys.just_pressed(KeyCode::KeyQ);

    let mut input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) { input.y += 1.0; }
    if keys.pressed(KeyCode::KeyS) { input.y -= 1.0; }
    if keys.pressed(KeyCode::KeyA) { input.x -= 1.0; }
    if keys.pressed(KeyCode::KeyD) { input.x += 1.0; }
    let has_input = input != Vec2::ZERO;

    let yaw_rot = Quat::from_rotation_y(orbit.yaw);
    let wish_dir = if has_input {
        let n = input.normalize();
        yaw_rot * Vec3::new(n.x, 0.0, -n.y)
    } else {
        Vec3::ZERO
    };

    let target_speed = if is_crouching { speed.crouch }
                       else if is_sprinting { speed.sprint }
                       else { speed.walk };

    // Horizontal movement
    if has_input {
        let accel = if grounded.is_grounded { GROUND_ACCEL } else { AIR_ACCEL };
        let tv = wish_dir * target_speed;
        velocity.x += (tv.x - velocity.x) * (accel * dt).min(1.0);
        velocity.z += (tv.z - velocity.z) * (accel * dt).min(1.0);
    } else if grounded.is_grounded {
        let decel = (GROUND_DECEL * dt).min(1.0);
        velocity.x *= 1.0 - decel;
        velocity.z *= 1.0 - decel;
        if Vec2::new(velocity.x, velocity.z).length() < 0.01 {
            velocity.x = 0.0;
            velocity.z = 0.0;
        }
    }

    // Vertical
    if grounded.is_grounded {
        if jump_pressed {
            velocity.y = JUMP_VELOCITY;
        } else if velocity.y < 0.0 {
            velocity.y = -2.0;
        }
    } else {
        velocity.y = (velocity.y + GRAVITY * dt).max(-30.0);
    }

    // MoveAndSlide
    let result = move_and_slide.move_and_slide(
        collider,
        transform.translation,
        transform.rotation,
        velocity.0,
        time.delta(),
        &MoveAndSlideConfig::default(),
        &SpatialQueryFilter::default().with_excluded_entities([entity]),
        |_| MoveAndSlideHitResponse::Accept,
    );
    commands.entity(entity).insert(Transform {
        translation: result.position,
        ..transform.clone()
    });
    velocity.x = result.projected_velocity.x;
    velocity.y = result.projected_velocity.y;
    velocity.z = result.projected_velocity.z;

    // Tick one-shot timer
    if state.oneshot_timer > 0.0 {
        state.oneshot_timer = (state.oneshot_timer - dt).max(0.0);
    }

    // Compute desired animation — completely separate from physics flags above
    let in_oneshot = state.oneshot_timer > 0.0;

    let desired = if in_oneshot {
        // Lock until timer expires
        state.current.clone()

    } else if !grounded.is_grounded {
        // Airborne
        match &state.current {
            PlayerAnim::JumpStart => PlayerAnim::JumpStart, // let start play out via timer
            _ if velocity.y > 0.5 => PlayerAnim::JumpStart,
            _ => PlayerAnim::JumpLoop,
        }

    } else if matches!(&state.current, PlayerAnim::JumpStart | PlayerAnim::JumpLoop) {
        // Just landed
        PlayerAnim::JumpLand

    } else if jump_pressed {
        PlayerAnim::JumpStart

    } else if roll_pressed {
        PlayerAnim::Roll

    } else if is_crouching && has_input {
        PlayerAnim::CrouchWalk

    } else if is_crouching {
        PlayerAnim::CrouchIdle

    } else if is_sprinting && has_input {
        PlayerAnim::Sprint

    } else if has_input {
        PlayerAnim::Walk

    } else {
        PlayerAnim::Idle
    };

    // Only mutate state when something actually changed to avoid spurious Changed events
    if state.current != desired {
        if let Some(dur) = desired.oneshot_duration() {
            state.oneshot_timer = dur;
        } else {
            state.oneshot_timer = 0.0;
        }
        state.current = desired;
    }
    // NOTE: do NOT write is_crouching/is_sprinting to state every frame —
    // that causes Changed<PlayerState> to fire even when anim didn't change,
    // which confused update_player_animation. Store them only when needed.
}

pub fn rotate_player_model(
    mut query: Query<(&mut Transform, &LinearVelocity), With<Player>>,
    time: Res<Time>,
) {
    let Ok((mut transform, velocity)) = query.single_mut() else { return; };
    let h = Vec3::new(velocity.x, 0.0, velocity.z);
    if h.length_squared() > 0.1 {
        let yaw = (-h.z).atan2(h.x) - std::f32::consts::FRAC_PI_2;
        transform.rotation = transform.rotation.slerp(
            Quat::from_rotation_y(yaw),
            14.0 * time.delta_secs(),
        );
    }
}

/// Only fires when PlayerState.current actually changes — drives the AnimationPlayer.
pub fn update_player_animation(
    player_query: Query<(Entity, &PlayerState), (With<Player>, Changed<PlayerState>)>,
    animations: Option<Res<PlayerAnimations>>,
    children: Query<&Children>,
    mut anim_players: Query<(&mut AnimationPlayer, &AnimationGraphHandle)>,
) {
    let Some(animations) = animations else { return; };
    let Ok((player_entity, state)) = player_query.single() else { return; };

    for child in children.iter_descendants(player_entity) {
        if let Ok((mut player, _)) = anim_players.get_mut(child) {
            match &state.current {
                PlayerAnim::Idle       => { player.play(animations.idle).repeat(); }
                PlayerAnim::Walk       => { player.play(animations.walk).repeat(); }
                PlayerAnim::Sprint     => { player.play(animations.sprint).repeat(); }
                PlayerAnim::CrouchIdle => { player.play(animations.crouch_idle).repeat(); }
                PlayerAnim::CrouchWalk => { player.play(animations.crouch_walk).repeat(); }
                PlayerAnim::JumpStart  => { player.play(animations.jump_start); }
                PlayerAnim::JumpLoop   => { player.play(animations.jump_loop).repeat(); }
                PlayerAnim::JumpLand   => { player.play(animations.jump_land); }
                PlayerAnim::Roll       => { player.play(animations.roll); }
            }
        }
    }
}