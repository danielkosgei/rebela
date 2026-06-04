use bevy::{
    input::mouse::MouseMotion, prelude::*, window::{CursorGrabMode, CursorOptions, PrimaryWindow}
};

#[derive(Component)]
pub struct Speed(f32);

#[derive(Component)]
pub struct Player;

#[derive(Component)]
pub struct OrbitCamera {
    pub target: Entity,
    pub distance: f32,
    pub yaw: f32, // horizontal rotation
    pub pitch: f32, // vertical rotation
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    
    // Plane
    commands.spawn((
        Mesh3d(meshes.add(Circle::new(4.0))),
        MeshMaterial3d(materials.add(Color::WHITE)),
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
    ));
    
    // Player
    let player = commands.spawn((
        Player,
        Speed(5.0),
        SceneRoot(asset_server.load("model.glb#Scene0")),
        Transform::from_xyz(0.0, 0.5, 0.0),
    )).id();
    
 // Camera
    commands.spawn((
        Camera3d::default(),
        Transform::default(),
        OrbitCamera {
            target: player,
            distance: 5.0,
            yaw: 0.0,
            pitch: 0.5,
        },
    ));

    // Light
    commands.spawn((
        PointLight {
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, 8.0, 4.0)
    ));
}

pub fn move_player(
    keys: Res<ButtonInput<KeyCode>>,
        mut player_query: Query<(&mut Transform, &Speed), With<Player>>,
        camera_query: Query<&OrbitCamera>,
        time: Res<Time>,
) {
    let Ok((mut transform, speed)) = player_query.single_mut() else { return; };
    let Ok(orbit) = camera_query.single() else { return; };
    
    let mut input = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) { input.z -= 1.0; }
    if keys.pressed(KeyCode::KeyS) { input.z += 1.0; }
    if keys.pressed(KeyCode::KeyA) { input.x -= 1.0; }
    if keys.pressed(KeyCode::KeyD) { input.x += 1.0; }

    if input == Vec3::ZERO { return; }

    input = input.normalize();

    // Rotate input by camera yaw so forward = where camera looks
    let yaw_rot = Quat::from_rotation_y(orbit.yaw);
    let direction = yaw_rot * input;

    // Move the player
    transform.translation += direction * speed.0 * time.delta_secs();

    // Smoothly rotate the model to face movement direction
    let target_yaw = (-direction.z).atan2(direction.x) - std::f32::consts::FRAC_PI_2;
    let target_rotation = Quat::from_rotation_y(target_yaw);
    transform.rotation = transform.rotation.slerp(target_rotation, 10.0 * time.delta_secs());
}

pub fn orbit_camera(
    mut mouse_motion: MessageReader<MouseMotion>,
    mut camera_query: Query<(&mut Transform, &mut OrbitCamera)>,
    player_query: Query<&Transform, (With<Player>, Without<OrbitCamera>)>,
) {
    let Ok((mut cam_transform, mut orbit)) = camera_query.single_mut() else { return; };
    let Ok(player_transform) = player_query.single() else { return; };

    for event in mouse_motion.read() {
        orbit.yaw   -= event.delta.x * 0.005;
        orbit.pitch -= event.delta.y * 0.005;
        orbit.pitch  = orbit.pitch.clamp(-0.9, 1.2);
    }

    let offset = Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0)
        * Vec3::new(0.0, 0.0, orbit.distance);

    let target_pos = player_transform.translation;
    cam_transform.translation = target_pos + offset;
    cam_transform.look_at(target_pos + Vec3::Y * 0.5, Vec3::Y);
}

pub fn grab_mouse(
    mut cursor_options: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    let Ok(mut cursor) = cursor_options.single_mut() else { return; };

    if mouse.just_pressed(MouseButton::Right) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}