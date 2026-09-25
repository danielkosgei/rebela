//! Enemies: data-driven definitions (`assets/data/enemies.ron`), spawning,
//! AI ([`ai`]), death and loot.
//!
//! Enemies move with the same kinematic character controller as the player;
//! their AI writes a `MovementIntent` just like the player's input does.
//! Dead enemies stay in the world, hidden and without collision, so their
//! death is saved with them and a reload doesn't bring them back.

mod ai;

pub use ai::{AiState, EnemyAi};

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::Deserialize;

use crate::abilities::{AbilityDef, AbilityId, Cooldowns};
use crate::combat::{Dead, Died, Faction, combatant};
use crate::data::{Def, DefPlugin, Registry};
use crate::game::{AppState, GameSet};
use crate::inventory::pickup;
use crate::items::{ItemDef, ItemId};
use crate::player::{CharacterController, CharacterState, MovementIntent};
use crate::save::{SaveId, SaveTransform};
use crate::stats::BaseStats;
use crate::story::WorldFlags;

pub struct EnemiesPlugin;

impl Plugin for EnemiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((DefPlugin::<EnemyDef>::new("data/enemies.ron"), runtime))
            .add_systems(OnExit(AppState::Loading), check_references);
    }
}

/// Everything except loading the definitions, so tests can supply their own.
pub fn runtime(app: &mut App) {
    app.init_resource::<LootRng>()
        .init_resource::<WorldFlags>()
        .add_observer(drop_loot)
        .add_observer(count_kill)
        .add_observer(hide_the_dead)
        .add_observer(revive)
        .add_systems(Update, ai::run_enemy_ai.in_set(GameSet::Simulation));
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct EnemyId(pub String);

impl EnemyId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LootEntry {
    pub item: ItemId,
    #[serde(default = "one")]
    pub count: u32,
    /// Probability of dropping, 0..=1.
    #[serde(default = "always")]
    pub chance: f32,
}

fn one() -> u32 {
    1
}

fn always() -> f32 {
    1.0
}

#[derive(Debug, Clone, Deserialize, TypePath)]
pub struct EnemyDef {
    pub id: EnemyId,
    pub name: String,
    #[serde(default)]
    pub stats: BaseStats,
    pub ability: AbilityId,
    /// Distance at which the enemy notices and chases a target.
    pub aggro_range: f32,
    #[serde(default)]
    pub loot: Vec<LootEntry>,
}

impl Def for EnemyDef {
    type Id = EnemyId;
    const KIND: &'static str = "enemy";

    fn id(&self) -> &EnemyId {
        &self.id
    }

    fn validate(&self) -> Result<(), String> {
        if self.aggro_range <= 0.0 {
            return Err("aggro_range must be positive".into());
        }
        for entry in &self.loot {
            if entry.count == 0 || !(0.0..=1.0).contains(&entry.chance) {
                return Err(format!(
                    "loot {:?}: count must be at least 1 and chance within 0..=1",
                    entry.item
                ));
            }
        }
        Ok(())
    }
}

/// Which definition an enemy was spawned from.
#[derive(Component, Debug, Clone)]
pub struct Enemy {
    pub def: EnemyId,
}

const RADIUS: f32 = 0.4;
const LENGTH: f32 = 0.7;
pub const ENEMY_HALF_HEIGHT: f32 = RADIUS + LENGTH / 2.0;

/// Gameplay components for an enemy (no visuals). `id` must be stable, e.g.
/// from level data, so its death is saved.
pub fn enemy(def: &EnemyDef, id: &str, home: Vec3) -> impl Bundle {
    (
        (
            Name::new(def.name.clone()),
            SaveId::new(id),
            Enemy {
                def: def.id.clone(),
            },
            EnemyAi::new(home),
            Faction::Hostile,
            combatant(def.stats),
            Cooldowns::default(),
        ),
        (
            Transform::from_translation(home),
            Visibility::default(),
            RigidBody::Kinematic,
            Collider::capsule(RADIUS, LENGTH),
            CustomPositionIntegration,
            CharacterController::default(),
            CharacterState::default(),
            MovementIntent::default(),
        ),
    )
}

/// Seeded random numbers for loot rolls (xorshift64: fast, not secure).
#[derive(Resource)]
pub struct LootRng(u64);

impl LootRng {
    pub fn seeded(seed: u64) -> Self {
        Self(seed.max(1))
    }

    /// Uniform in [0, 1).
    pub fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl Default for LootRng {
    fn default() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Self::seeded(nanos)
    }
}

/// Drops an enemy's loot as saved pickups where it died.
fn drop_loot(
    died: On<Died>,
    enemies: Query<(&Enemy, &Transform)>,
    enemy_defs: Res<Registry<EnemyDef>>,
    items: Res<Registry<ItemDef>>,
    mut rng: ResMut<LootRng>,
    mut commands: Commands,
) {
    let Ok((enemy, transform)) = enemies.get(died.entity) else {
        return;
    };
    let Some(def) = enemy_defs.get(&enemy.def) else {
        return;
    };
    let ground = transform.translation - Vec3::Y * (ENEMY_HALF_HEIGHT - 0.2);
    for (i, entry) in def.loot.iter().enumerate() {
        if rng.next_f32() >= entry.chance {
            continue;
        }
        let name = items.get(&entry.item).map_or(entry.item.0.clone(), |d| d.name.clone());
        // Spread drops out a little so they don't overlap.
        let offset = Quat::from_rotation_y(i as f32 * 2.1) * Vec3::X * 0.5;
        commands.spawn((
            pickup(SaveId::unique("drop"), &name, entry.item.clone(), entry.count),
            SaveTransform,
            Transform::from_translation(ground + offset),
        ));
    }
}

/// Records every kill as the flag `killed.<enemy id>`, for quests and
/// dialogue. Loading a dead enemy doesn't count again: only `Died` does.
fn count_kill(died: On<Died>, enemies: Query<&Enemy>, mut flags: ResMut<WorldFlags>) {
    if let Ok(enemy) = enemies.get(died.entity) {
        flags.add(format!("killed.{}", enemy.def.0), 1);
    }
}

/// Dead enemies (killed now, or loaded dead) vanish from play but stay in
/// the world so their death is saved.
fn hide_the_dead(
    dead: On<Add, Dead>,
    mut enemies: Query<(&mut Visibility, &mut MovementIntent), With<Enemy>>,
    mut commands: Commands,
) {
    if let Ok((mut visibility, mut intent)) = enemies.get_mut(dead.entity) {
        *visibility = Visibility::Hidden;
        intent.direction = Vec3::ZERO;
        commands.entity(dead.entity).insert(ColliderDisabled);
    }
}

/// Undo `hide_the_dead` when loading a save from before the enemy died.
fn revive(
    revived: On<Remove, Dead>,
    mut enemies: Query<(&mut Visibility, &mut EnemyAi), With<Enemy>>,
    mut commands: Commands,
) {
    if let Ok((mut visibility, mut ai)) = enemies.get_mut(revived.entity) {
        *visibility = Visibility::Inherited;
        ai.state = AiState::Return;
        commands.entity(revived.entity).remove::<ColliderDisabled>();
    }
}

/// Fails fast if enemy data refers to abilities or items that don't exist.
fn check_references(
    enemies: Res<Registry<EnemyDef>>,
    abilities: Res<Registry<AbilityDef>>,
    items: Res<Registry<ItemDef>>,
) {
    if let Err(problems) = reference_errors(&enemies, &abilities, &items) {
        panic!("invalid enemy data:\n{}", problems.join("\n"));
    }
}

fn reference_errors(
    enemies: &Registry<EnemyDef>,
    abilities: &Registry<AbilityDef>,
    items: &Registry<ItemDef>,
) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    for def in enemies.iter() {
        if abilities.get(&def.ability).is_none() {
            problems.push(format!("{:?}: unknown ability {:?}", def.id, def.ability));
        }
        for entry in &def.loot {
            if items.get(&entry.item).is_none() {
                problems.push(format!("{:?}: unknown loot item {:?}", def.id, entry.item));
            }
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// The game's real enemy data, for tests that need a registry.
#[cfg(test)]
pub fn test_registry() -> Registry<EnemyDef> {
    let defs: Vec<EnemyDef> = ron::from_str(include_str!("../../assets/data/enemies.ron")).unwrap();
    Registry::from_defs(defs).unwrap()
}

#[cfg(test)]
mod tests;
