//! Interactive level props. Each is plain data on an entity plus a global
//! observer on [`Interact`], so a prop's state is saved like any other
//! component and its behaviour needs no per-entity wiring.

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::GameSet;
use crate::hud::Notify;
use crate::interaction::{Interact, Interactable};
use crate::save::{PersistAppExt, SaveId};

use super::LevelRoot;

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.persist::<Door>("door")
            .add_observer(toggle_door)
            .add_observer(read_sign)
            .add_systems(
                Update,
                (sync_door_prompt, swing_doors).in_set(GameSet::Simulation),
            );
    }
}

/// A hinged door. Only `open` is saved; the swing animates toward it.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Door {
    pub open: bool,
}

#[derive(Component, Debug)]
struct DoorSwing {
    closed: Quat,
    angle: f32,
}

const OPEN_ANGLE: f32 = -FRAC_PI_2;
const SWING_SPEED: f32 = 3.0;

/// A door hinged at `hinge`, extending along the hinge's local +X.
pub fn door(
    id: &str,
    hinge: Transform,
    size: Vec2,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
) -> impl Bundle {
    let center = Vec3::new(size.x / 2.0, size.y / 2.0, 0.0);
    (
        Name::new("Door"),
        LevelRoot,
        SaveId::new(id),
        Door::default(),
        DoorSwing {
            closed: hinge.rotation,
            angle: 0.0,
        },
        Interactable::new("Open").with_point(center),
        // Kinematic so the physics world follows it as it swings.
        RigidBody::Kinematic,
        hinge,
        Visibility::default(),
        children![(
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Collider::cuboid(size.x, size.y, 0.1),
            Transform::from_translation(center),
        )],
    )
}

fn toggle_door(interact: On<Interact>, mut doors: Query<&mut Door>) {
    if let Ok(mut door) = doors.get_mut(interact.entity) {
        door.open = !door.open;
    }
}

/// Keeps the prompt in step with the door, including after a load.
fn sync_door_prompt(mut doors: Query<(&Door, &mut Interactable), Changed<Door>>) {
    for (door, mut interactable) in &mut doors {
        interactable.prompt = if door.open { "Close" } else { "Open" }.into();
    }
}

fn swing_doors(time: Res<Time>, mut doors: Query<(&Door, &mut DoorSwing, &mut Transform)>) {
    for (door, mut swing, mut transform) in &mut doors {
        let target = if door.open { OPEN_ANGLE } else { 0.0 };
        if swing.angle == target {
            continue;
        }
        let step = SWING_SPEED * time.delta_secs();
        swing.angle += (target - swing.angle).clamp(-step, step);
        transform.rotation = swing.closed * Quat::from_rotation_y(swing.angle);
    }
}

/// Something with text to read.
#[derive(Component, Debug, Clone)]
pub struct Sign {
    pub text: String,
}

fn read_sign(interact: On<Interact>, signs: Query<&Sign>, mut commands: Commands) {
    if let Ok(sign) = signs.get(interact.entity) {
        commands.trigger(Notify(sign.text.clone()));
    }
}

/// Doors and interaction focus against real Avian physics, headless.
#[cfg(test)]
mod physics_tests {
    use std::f32::consts::PI;

    use super::*;
    use crate::camera::OrbitCamera;
    use crate::interaction::{InteractionPlugin, Interactor};
    use crate::test_support::{physics_app_with, run_for, spawn_solid};

    const DOOR_Z: f32 = 18.0;

    /// A wall with a 2 m doorway at z = 18, the real door in it, a camera
    /// looking south (+Z) toward it and an actor standing at `actor_z`.
    fn setup(actor_z: f32) -> (App, Entity, Entity) {
        let mut app = physics_app_with(|app| {
            app.init_resource::<ButtonInput<KeyCode>>()
                .add_plugins((PropsPlugin, InteractionPlugin));
        });
        for x in [-5.5, 5.5] {
            spawn_solid(&mut app, Vec3::new(9.0, 3.0, 0.4), Transform::from_xyz(x, 1.5, DOOR_Z));
        }
        let door = app
            .world_mut()
            .spawn(door(
                "door",
                Transform::from_xyz(-1.0, 0.0, DOOR_Z),
                Vec2::new(2.0, 2.4),
                Handle::default(),
                Handle::default(),
            ))
            .id();
        app.world_mut().spawn(OrbitCamera {
            yaw: PI,
            ..default()
        });
        let actor = app
            .world_mut()
            .spawn((
                Interactor::default(),
                RigidBody::Kinematic,
                Collider::capsule(0.35, 1.1),
                Transform::from_xyz(0.0, 0.9, actor_z),
            ))
            .id();
        run_for(&mut app, 0.2);
        (app, door, actor)
    }

    fn focus(app: &App, actor: Entity) -> Option<Entity> {
        app.world().get::<Interactor>(actor).unwrap().focus
    }

    /// Distance along +Z from just before the doorway to the first thing hit.
    fn doorway_clear_distance(app: &mut App) -> Option<f32> {
        let world = app.world_mut();
        let mut state = bevy::ecs::system::SystemState::<SpatialQuery>::new(world);
        let spatial = state.get(world).unwrap();
        spatial
            .cast_ray(
                Vec3::new(0.0, 1.0, DOOR_Z - 1.0),
                Dir3::Z,
                3.0,
                true,
                &SpatialQueryFilter::default(),
            )
            .map(|hit| hit.distance)
    }

    #[test]
    fn focuses_a_door_through_its_child_collider() {
        let (app, door, actor) = setup(DOOR_Z - 1.5);
        assert_eq!(focus(&app, actor), Some(door));
    }

    #[test]
    fn a_wall_between_blocks_focus() {
        let (mut app, _door, actor) = setup(DOOR_Z - 2.0);
        spawn_solid(&mut app, Vec3::new(4.0, 3.0, 0.2), Transform::from_xyz(0.0, 1.5, DOOR_Z - 1.0));
        run_for(&mut app, 0.2);
        assert_eq!(focus(&app, actor), None);
    }

    #[test]
    fn too_far_away_has_no_focus() {
        let (app, _door, actor) = setup(DOOR_Z - 6.0);
        assert_eq!(focus(&app, actor), None);
    }

    #[test]
    fn opening_the_door_clears_the_doorway() {
        let (mut app, door, _actor) = setup(DOOR_Z - 6.0);
        assert!(
            doorway_clear_distance(&mut app).is_some_and(|d| d < 1.1),
            "closed door should block the doorway"
        );

        app.world_mut().get_mut::<Door>(door).unwrap().open = true;
        run_for(&mut app, 1.0);
        assert_eq!(doorway_clear_distance(&mut app), None, "open door should not block");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{capture, restore};

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>().add_plugins(PropsPlugin);
        app
    }

    fn interact(app: &mut App, entity: Entity) {
        let actor = app.world_mut().spawn_empty().id();
        app.world_mut().trigger(Interact { entity, actor });
        app.update();
    }

    fn spawn_door(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                SaveId::new("door"),
                Door::default(),
                DoorSwing {
                    closed: Quat::IDENTITY,
                    angle: 0.0,
                },
                Interactable::new("Open"),
                Transform::default(),
            ))
            .id()
    }

    #[test]
    fn interacting_toggles_the_door_and_its_prompt() {
        let mut app = app();
        let door = spawn_door(&mut app);

        interact(&mut app, door);
        assert!(app.world().get::<Door>(door).unwrap().open);
        assert_eq!(app.world().get::<Interactable>(door).unwrap().prompt, "Close");

        interact(&mut app, door);
        assert!(!app.world().get::<Door>(door).unwrap().open);
        assert_eq!(app.world().get::<Interactable>(door).unwrap().prompt, "Open");
    }

    #[test]
    fn interacting_with_something_else_leaves_doors_alone() {
        let mut app = app();
        let door = spawn_door(&mut app);
        let other = app.world_mut().spawn_empty().id();
        interact(&mut app, other);
        assert!(!app.world().get::<Door>(door).unwrap().open);
    }

    #[test]
    fn door_state_survives_save_and_load() {
        let mut app = app();
        let door = spawn_door(&mut app);
        interact(&mut app, door);
        let file = capture(app.world_mut()).unwrap();

        interact(&mut app, door); // closed again
        restore(app.world_mut(), &file).unwrap();
        app.update();

        assert!(app.world().get::<Door>(door).unwrap().open);
        assert_eq!(app.world().get::<Interactable>(door).unwrap().prompt, "Close");
    }
}
