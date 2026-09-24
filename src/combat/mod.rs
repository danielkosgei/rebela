//! Health, damage, healing and death.
//!
//! All damage goes through one pipeline: trigger a [`Damage`] event on the
//! target and the observers here mitigate it, apply it to [`Health`], then
//! announce the result with [`Damaged`] (and [`Died`] when health runs out).
//!
//! Offense and defense are split on purpose: whoever triggers `Damage` has
//! already scaled `amount` by the attacker (attack stat, ability power, crits);
//! this pipeline only applies the target's defenses. UI, aggro and loot react
//! to `Damaged` / `Died` instead of hooking into the calculation.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::GameSet;
use crate::save::PersistAppExt;
use crate::stats::{BaseStats, Stat, Stats};

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.persist::<Health>("health")
            .persist::<Dead>("dead")
            .add_observer(apply_damage)
            .add_observer(apply_heal)
            .add_systems(Update, clamp_health.in_set(GameSet::Simulation));
    }
}

/// Current hit points. The maximum is the `MaxHealth` stat.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Stats)]
pub struct Health {
    pub current: f32,
}

/// Marks an entity whose health reached zero. It no longer takes damage or
/// heals; whatever handles `Died` decides what happens next. Saved, so the
/// dead stay dead after loading (without firing `Died` again).
#[derive(Component, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Dead;

/// Which side an entity fights for. Attacks hit entities of other factions.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faction {
    Player,
    Hostile,
}

/// Stats and full health for a new fighting entity.
pub fn combatant(base: BaseStats) -> impl Bundle {
    let stats = Stats::new(base);
    let health = Health {
        current: stats.get(Stat::MaxHealth),
    };
    (stats, health)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DamageKind {
    /// Reduced by the target's `Defense`.
    Physical,
    /// Ignores defenses.
    True,
}

/// Request to damage `entity`. `amount` is before the target's defenses.
#[derive(EntityEvent, Debug, Clone)]
pub struct Damage {
    pub entity: Entity,
    pub amount: f32,
    pub kind: DamageKind,
    pub source: Option<Entity>,
}

/// Damage that landed on `entity`, after mitigation. `amount` is the size of
/// the hit and can exceed the health the target had left (overkill).
#[derive(EntityEvent, Debug, Clone)]
pub struct Damaged {
    pub entity: Entity,
    pub amount: f32,
    pub source: Option<Entity>,
}

/// Request to heal `entity`, capped at its maximum health.
#[derive(EntityEvent, Debug, Clone)]
pub struct Heal {
    pub entity: Entity,
    pub amount: f32,
}

/// `entity`'s health reached zero. Fires once per death.
#[derive(EntityEvent, Debug, Clone)]
pub struct Died {
    pub entity: Entity,
    pub killer: Option<Entity>,
}

/// Damage left after the target's defenses. Defense gives diminishing
/// returns: 100 defense halves physical damage, 300 quarters it.
pub fn mitigate(amount: f32, kind: DamageKind, target: &Stats) -> f32 {
    let amount = amount.max(0.0);
    match kind {
        DamageKind::Physical => amount * 100.0 / (100.0 + target.get(Stat::Defense)),
        DamageKind::True => amount,
    }
}

fn apply_damage(
    damage: On<Damage>,
    mut targets: Query<(&Stats, &mut Health), Without<Dead>>,
    mut commands: Commands,
) {
    let Ok((stats, mut health)) = targets.get_mut(damage.entity) else {
        return;
    };
    let amount = mitigate(damage.amount, damage.kind, stats);
    if amount <= 0.0 {
        return;
    }
    health.current = (health.current - amount).max(0.0);

    commands.trigger(Damaged {
        entity: damage.entity,
        amount,
        source: damage.source,
    });
    if health.current <= 0.0 {
        commands.entity(damage.entity).insert(Dead);
        commands.trigger(Died {
            entity: damage.entity,
            killer: damage.source,
        });
    }
}

fn apply_heal(heal: On<Heal>, mut targets: Query<(&Stats, &mut Health), Without<Dead>>) {
    let Ok((stats, mut health)) = targets.get_mut(heal.entity) else {
        return;
    };
    let max = stats.get(Stat::MaxHealth);
    health.current = (health.current + heal.amount.max(0.0)).min(max);
}

/// Keeps health within the maximum when `MaxHealth` drops (e.g. unequipping).
fn clamp_health(mut query: Query<(&Stats, &mut Health), Changed<Stats>>) {
    for (stats, mut health) in &mut query {
        let max = stats.get(Stat::MaxHealth);
        if health.current > max {
            health.current = max;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{Modifier, ModifierKind, ModifierSource};

    #[derive(Resource, Default)]
    struct Log {
        damaged: Vec<f32>,
        deaths: u32,
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(CombatPlugin)
            .init_resource::<Log>()
            .add_observer(|e: On<Damaged>, mut log: ResMut<Log>| log.damaged.push(e.amount))
            .add_observer(|_: On<Died>, mut log: ResMut<Log>| log.deaths += 1);
        app
    }

    fn spawn(app: &mut App, base: BaseStats) -> Entity {
        app.world_mut().spawn(combatant(base)).id()
    }

    fn hit(app: &mut App, entity: Entity, amount: f32, kind: DamageKind) {
        let world = app.world_mut();
        world.trigger(Damage {
            entity,
            amount,
            kind,
            source: None,
        });
        world.flush();
    }

    fn hp(app: &App, entity: Entity) -> f32 {
        app.world().get::<Health>(entity).unwrap().current
    }

    #[test]
    fn combatant_starts_at_full_health() {
        let mut app = app();
        let e = spawn(&mut app, BaseStats { max_health: 80.0, ..default() });
        assert_eq!(hp(&app, e), 80.0);
    }

    #[test]
    fn defense_reduces_physical_but_not_true_damage() {
        let mut app = app();
        let e = spawn(&mut app, BaseStats { defense: 100.0, ..default() });

        hit(&mut app, e, 40.0, DamageKind::Physical);
        assert_eq!(hp(&app, e), 80.0);

        hit(&mut app, e, 40.0, DamageKind::True);
        assert_eq!(hp(&app, e), 40.0);

        assert_eq!(app.world().resource::<Log>().damaged, vec![20.0, 40.0]);
    }

    #[test]
    fn death_fires_once_and_stops_further_damage() {
        let mut app = app();
        let e = spawn(&mut app, BaseStats { max_health: 50.0, ..default() });

        hit(&mut app, e, 70.0, DamageKind::True);
        hit(&mut app, e, 10.0, DamageKind::True);

        assert_eq!(hp(&app, e), 0.0);
        assert!(app.world().get::<Dead>(e).is_some());
        let log = app.world().resource::<Log>();
        assert_eq!(log.deaths, 1);
        // the killing hit reports its full size; the hit after death is ignored
        assert_eq!(log.damaged, vec![70.0]);
    }

    #[test]
    fn negative_damage_does_nothing() {
        let mut app = app();
        let e = spawn(&mut app, BaseStats::default());
        hit(&mut app, e, -30.0, DamageKind::True);
        assert_eq!(hp(&app, e), 100.0);
        assert!(app.world().resource::<Log>().damaged.is_empty());
    }

    #[test]
    fn healing_is_capped_at_max_health() {
        let mut app = app();
        let e = spawn(&mut app, BaseStats::default());
        hit(&mut app, e, 30.0, DamageKind::True);

        app.world_mut().trigger(Heal { entity: e, amount: 10.0 });
        assert_eq!(hp(&app, e), 80.0);

        app.world_mut().trigger(Heal { entity: e, amount: 500.0 });
        assert_eq!(hp(&app, e), 100.0);
    }

    #[test]
    fn save_restores_health_and_base_stats_but_not_modifiers() {
        use crate::save::{SaveId, capture, restore};
        use crate::stats::StatsPlugin;

        let mut source = app();
        source.add_plugins(StatsPlugin);
        let buff = source.world_mut().spawn_empty().id();
        let e = source
            .world_mut()
            .spawn((SaveId::new("player"), combatant(BaseStats { attack: 12.0, ..default() })))
            .id();
        hit(&mut source, e, 25.0, DamageKind::True);
        source.world_mut().get_mut::<Stats>(e).unwrap().add_modifier(Modifier {
            stat: Stat::Attack,
            kind: ModifierKind::Flat,
            value: 100.0,
            source: ModifierSource::Entity(buff),
        });
        let file = capture(source.world_mut()).unwrap();

        let mut target = app();
        target.add_plugins(StatsPlugin);
        restore(target.world_mut(), &file).unwrap();
        let world = target.world_mut();
        let (health, stats) = world.query::<(&Health, &Stats)>().single(world).unwrap();
        assert_eq!(health.current, 75.0);
        assert_eq!(stats.get(Stat::Attack), 12.0);
    }

    #[test]
    fn health_clamps_when_max_health_drops() {
        let mut app = app();
        let e = spawn(&mut app, BaseStats::default());
        let debuff = app.world_mut().spawn_empty().id();

        app.world_mut()
            .get_mut::<Stats>(e)
            .unwrap()
            .add_modifier(Modifier {
                stat: Stat::MaxHealth,
                kind: ModifierKind::Flat,
                value: -40.0,
                source: ModifierSource::Entity(debuff),
            });
        app.update();

        assert_eq!(hp(&app, e), 60.0);
    }
}
