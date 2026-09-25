//! The playable world. For now a greybox test level built from primitives,
//! with the shapes a character controller has to handle: flat ground, walls,
//! a walkable ramp, a too-steep ramp, steps and ledges to jump on.

mod presentation;
mod props;

use props::Sign;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::data::Registry;
use crate::enemies::{ENEMY_HALF_HEIGHT, EnemyDef, EnemyId, enemy};
use crate::game::AppState;
use crate::interaction::Interactable;
use crate::inventory::{Chest, Inventory, ItemStack, pickup};
use crate::items::{ItemDef, ItemId};
use crate::save::SaveId;
use crate::story::Talker;
use crate::story::dialogue::DialogueId;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            PhysicsPlugins::default(),
            props::PropsPlugin,
            presentation::plugin,
        ))
            .insert_resource(ClearColor(Color::srgb(0.55, 0.66, 0.78)))
            .add_systems(OnExit(AppState::Loading), spawn_test_level);
    }
}

/// Everything belonging to the current level, so it can be unloaded as a unit.
#[derive(Component)]
pub struct LevelRoot;

fn spawn_test_level(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    items: Res<Registry<ItemDef>>,
    enemies: Res<Registry<EnemyDef>>,
) {
    let ground_mat = materials.add(Color::srgb(0.32, 0.34, 0.36));
    let block_mat = materials.add(Color::srgb(0.55, 0.55, 0.6));
    let ramp_mat = materials.add(Color::srgb(0.35, 0.55, 0.8));
    let steep_mat = materials.add(Color::srgb(0.8, 0.4, 0.3));

    let mut solid = |commands: &mut Commands,
                     name: &str,
                     size: Vec3,
                     transform: Transform,
                     material: &Handle<StandardMaterial>| {
        let shape = Cuboid::from_size(size);
        commands.spawn((
            Name::new(name.to_string()),
            LevelRoot,
            Mesh3d(meshes.add(shape)),
            MeshMaterial3d(material.clone()),
            RigidBody::Static,
            Collider::from(shape),
            transform,
        ));
    };

    solid(
        &mut commands,
        "Ground",
        Vec3::new(80.0, 1.0, 80.0),
        Transform::from_xyz(0.0, -0.5, 0.0),
        &ground_mat,
    );

    // Boundary walls.
    for (name, pos, size) in [
        ("Wall N", Vec3::new(0.0, 2.0, -40.0), Vec3::new(80.0, 4.0, 1.0)),
        ("Wall S", Vec3::new(0.0, 2.0, 40.0), Vec3::new(80.0, 4.0, 1.0)),
        ("Wall W", Vec3::new(-40.0, 2.0, 0.0), Vec3::new(1.0, 4.0, 80.0)),
        ("Wall E", Vec3::new(40.0, 2.0, 0.0), Vec3::new(1.0, 4.0, 80.0)),
    ] {
        solid(&mut commands, name, size, Transform::from_translation(pos), &block_mat);
    }

    // Blocks of increasing height to jump onto.
    for (i, height) in [0.5_f32, 1.0, 1.5, 2.5].into_iter().enumerate() {
        solid(
            &mut commands,
            &format!("Block {height}m"),
            Vec3::new(3.0, height, 3.0),
            Transform::from_xyz(-12.0 + i as f32 * 5.0, height / 2.0, -12.0),
            &block_mat,
        );
    }

    // Stairs: 0.25 m risers need a jump for now (no step-up yet).
    for i in 0..6 {
        let height = 0.25 * (i + 1) as f32;
        solid(
            &mut commands,
            &format!("Stair {i}"),
            Vec3::new(2.0, height, 1.0),
            Transform::from_xyz(12.0, height / 2.0, -6.0 - i as f32),
            &block_mat,
        );
    }

    // A walkable 20° ramp and an unwalkable 55° ramp.
    for (name, angle, x, material) in [
        ("Ramp 20deg", 20.0_f32, -6.0, &ramp_mat),
        ("Ramp 55deg", 55.0, 4.0, &steep_mat),
    ] {
        let length = 8.0;
        let angle = angle.to_radians();
        // Centre height so the top surface meets the ground at the low end.
        let rise = length * angle.sin() / 2.0 - 0.2 / angle.cos();
        solid(
            &mut commands,
            name,
            Vec3::new(3.0, 0.4, length),
            Transform::from_xyz(x, rise, 8.0).with_rotation(Quat::from_rotation_x(angle)),
            material,
        );
    }

    // A wall with a doorway, and a door in it (its open state is saved).
    for x in [-5.5, 5.5] {
        solid(
            &mut commands,
            "Doorway wall",
            Vec3::new(9.0, 3.0, 0.4),
            Transform::from_xyz(x, 1.5, 18.0),
            &block_mat,
        );
    }
    solid(
        &mut commands,
        "Lintel",
        Vec3::new(2.0, 0.6, 0.4),
        Transform::from_xyz(0.0, 2.7, 18.0),
        &block_mat,
    );
    // Post for the sign below.
    solid(
        &mut commands,
        "Sign post",
        Vec3::new(0.1, 1.2, 0.1),
        Transform::from_xyz(3.0, 0.6, -3.0),
        &block_mat,
    );

    let door_size = Vec2::new(2.0, 2.4);
    commands.spawn(props::door(
        "test_level/door",
        Transform::from_xyz(-1.0, 0.0, 18.0),
        door_size,
        meshes.add(Cuboid::new(door_size.x, door_size.y, 0.1)),
        materials.add(Color::srgb(0.45, 0.3, 0.2)),
    ));

    // A sign near the spawn point.
    let board = Cuboid::new(1.0, 0.6, 0.08);
    commands.spawn((
        Name::new("Sign"),
        LevelRoot,
        Sign {
            text: "Rebela test grounds. There is a door behind you, to the south.".into(),
        },
        Interactable::new("Read"),
        Mesh3d(meshes.add(board)),
        MeshMaterial3d(materials.add(Color::srgb(0.75, 0.6, 0.4))),
        RigidBody::Static,
        Collider::from(board),
        Transform::from_xyz(3.0, 1.4, -3.0),
    ));

    // Items to pick up (their model is added by `presentation`), and a chest.
    for (id, item, count, pos) in [
        ("test_level/pickup_sword", "iron_sword", 1, Vec3::new(-3.0, 0.2, -4.0)),
        ("test_level/pickup_boots", "swift_boots", 1, Vec3::new(-5.0, 0.2, -2.0)),
        ("test_level/pickup_potions", "potion_small", 3, Vec3::new(1.5, 0.2, -5.0)),
    ] {
        let item = ItemId::new(item);
        let name = items.get(&item).map_or(item.0.clone(), |d| d.name.clone());
        commands.spawn((
            pickup(SaveId::new(id), &name, item, count),
            LevelRoot,
            Transform::from_translation(pos),
        ));
    }
    let chest = Cuboid::new(1.2, 0.8, 0.8);
    commands.spawn((
        Name::new("Chest"),
        LevelRoot,
        SaveId::new("test_level/chest"),
        Chest,
        Inventory::with_items(
            8,
            [
                ItemStack { item: ItemId::new("iron_helm"), count: 1 },
                ItemStack { item: ItemId::new("wolf_pelt"), count: 4 },
                ItemStack { item: ItemId::new("potion_small"), count: 2 },
            ],
        ),
        Interactable::new("Search"),
        Mesh3d(meshes.add(chest)),
        MeshMaterial3d(materials.add(Color::srgb(0.5, 0.33, 0.18))),
        RigidBody::Static,
        Collider::from(chest),
        Transform::from_xyz(6.0, 0.4, 2.0),
    ));

    // Someone to talk to, near the spawn point.
    let npc = Capsule3d::new(0.35, 1.1);
    commands.spawn((
        Name::new("Old Hunter"),
        LevelRoot,
        Talker {
            dialogue: DialogueId::new("hunter"),
        },
        Interactable::new("Talk to"),
        Mesh3d(meshes.add(npc)),
        MeshMaterial3d(materials.add(Color::srgb(0.3, 0.45, 0.75))),
        RigidBody::Static,
        Collider::capsule(0.35, 1.1),
        Transform::from_xyz(-3.5, 0.9, 2.5).looking_at(Vec3::new(0.0, 0.9, 0.0), Vec3::Y),
    ));

    // Wolves, away from the spawn point. Each has its own material so it can
    // glow while winding up a bite.
    let wolf = enemies
        .get(&EnemyId::new("wolf"))
        .expect("enemies.ron defines \"wolf\"");
    let wolf_mesh = meshes.add(Capsule3d::new(0.4, 0.7));
    for (id, x, z) in [("test_level/wolf_1", -15.0, 12.0), ("test_level/wolf_2", 16.0, 14.0)] {
        commands.spawn((
            enemy(wolf, id, Vec3::new(x, ENEMY_HALF_HEIGHT + 0.1, z)),
            LevelRoot,
            Mesh3d(wolf_mesh.clone()),
            MeshMaterial3d(materials.add(Color::srgb(0.45, 0.4, 0.38))),
        ));
    }

    commands.spawn((
        Name::new("Sun"),
        LevelRoot,
        DirectionalLight {
            illuminance: 8000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::default().looking_at(Vec3::new(-0.6, -1.0, -0.4), Vec3::Y),
    ));
}
