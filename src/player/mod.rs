//! The player character: spawning, input and movement.

mod controller;
mod input;

pub use controller::{CharacterController, CharacterState};
pub use input::MovementIntent;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::combat::combatant;
use crate::game::{AppState, GameSet};
use crate::save::{PersistAppExt, SaveId};
use crate::stats::BaseStats;

const RADIUS: f32 = 0.35;
/// Cylinder length between the hemispheres; total height = 1.8 m.
const LENGTH: f32 = 1.1;
/// Distance from the capsule centre to its bottom.
pub const HALF_HEIGHT: f32 = RADIUS + LENGTH / 2.0;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.persist::<Transform>("transform")
            .add_systems(OnExit(AppState::Loading), spawn_player)
            .add_systems(Update, input::read_movement_input.in_set(GameSet::Input))
            .add_systems(
                FixedUpdate,
                controller::move_characters.run_if(in_state(AppState::Playing)),
            );
    }
}

#[derive(Component)]
pub struct Player;

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Player"),
        Player,
        SaveId::new("player"),
        combatant(BaseStats::default()),
        Mesh3d(meshes.add(Capsule3d::new(RADIUS, LENGTH))),
        MeshMaterial3d(materials.add(Color::srgb(0.95, 0.8, 0.3))),
        Transform::from_xyz(0.0, HALF_HEIGHT + 0.5, 0.0),
        // Kinematic: moved only by the controller's move-and-slide, never by
        // the solver. Interpolation smooths fixed-step motion between frames.
        RigidBody::Kinematic,
        Collider::capsule(RADIUS, LENGTH),
        CustomPositionIntegration,
        TransformInterpolation,
        CharacterController::default(),
        CharacterState::default(),
        MovementIntent::default(),
    ));
}

/// The controller running against real Avian physics, headless.
#[cfg(test)]
mod physics_tests {
    use std::time::Duration;

    use avian3d::prelude::*;
    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::stats::Stats;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::world_serialization::WorldSerializationPlugin,
            PhysicsPlugins::default(),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )))
        .add_systems(FixedUpdate, controller::move_characters);
        app.finish();
        app.cleanup();

        solid(&mut app, Vec3::new(40.0, 1.0, 40.0), Transform::from_xyz(0.0, -0.5, 0.0));
        app
    }

    fn solid(app: &mut App, size: Vec3, transform: Transform) {
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            transform,
        ));
    }

    /// A slab of `angle` degrees rising toward -Z, starting at ground level
    /// at z = 0.
    fn ramp(app: &mut App, angle: f32) {
        let angle = angle.to_radians();
        let length = 10.0;
        let center = Vec3::new(
            0.0,
            length * angle.sin() / 2.0 - 0.2 / angle.cos(),
            -length * angle.cos() / 2.0,
        );
        solid(
            app,
            Vec3::new(4.0, 0.4, length),
            Transform::from_translation(center).with_rotation(Quat::from_rotation_x(angle)),
        );
    }

    fn character(app: &mut App, at: Vec3) -> Entity {
        app.world_mut()
            .spawn((
                Transform::from_translation(at),
                RigidBody::Kinematic,
                Collider::capsule(RADIUS, LENGTH),
                CustomPositionIntegration,
                Stats::default(),
                CharacterController::default(),
                CharacterState::default(),
                MovementIntent::default(),
            ))
            .id()
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            app.update();
        }
    }

    fn pos(app: &App, e: Entity) -> Vec3 {
        app.world().get::<Transform>(e).unwrap().translation
    }

    fn walk(app: &mut App, e: Entity, direction: Vec3) {
        app.world_mut().get_mut::<MovementIntent>(e).unwrap().direction = direction;
    }

    #[test]
    fn falls_and_rests_on_the_ground() {
        let mut app = app();
        let e = character(&mut app, Vec3::new(0.0, 4.0, 0.0));
        run(&mut app, 2.0);

        let y = pos(&app, e).y;
        assert!((y - HALF_HEIGHT).abs() < 0.05, "resting height {y}");
        assert!(app.world().get::<CharacterState>(e).unwrap().grounded);
    }

    #[test]
    fn walls_stop_the_character() {
        let mut app = app();
        solid(&mut app, Vec3::new(10.0, 3.0, 0.5), Transform::from_xyz(0.0, 1.5, -5.0));
        let e = character(&mut app, Vec3::new(0.0, HALF_HEIGHT, 0.0));
        run(&mut app, 0.5);
        walk(&mut app, e, Vec3::NEG_Z);
        run(&mut app, 3.0);

        let z = pos(&app, e).z;
        let wall_face = -5.0 + 0.25;
        assert!(z > wall_face + RADIUS - 0.05, "went through the wall: z = {z}");
        assert!(z < wall_face + RADIUS + 0.2, "stopped short of the wall: z = {z}");
    }

    #[test]
    fn walks_up_a_gentle_slope() {
        let mut app = app();
        ramp(&mut app, 20.0);
        let e = character(&mut app, Vec3::new(0.0, HALF_HEIGHT, 2.0));
        run(&mut app, 0.5);
        walk(&mut app, e, Vec3::NEG_Z);
        run(&mut app, 1.5);

        let y = pos(&app, e).y;
        assert!(y > HALF_HEIGHT + 1.0, "should have climbed the ramp, y = {y}");
        assert!(app.world().get::<CharacterState>(e).unwrap().grounded);
    }

    #[test]
    fn cannot_walk_up_a_steep_slope() {
        let mut app = app();
        ramp(&mut app, 55.0);
        let e = character(&mut app, Vec3::new(0.0, HALF_HEIGHT, 2.0));
        run(&mut app, 0.5);
        walk(&mut app, e, Vec3::NEG_Z);
        run(&mut app, 3.0);

        let y = pos(&app, e).y;
        assert!(y < HALF_HEIGHT + 0.6, "climbed an unwalkable slope, y = {y}");
    }

    #[test]
    fn jumps_and_lands() {
        let mut app = app();
        let e = character(&mut app, Vec3::new(0.0, HALF_HEIGHT, 0.0));
        run(&mut app, 0.5);
        app.world_mut().get_mut::<MovementIntent>(e).unwrap().jump = true;

        let mut peak: f32 = 0.0;
        for _ in 0..120 {
            app.update();
            peak = peak.max(pos(&app, e).y);
        }

        // v² / 2g with jump_speed 6 and gravity 20 is 0.9 m.
        let height = peak - HALF_HEIGHT;
        assert!((height - 0.9).abs() < 0.15, "jump height {height}");
        assert!((pos(&app, e).y - HALF_HEIGHT).abs() < 0.05, "landed");
    }
}
