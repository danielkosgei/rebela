//! Abilities: data-driven actions like a sword slash or a bite.
//!
//! Triggering [`UseAbility`] starts a cast if the ability is off cooldown and
//! the caster isn't already casting. A cast has a windup (the telegraph), a
//! single hit, and a recovery. The hit damages every living entity of another
//! [`Faction`] inside the ability's range and arc, for `Attack × power`,
//! through the normal damage pipeline.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::combat::{Damage, DamageKind, Dead, Faction, Health};
use crate::data::{Def, DefPlugin};
use crate::game::GameSet;
use crate::stats::{Stat, Stats};

pub struct AbilitiesPlugin;

impl Plugin for AbilitiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((DefPlugin::<AbilityDef>::new("data/abilities.ron"), runtime));
    }
}

/// Everything except loading the definitions, so tests can supply their own.
pub fn runtime(app: &mut App) {
    app.add_observer(start_ability)
        .add_observer(interrupt_on_death)
        .add_systems(
            Update,
            (tick_cooldowns, advance_casts)
                .chain()
                .in_set(GameSet::Simulation),
        );
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AbilityId(pub String);

impl AbilityId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, Deserialize, TypePath)]
pub struct AbilityDef {
    pub id: AbilityId,
    pub name: String,
    /// Seconds between starting the cast and the hit landing.
    pub windup: f32,
    /// Seconds after the hit before the caster can act again.
    pub recovery: f32,
    /// Seconds from the start of a cast until it can be cast again.
    pub cooldown: f32,
    /// Reach from the caster's centre, in metres.
    pub range: f32,
    /// Width of the hit arc in front of the caster, in degrees.
    pub arc: f32,
    /// Damage as a multiple of the caster's `Attack`.
    pub power: f32,
}

impl Def for AbilityDef {
    type Id = AbilityId;
    const KIND: &'static str = "ability";

    fn id(&self) -> &AbilityId {
        &self.id
    }

    fn validate(&self) -> Result<(), String> {
        if [self.windup, self.recovery, self.cooldown, self.power]
            .iter()
            .any(|v| *v < 0.0)
        {
            return Err("windup, recovery, cooldown and power can't be negative".into());
        }
        if self.range <= 0.0 {
            return Err("range must be positive".into());
        }
        if !(self.arc > 0.0 && self.arc <= 360.0) {
            return Err("arc must be in (0, 360] degrees".into());
        }
        Ok(())
    }
}

/// The ability an entity uses for its main attack.
#[derive(Component, Debug, Clone)]
pub struct Loadout {
    pub primary: AbilityId,
}

/// Remaining cooldown per ability. Not saved: cooldowns reset on load.
#[derive(Component, Debug, Default)]
pub struct Cooldowns(HashMap<AbilityId, f32>);

impl Cooldowns {
    pub fn ready(&self, ability: &AbilityId) -> bool {
        !self.0.contains_key(ability)
    }
}

/// An ability being performed.
#[derive(Component, Debug, Clone)]
pub struct Casting {
    pub ability: AbilityId,
    pub elapsed: f32,
    /// Seconds until the hit, copied from the definition for presentation.
    pub windup: f32,
    hit_done: bool,
}

impl Casting {
    /// True while winding up, before the hit.
    pub fn telegraphing(&self) -> bool {
        !self.hit_done
    }
}

/// Request for `entity` to use `ability`.
#[derive(EntityEvent, Debug, Clone)]
pub struct UseAbility {
    pub entity: Entity,
    pub ability: AbilityId,
}

/// Whether `target` is inside a melee swing from `origin` facing `forward`.
/// Height is only checked loosely, so slopes and small steps don't matter.
pub fn in_melee_arc(origin: Vec3, forward: Vec3, target: Vec3, range: f32, arc_degrees: f32) -> bool {
    let to = target - origin;
    if to.y.abs() > 2.0 {
        return false;
    }
    let flat = to.with_y(0.0);
    let distance = flat.length();
    if distance > range {
        return false;
    }
    if distance < 0.3 {
        return true;
    }
    let forward = forward.with_y(0.0).normalize_or(Vec3::NEG_Z);
    forward.angle_between(flat).to_degrees() <= arc_degrees / 2.0
}

fn start_ability(
    event: On<UseAbility>,
    abilities: Res<crate::data::Registry<AbilityDef>>,
    mut casters: Query<(&mut Cooldowns, Has<Casting>), Without<Dead>>,
    mut commands: Commands,
) {
    let Ok((mut cooldowns, casting)) = casters.get_mut(event.entity) else {
        return;
    };
    let Some(def) = abilities.get(&event.ability) else {
        warn!("unknown ability {:?}", event.ability);
        return;
    };
    if casting || !cooldowns.ready(&event.ability) {
        return;
    }
    if def.cooldown > 0.0 {
        cooldowns.0.insert(event.ability.clone(), def.cooldown);
    }
    commands.entity(event.entity).insert(Casting {
        ability: event.ability.clone(),
        elapsed: 0.0,
        windup: def.windup,
        hit_done: false,
    });
}

fn interrupt_on_death(dead: On<Add, Dead>, mut commands: Commands) {
    commands.entity(dead.entity).remove::<Casting>();
}

fn tick_cooldowns(time: Res<Time>, mut cooldowns: Query<&mut Cooldowns>) {
    let dt = time.delta_secs();
    for mut cooldowns in &mut cooldowns {
        if cooldowns.0.is_empty() {
            continue;
        }
        cooldowns.0.retain(|_, remaining| {
            *remaining -= dt;
            *remaining > 0.0
        });
    }
}

fn advance_casts(
    time: Res<Time>,
    abilities: Res<crate::data::Registry<AbilityDef>>,
    mut casters: Query<(Entity, &mut Casting, &Transform, &Stats, &Faction), Without<Dead>>,
    targets: Query<(Entity, &Transform, &Faction), (With<Health>, Without<Dead>)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (caster, mut cast, transform, stats, faction) in &mut casters {
        let Some(def) = abilities.get(&cast.ability) else {
            commands.entity(caster).remove::<Casting>();
            continue;
        };
        cast.elapsed += dt;

        if !cast.hit_done && cast.elapsed >= def.windup {
            cast.hit_done = true;
            let amount = stats.get(Stat::Attack) * def.power;
            let forward = transform.forward().as_vec3();
            for (target, target_transform, target_faction) in &targets {
                if target == caster || target_faction == faction {
                    continue;
                }
                if in_melee_arc(
                    transform.translation,
                    forward,
                    target_transform.translation,
                    def.range,
                    def.arc,
                ) {
                    commands.trigger(Damage {
                        entity: target,
                        amount,
                        kind: DamageKind::Physical,
                        source: Some(caster),
                    });
                }
            }
        }

        if cast.elapsed >= def.windup + def.recovery {
            commands.entity(caster).remove::<Casting>();
        }
    }
}

/// The game's real ability data, for tests that need a registry.
#[cfg(test)]
pub fn test_registry() -> crate::data::Registry<AbilityDef> {
    let defs: Vec<AbilityDef> =
        ron::from_str(include_str!("../../assets/data/abilities.ron")).unwrap();
    crate::data::Registry::from_defs(defs).unwrap()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::combat::{CombatPlugin, combatant};
    use crate::stats::{BaseStats, StatsPlugin};

    #[test]
    fn arc_covers_what_is_in_front_and_in_reach() {
        let o = Vec3::ZERO;
        let f = Vec3::NEG_Z;
        assert!(in_melee_arc(o, f, Vec3::new(0.0, 0.0, -2.0), 2.2, 90.0));
        assert!(in_melee_arc(o, f, Vec3::new(1.0, 0.0, -1.5), 2.2, 90.0), "within 45°");
        assert!(!in_melee_arc(o, f, Vec3::new(1.5, 0.0, -1.0), 2.2, 90.0), "outside 45°");
        assert!(!in_melee_arc(o, f, Vec3::new(0.0, 0.0, 2.0), 2.2, 90.0), "behind");
        assert!(!in_melee_arc(o, f, Vec3::new(0.0, 0.0, -3.0), 2.2, 90.0), "too far");
        assert!(!in_melee_arc(o, f, Vec3::new(0.0, 3.0, -1.0), 2.2, 90.0), "far above");
    }

    #[test]
    fn game_ability_data_is_valid() {
        assert!(test_registry().len() >= 2);
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatsPlugin, CombatPlugin, runtime))
            .insert_resource(test_registry())
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                1.0 / 60.0,
            )));
        app
    }

    fn fighter(app: &mut App, faction: Faction, at: Vec3, attack: f32) -> Entity {
        app.world_mut()
            .spawn((
                faction,
                combatant(BaseStats { attack, ..default() }),
                Cooldowns::default(),
                // Everyone faces -Z.
                Transform::from_translation(at),
            ))
            .id()
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 60.0).round() as usize {
            app.update();
        }
    }

    fn hp(app: &App, e: Entity) -> f32 {
        app.world().get::<Health>(e).unwrap().current
    }

    fn slash(app: &mut App, caster: Entity) {
        app.world_mut().trigger(UseAbility {
            entity: caster,
            ability: AbilityId::new("slash"),
        });
    }

    #[test]
    fn a_slash_hits_enemies_in_front_after_the_windup() {
        let mut app = app();
        let player = fighter(&mut app, Faction::Player, Vec3::ZERO, 20.0);
        let wolf = fighter(&mut app, Faction::Hostile, Vec3::new(0.0, 0.0, -1.5), 5.0);
        let behind = fighter(&mut app, Faction::Hostile, Vec3::new(0.0, 0.0, 1.5), 5.0);
        let ally = fighter(&mut app, Faction::Player, Vec3::new(0.3, 0.0, -1.2), 5.0);
        run(&mut app, 0.05);

        slash(&mut app, player);
        app.update();
        assert_eq!(hp(&app, wolf), 100.0, "nothing lands during the windup");

        run(&mut app, 1.0);
        assert_eq!(hp(&app, wolf), 80.0, "Attack 20 × power 1.0");
        assert_eq!(hp(&app, behind), 100.0);
        assert_eq!(hp(&app, ally), 100.0, "no friendly fire");
        assert!(app.world().get::<Casting>(player).is_none(), "cast finished");
    }

    #[test]
    fn cooldowns_and_casting_prevent_spamming() {
        let mut app = app();
        let player = fighter(&mut app, Faction::Player, Vec3::ZERO, 10.0);
        let wolf = fighter(&mut app, Faction::Hostile, Vec3::new(0.0, 0.0, -1.5), 5.0);
        run(&mut app, 0.05);

        for _ in 0..5 {
            slash(&mut app, player);
            app.update();
        }
        run(&mut app, 0.4);
        assert_eq!(hp(&app, wolf), 90.0, "one hit, not five");

        run(&mut app, 1.0);
        slash(&mut app, player);
        run(&mut app, 1.0);
        assert_eq!(hp(&app, wolf), 80.0, "usable again after the cooldown");
    }

    #[test]
    fn dying_interrupts_a_cast() {
        let mut app = app();
        let wolf = fighter(&mut app, Faction::Hostile, Vec3::ZERO, 10.0);
        let player = fighter(&mut app, Faction::Player, Vec3::new(0.0, 0.0, -1.5), 5.0);
        run(&mut app, 0.05);

        app.world_mut().trigger(UseAbility {
            entity: wolf,
            ability: AbilityId::new("bite"),
        });
        app.update();
        app.world_mut().trigger(Damage {
            entity: wolf,
            amount: 1000.0,
            kind: DamageKind::True,
            source: None,
        });
        run(&mut app, 2.0);

        assert!(app.world().get::<Casting>(wolf).is_none());
        assert_eq!(hp(&app, player), 100.0, "a dead wolf doesn't bite");
    }
}
