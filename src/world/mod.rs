use avian3d::prelude::*;
use bevy::prelude::*;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_world);
    }
}

fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    // Directional light
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.88),
            illuminance: 24_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.75, 0.35, 0.0)),
    ));

    // Ambient light — component on its own entity in Bevy 0.18
    commands.spawn(AmbientLight {
        color: Color::srgb(0.82, 0.88, 0.98),
        brightness: 280.0,
        ..default()
    });

    // Materials
    let floor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.25, 0.28),
        perceptual_roughness: 0.9,
        ..default()
    });
    let wall_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.35, 0.35, 0.4),
        perceptual_roughness: 0.8,
        ..default()
    });
    let pillar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.42, 0.38),
        perceptual_roughness: 0.7,
        ..default()
    });
    let platform_mats: Vec<Handle<StandardMaterial>> = [
        Color::srgb(0.2, 0.5, 0.8),
        Color::srgb(0.8, 0.4, 0.2),
        Color::srgb(0.3, 0.7, 0.4),
        Color::srgb(0.7, 0.3, 0.6),
    ]
    .iter()
    .map(|c| materials.add(StandardMaterial { base_color: *c, perceptual_roughness: 0.6, ..default() }))
    .collect();

    let mut box_mesh = |w: f32, h: f32, d: f32| meshes.add(Cuboid::new(w, h, d));

    // Floor
    commands.spawn((
        Mesh3d(box_mesh(60.0, 0.4, 60.0)),
        MeshMaterial3d(floor_mat.clone()),
        Transform::from_xyz(0.0, -0.2, 0.0),
        RigidBody::Static,
        Collider::cuboid(60.0, 0.4, 60.0),
    ));

    // Perimeter walls
    for (x, y, z, w, h, d) in [
        ( 0.0_f32, 2.0_f32, -30.0_f32, 60.0_f32, 4.0_f32, 0.5_f32),
        ( 0.0,     2.0,      30.0,      60.0,     4.0,     0.5),
        (-30.0,    2.0,       0.0,       0.5,     4.0,    60.0),
        ( 30.0,    2.0,       0.0,       0.5,     4.0,    60.0),
    ] {
        commands.spawn((
            Mesh3d(box_mesh(w, h, d)),
            MeshMaterial3d(wall_mat.clone()),
            Transform::from_xyz(x, y, z),
            RigidBody::Static,
            Collider::cuboid(w, h, d),
        ));
    }

    // Pillars
    for (x, z) in [
        (-12.0_f32, -12.0_f32), (12.0, -12.0),
        (-12.0,      12.0),     (12.0,  12.0),
        (  0.0,     -20.0),     ( 0.0,  20.0),
        (-20.0,       0.0),     (20.0,   0.0),
    ] {
        let h = 6.0_f32;
        commands.spawn((
            Mesh3d(box_mesh(1.2, h, 1.2)),
            MeshMaterial3d(pillar_mat.clone()),
            Transform::from_xyz(x, h / 2.0, z),
            RigidBody::Static,
            Collider::cuboid(1.2, h, 1.2),
        ));
    }

    // Raised platforms
    let platforms: &[(f32, f32, f32, f32, f32, &str)] = &[
        ( -8.0,  0.0, 4.0, 4.0, 1.0, "1m"),
        (  8.0,  0.0, 4.0, 4.0, 2.0, "2m"),
        (  0.0,  8.0, 4.0, 4.0, 3.0, "3m"),
        (  0.0, -8.0, 6.0, 3.0, 1.5, "1.5m"),
        (-16.0,  0.0, 3.0, 3.0, 4.0, "4m"),
        ( 16.0,  0.0, 3.0, 3.0, 2.5, "2.5m"),
        (  0.0, 16.0, 5.0, 2.0, 0.5, "0.5m"),
        ( -8.0, 16.0, 3.0, 3.0, 3.5, "3.5m"),
    ];
    for (i, &(x, z, w, d, h, label)) in platforms.iter().enumerate() {
        let mat = platform_mats[i % platform_mats.len()].clone();
        commands.spawn((
            Mesh3d(box_mesh(w, h, d)),
            MeshMaterial3d(mat),
            Transform::from_xyz(x, h / 2.0, z),
            RigidBody::Static,
            Collider::cuboid(w, h, d),
        ));
        // Height label floating above the platform
        commands.spawn((
            Text2d(label.to_string()),
            TextFont {
                font: asset_server.load("fonts/FiraSans-Bold.ttf"),
                font_size: 28.0,
                ..default()
            },
            TextColor(Color::WHITE),
            Transform::from_xyz(x, h + 0.8, z).with_scale(Vec3::splat(0.02)),
        ));
    }

    // Shallow ramp (~15°) near spawn for slope walk/sprint testing
    let ramp_len = 8.0_f32;
    let ramp_h = 2.14_f32;
    let ramp_angle = (ramp_h / ramp_len).atan();
    commands.spawn((
        Mesh3d(box_mesh(ramp_len, 0.4, 3.0)),
        MeshMaterial3d(platform_mats[0].clone()),
        Transform::from_xyz(6.0, ramp_h / 2.0, -6.0)
            .with_rotation(Quat::from_rotation_x(-ramp_angle)),
        RigidBody::Static,
        Collider::cuboid(ramp_len, 0.4, 3.0),
    ));

    // Low tunnel for crouch-under and ceiling-block testing
    let tunnel_x = -8.0_f32;
    let tunnel_z = 4.0_f32;
    let tunnel_w = 4.0_f32;
    let tunnel_d = 4.0_f32;
    let tunnel_h = 1.2_f32;
    let wall_t = 0.3_f32;
    for (x, y, z, w, h, d) in [
        (tunnel_x, tunnel_h / 2.0, tunnel_z - tunnel_d / 2.0 - wall_t / 2.0, tunnel_w, tunnel_h, wall_t),
        (tunnel_x, tunnel_h / 2.0, tunnel_z + tunnel_d / 2.0 + wall_t / 2.0, tunnel_w, tunnel_h, wall_t),
        (tunnel_x - tunnel_w / 2.0 - wall_t / 2.0, tunnel_h / 2.0, tunnel_z, wall_t, tunnel_h, tunnel_d + wall_t * 2.0),
        (tunnel_x + tunnel_w / 2.0 + wall_t / 2.0, tunnel_h / 2.0, tunnel_z, wall_t, tunnel_h, tunnel_d + wall_t * 2.0),
        (tunnel_x, tunnel_h + wall_t / 2.0, tunnel_z, tunnel_w + wall_t * 2.0, wall_t, tunnel_d + wall_t * 2.0),
    ] {
        commands.spawn((
            Mesh3d(box_mesh(w, h, d)),
            MeshMaterial3d(wall_mat.clone()),
            Transform::from_xyz(x, y, z),
            RigidBody::Static,
            Collider::cuboid(w, h, d),
        ));
    }

    // Staircase steps
    for i in 0..6_i32 {
        let step_h = 0.3 * (i as f32 + 1.0);
        commands.spawn((
            Mesh3d(box_mesh(1.8, step_h, 3.0)),
            MeshMaterial3d(wall_mat.clone()),
            Transform::from_xyz(-22.0 + i as f32 * 2.0, step_h / 2.0, -22.0),
            RigidBody::Static,
            Collider::cuboid(1.8, step_h, 3.0),
        ));
    }

    // Decorative floor grid lines
    let line_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.06),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for i in -5_i32..=5 {
        let offset = i as f32 * 5.0;
        commands.spawn((
            Mesh3d(box_mesh(60.0, 0.01, 0.05)),
            MeshMaterial3d(line_mat.clone()),
            Transform::from_xyz(0.0, 0.01, offset),
        ));
        commands.spawn((
            Mesh3d(box_mesh(0.05, 0.01, 60.0)),
            MeshMaterial3d(line_mat.clone()),
            Transform::from_xyz(offset, 0.01, 0.0),
        ));
    }
}