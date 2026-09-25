use super::*;
use crate::abilities::{self, Loadout};
use crate::combat::{CombatPlugin, Damage, DamageKind, Health};
use crate::inventory::InventoryPlugin;
use crate::items;
use crate::player::controller::move_characters;
use crate::save::{capture, restore};
use crate::stats::StatsPlugin;
use crate::test_support::{physics_app_with, run_for};

fn wolf_def() -> EnemyDef {
    test_registry().get(&EnemyId::new("wolf")).unwrap().clone()
}

/// Real physics, controller, combat, abilities and enemy AI, fed the game's
/// real data.
fn app() -> App {
    let mut app = physics_app_with(|app| {
        app.add_plugins((StatsPlugin, CombatPlugin, InventoryPlugin, abilities::runtime, runtime));
    });
    app.insert_resource(test_registry())
        .insert_resource(abilities::test_registry())
        .insert_resource(items::test_registry())
        .insert_resource(LootRng::seeded(7))
        .add_systems(FixedUpdate, move_characters);
    app
}

fn spawn_wolf(app: &mut App, id: &str, at: Vec3) -> Entity {
    let def = wolf_def();
    app.world_mut().spawn(enemy(&def, id, at)).id()
}

fn spawn_player(app: &mut App, at: Vec3) -> Entity {
    app.world_mut()
        .spawn((
            Faction::Player,
            combatant(BaseStats::default()),
            Cooldowns::default(),
            Loadout {
                primary: AbilityId::new("slash"),
            },
            Transform::from_translation(at),
            RigidBody::Kinematic,
            Collider::capsule(0.35, 1.1),
        ))
        .id()
}

fn kill(app: &mut App, entity: Entity) {
    app.world_mut().trigger(Damage {
        entity,
        amount: 10_000.0,
        kind: DamageKind::True,
        source: None,
    });
    app.update();
}

fn drops(app: &mut App) -> Vec<crate::inventory::ItemStack> {
    let world = app.world_mut();
    world
        .query::<(&SaveId, &crate::inventory::Pickup)>()
        .iter(world)
        .filter(|(id, _)| id.0.starts_with("drop/"))
        .map(|(_, p)| crate::inventory::ItemStack {
            item: p.item.clone(),
            count: p.count,
        })
        .collect()
}

#[test]
fn game_enemy_data_refers_to_real_abilities_and_items() {
    let result = reference_errors(
        &test_registry(),
        &abilities::test_registry(),
        &items::test_registry(),
    );
    assert_eq!(result, Ok(()));
}

#[test]
fn broken_references_are_reported() {
    let mut def = wolf_def();
    def.ability = AbilityId::new("fireball");
    def.loot.push(LootEntry {
        item: ItemId::new("dragon_scale"),
        count: 1,
        chance: 1.0,
    });
    let enemies = Registry::from_defs([def]).unwrap();
    let problems = reference_errors(&enemies, &abilities::test_registry(), &items::test_registry())
        .unwrap_err();
    assert_eq!(problems.len(), 2);
}

#[test]
fn loot_rng_is_uniform_enough() {
    let mut rng = LootRng::seeded(123);
    let rolls: Vec<f32> = (0..10_000).map(|_| rng.next_f32()).collect();
    assert!(rolls.iter().all(|r| (0.0..1.0).contains(r)));
    let below_quarter = rolls.iter().filter(|r| **r < 0.25).count();
    assert!((2_200..2_800).contains(&below_quarter), "{below_quarter}");
}

#[test]
fn a_wolf_notices_chases_and_bites_the_player() {
    let mut app = app();
    let player = spawn_player(&mut app, Vec3::new(0.0, 0.9, 0.0));
    let wolf = spawn_wolf(&mut app, "wolf", Vec3::new(0.0, ENEMY_HALF_HEIGHT, -7.0));

    run_for(&mut app, 4.0);

    let hp = app.world().get::<Health>(player).unwrap().current;
    assert!(hp < 100.0, "the wolf should have closed 7 m and bitten, hp = {hp}");
    let ai = app.world().get::<EnemyAi>(wolf).unwrap();
    assert!(matches!(ai.state, AiState::Attack | AiState::Chase));
}

#[test]
fn a_wolf_ignores_a_player_out_of_aggro_range() {
    let mut app = app();
    spawn_player(&mut app, Vec3::new(0.0, 0.9, 0.0));
    let wolf = spawn_wolf(&mut app, "wolf", Vec3::new(0.0, ENEMY_HALF_HEIGHT, -15.0));
    run_for(&mut app, 2.0);

    let z = app.world().get::<Transform>(wolf).unwrap().translation.z;
    assert!((z + 15.0).abs() < 0.1, "stayed home, z = {z}");
}

#[test]
fn killing_a_wolf_drops_saved_loot_and_hides_it() {
    let mut app = app();
    let wolf = spawn_wolf(&mut app, "wolf", Vec3::new(0.0, ENEMY_HALF_HEIGHT, -30.0));
    app.update();
    kill(&mut app, wolf);

    let loot = drops(&mut app);
    assert!(
        loot.iter().any(|s| s.item == ItemId::new("wolf_pelt")),
        "pelts always drop: {loot:?}"
    );
    assert_eq!(app.world().get::<Visibility>(wolf), Some(&Visibility::Hidden));
    assert!(app.world().get::<ColliderDisabled>(wolf).is_some());
    assert_eq!(app.world().resource::<WorldFlags>().get("killed.wolf"), 1);
}

#[test]
fn a_wolf_killed_before_saving_stays_dead_without_dropping_loot_again() {
    let mut app = app();
    let wolf = spawn_wolf(&mut app, "wolf", Vec3::new(0.0, ENEMY_HALF_HEIGHT, -30.0));
    app.update();
    kill(&mut app, wolf);
    let file = capture(app.world_mut()).unwrap();

    // Fresh launch: the level spawns the wolf alive, then the save loads.
    let mut fresh = self::app();
    let wolf = spawn_wolf(&mut fresh, "wolf", Vec3::new(0.0, ENEMY_HALF_HEIGHT, -30.0));
    fresh.update();
    restore(fresh.world_mut(), &file).unwrap();
    fresh.update();

    assert!(fresh.world().get::<Dead>(wolf).is_some());
    assert_eq!(fresh.world().get::<Visibility>(wolf), Some(&Visibility::Hidden));
    // The drops come back from the save, exactly once.
    let pelts = drops(&mut fresh)
        .iter()
        .filter(|s| s.item == ItemId::new("wolf_pelt"))
        .count();
    assert_eq!(pelts, 1);
}

#[test]
fn loading_a_save_from_before_the_kill_revives_the_wolf() {
    let mut app = app();
    let wolf = spawn_wolf(&mut app, "wolf", Vec3::new(0.0, ENEMY_HALF_HEIGHT, -30.0));
    app.update();
    let before = capture(app.world_mut()).unwrap();

    kill(&mut app, wolf);
    restore(app.world_mut(), &before).unwrap();
    app.update();

    assert!(app.world().get::<Dead>(wolf).is_none());
    assert_eq!(app.world().get::<Visibility>(wolf), Some(&Visibility::Inherited));
    assert!(app.world().get::<ColliderDisabled>(wolf).is_none());
    assert_eq!(app.world().get::<Health>(wolf).unwrap().current, 50.0);
}
