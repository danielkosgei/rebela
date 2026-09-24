//! Visuals derived from gameplay state. Gameplay entities (including ones
//! re-created from a save) carry only data; these systems give them a look.

use bevy::prelude::*;

use crate::abilities::{AbilityDef, Casting};
use crate::data::Registry;
use crate::enemies::Enemy;
use crate::game::GameSet;
use crate::inventory::Pickup;
use crate::items::ItemDef;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_item_visuals).add_systems(
        Update,
        (dress_pickups, telegraph_attacks, draw_swings).in_set(GameSet::Presentation),
    );
}

#[derive(Resource)]
struct ItemVisuals {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

fn load_item_visuals(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(ItemVisuals {
        mesh: meshes.add(Cuboid::from_length(0.35)),
        material: materials.add(Color::srgb(0.9, 0.75, 0.2)),
    });
}

/// Gives any pickup without a mesh (level items, loot drops, pickups loaded
/// from a save) its model and a name.
fn dress_pickups(
    visuals: Res<ItemVisuals>,
    items: Res<Registry<ItemDef>>,
    pickups: Query<(Entity, &Pickup, Has<Name>), Without<Mesh3d>>,
    mut commands: Commands,
) {
    for (entity, pickup, named) in &pickups {
        let mut entity = commands.entity(entity);
        entity.insert((
            Mesh3d(visuals.mesh.clone()),
            MeshMaterial3d(visuals.material.clone()),
        ));
        if !named && let Some(def) = items.get(&pickup.item) {
            entity.insert(Name::new(def.name.clone()));
        }
    }
}

/// Enemies glow while winding up an attack, so it can be seen coming.
fn telegraph_attacks(
    enemies: Query<(Option<&Casting>, &MeshMaterial3d<StandardMaterial>), With<Enemy>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (casting, material) in &enemies {
        let glow = match casting {
            Some(cast) if cast.telegraphing() => {
                // Brighten as the hit approaches.
                let t = (cast.elapsed / cast.windup.max(0.01)).clamp(0.0, 1.0);
                LinearRgba::rgb(4.0 * t, 0.2 * t, 0.0)
            }
            _ => LinearRgba::BLACK,
        };
        // Read first: `get_mut` marks the asset changed even without a write.
        if materials.get(&material.0).is_some_and(|m| m.emissive != glow)
            && let Some(mut m) = materials.get_mut(&material.0)
        {
            m.emissive = glow;
        }
    }
}

/// A brief arc showing where a swing hit.
fn draw_swings(
    abilities: Res<Registry<AbilityDef>>,
    casters: Query<(&Transform, &Casting)>,
    mut gizmos: Gizmos,
) {
    for (transform, cast) in &casters {
        if cast.telegraphing() || cast.elapsed > cast.windup + 0.12 {
            continue;
        }
        let Some(def) = abilities.get(&cast.ability) else {
            continue;
        };
        let forward = transform.forward().as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
        let half = def.arc.to_radians() / 2.0;
        let points = (0..=16).map(|i| {
            let angle = -half + (2.0 * half) * i as f32 / 16.0;
            transform.translation + Quat::from_rotation_y(angle) * forward * def.range
        });
        gizmos.linestrip(points, Color::srgb(1.0, 0.95, 0.6));
    }
}
