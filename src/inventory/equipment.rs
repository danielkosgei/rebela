use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::combat::{Heal, Health};
use crate::data::Registry;
use crate::hud::Notify;
use crate::items::{EquipSlot, ItemDef, ItemId, UseEffect};
use crate::save::PersistAppExt;
use crate::stats::{ModifierSource, Stat, StatModifier, Stats};

use super::Inventory;

pub(super) fn plugin(app: &mut App) {
    app.persist::<Equipment>("equipment")
        .add_observer(equip)
        .add_observer(unequip)
        .add_observer(use_item)
        // Not in a `GameSet`: equipping from the (paused) inventory screen
        // must update stats immediately.
        .add_systems(
            Update,
            sync_equipment_modifiers.run_if(resource_exists::<Registry<ItemDef>>),
        );
}

/// The stat modifier group owned by equipment.
pub const EQUIPMENT: ModifierSource = ModifierSource::Group("equipment");

/// What an entity is wearing: at most one item per slot.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Equipment {
    slots: BTreeMap<EquipSlot, ItemId>,
}

impl Equipment {
    pub fn get(&self, slot: EquipSlot) -> Option<&ItemId> {
        self.slots.get(&slot)
    }
}

/// Move `item` from `entity`'s inventory into its equip slot, putting
/// whatever was there back into the inventory.
#[derive(EntityEvent, Debug, Clone)]
pub struct Equip {
    pub entity: Entity,
    pub item: ItemId,
}

/// Move the item in `slot` back into `entity`'s inventory, if there's room.
#[derive(EntityEvent, Debug, Clone)]
pub struct Unequip {
    pub entity: Entity,
    pub slot: EquipSlot,
}

/// Use one `item` from `entity`'s inventory: consume it for its effect, or
/// equip it if it's wearable.
#[derive(EntityEvent, Debug, Clone)]
pub struct UseItem {
    pub entity: Entity,
    pub item: ItemId,
}

fn equip(
    event: On<Equip>,
    items: Res<Registry<ItemDef>>,
    mut wearers: Query<(&mut Inventory, &mut Equipment)>,
    mut commands: Commands,
) {
    let Ok((mut inventory, mut equipment)) = wearers.get_mut(event.entity) else {
        return;
    };
    let Some(def) = items.get(&event.item) else {
        warn!("equip: unknown item {:?}", event.item);
        return;
    };
    let Some(equip) = &def.equip else {
        commands.trigger(Notify(format!("{} can't be equipped", def.name)));
        return;
    };
    if !inventory.remove(&event.item, 1) {
        return;
    }
    if let Some(old) = equipment.slots.insert(equip.slot, event.item.clone()) {
        let max_stack = items.get(&old).map_or(1, |d| d.max_stack);
        if inventory.add(&old, 1, max_stack) > 0 {
            // No room for what was worn: undo the swap.
            equipment.slots.insert(equip.slot, old);
            inventory.add(&event.item, 1, def.max_stack);
            commands.trigger(Notify("No room to swap equipment".into()));
        }
    }
}

fn unequip(
    event: On<Unequip>,
    items: Res<Registry<ItemDef>>,
    mut wearers: Query<(&mut Inventory, &mut Equipment)>,
    mut commands: Commands,
) {
    let Ok((mut inventory, mut equipment)) = wearers.get_mut(event.entity) else {
        return;
    };
    let Some(item) = equipment.get(event.slot).cloned() else {
        return;
    };
    let max_stack = items.get(&item).map_or(1, |d| d.max_stack);
    if inventory.add(&item, 1, max_stack) == 0 {
        equipment.slots.remove(&event.slot);
    } else {
        commands.trigger(Notify("Inventory is full".into()));
    }
}

fn use_item(
    event: On<UseItem>,
    items: Res<Registry<ItemDef>>,
    mut users: Query<(&mut Inventory, Option<(&Health, &Stats)>)>,
    mut commands: Commands,
) {
    let Ok((mut inventory, vitals)) = users.get_mut(event.entity) else {
        return;
    };
    let Some(def) = items.get(&event.item) else {
        return;
    };
    if inventory.count(&event.item) == 0 {
        return;
    }
    match (def.on_use, &def.equip) {
        (Some(UseEffect::Heal(amount)), _) => {
            let full = vitals.is_some_and(|(h, s)| h.current >= s.get(Stat::MaxHealth));
            if full {
                commands.trigger(Notify("Already at full health".into()));
                return;
            }
            inventory.remove(&event.item, 1);
            commands.trigger(Heal {
                entity: event.entity,
                amount,
            });
        }
        (None, Some(_)) => commands.trigger(Equip {
            entity: event.entity,
            item: event.item.clone(),
        }),
        (None, None) => commands.trigger(Notify(format!("{} can't be used", def.name))),
    }
}

/// Rebuilds equipment stat modifiers from what is worn. Also runs when
/// `Stats` is replaced (e.g. by loading a save, which drops modifiers).
fn sync_equipment_modifiers(
    items: Res<Registry<ItemDef>>,
    mut wearers: Query<(&Equipment, &mut Stats), Or<(Changed<Equipment>, Changed<Stats>)>>,
) {
    for (equipment, mut stats) in &mut wearers {
        let wanted: Vec<StatModifier> = equipment
            .slots
            .values()
            .filter_map(|id| items.get(id)?.equip.as_ref())
            .flat_map(|equip| equip.modifiers.iter().copied())
            .collect();
        let current: Vec<StatModifier> = stats
            .modifiers_from(EQUIPMENT)
            .map(|m| StatModifier {
                stat: m.stat,
                kind: m.kind,
                value: m.value,
            })
            .collect();
        // Only write on a real difference, or `Changed<Stats>` would re-trigger
        // this system every frame.
        if current != wanted {
            stats.set_modifiers_from(EQUIPMENT, wanted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{CombatPlugin, Damage, DamageKind, combatant};
    use crate::items::test_registry;
    use crate::save::{SaveId, capture, restore};
    use crate::stats::{BaseStats, StatsPlugin};

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(test_registry())
            .add_plugins((plugin, StatsPlugin, CombatPlugin));
        app
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s)
    }

    fn wearer(app: &mut App, items: &[(&str, u32)]) -> Entity {
        let registry = test_registry();
        let mut inventory = Inventory::with_capacity(6);
        for (item, count) in items {
            let max = registry.get(&id(item)).unwrap().max_stack;
            inventory.add(&id(item), *count, max);
        }
        app.world_mut()
            .spawn((
                SaveId::new("player"),
                combatant(BaseStats::default()),
                inventory,
                Equipment::default(),
            ))
            .id()
    }

    fn trigger(app: &mut App, event: impl EntityEvent<Trigger<'static>: Default>) {
        app.world_mut().trigger(event);
        app.update();
    }

    fn stat(app: &App, e: Entity, stat: Stat) -> f32 {
        app.world().get::<Stats>(e).unwrap().get(stat)
    }

    fn inv(app: &App, e: Entity) -> &Inventory {
        app.world().get::<Inventory>(e).unwrap()
    }

    #[test]
    fn equipping_moves_the_item_and_applies_its_modifiers() {
        let mut app = app();
        let e = wearer(&mut app, &[("iron_sword", 1)]);
        trigger(&mut app, Equip { entity: e, item: id("iron_sword") });

        assert_eq!(inv(&app, e).count(&id("iron_sword")), 0);
        let equipment = app.world().get::<Equipment>(e).unwrap();
        assert_eq!(equipment.get(EquipSlot::MainHand), Some(&id("iron_sword")));
        assert_eq!(stat(&app, e, Stat::Attack), 18.0);
    }

    #[test]
    fn unequipping_returns_the_item_and_removes_its_modifiers() {
        let mut app = app();
        let e = wearer(&mut app, &[("iron_helm", 1)]);
        trigger(&mut app, Equip { entity: e, item: id("iron_helm") });
        assert_eq!(stat(&app, e, Stat::Defense), 10.0);

        trigger(&mut app, Unequip { entity: e, slot: EquipSlot::Head });
        assert_eq!(inv(&app, e).count(&id("iron_helm")), 1);
        assert_eq!(stat(&app, e, Stat::Defense), 0.0);
        assert_eq!(stat(&app, e, Stat::MaxHealth), 100.0);
    }

    #[test]
    fn equipping_into_a_full_slot_swaps() {
        let mut app = app();
        let e = wearer(&mut app, &[("iron_sword", 2)]);
        trigger(&mut app, Equip { entity: e, item: id("iron_sword") });
        trigger(&mut app, Equip { entity: e, item: id("iron_sword") });
        // One worn, one back in the bag; modifiers not doubled.
        assert_eq!(inv(&app, e).count(&id("iron_sword")), 1);
        assert_eq!(stat(&app, e, Stat::Attack), 18.0);
    }

    #[test]
    fn items_that_are_not_wearable_are_not_equipped() {
        let mut app = app();
        let e = wearer(&mut app, &[("wolf_pelt", 2)]);
        trigger(&mut app, Equip { entity: e, item: id("wolf_pelt") });
        assert_eq!(inv(&app, e).count(&id("wolf_pelt")), 2);
    }

    #[test]
    fn potions_heal_and_are_consumed_but_not_at_full_health() {
        let mut app = app();
        let e = wearer(&mut app, &[("potion_small", 3)]);

        trigger(&mut app, UseItem { entity: e, item: id("potion_small") });
        assert_eq!(inv(&app, e).count(&id("potion_small")), 3, "wasted at full health");

        trigger(
            &mut app,
            Damage { entity: e, amount: 50.0, kind: DamageKind::True, source: None },
        );
        trigger(&mut app, UseItem { entity: e, item: id("potion_small") });
        assert_eq!(inv(&app, e).count(&id("potion_small")), 2);
        assert_eq!(app.world().get::<Health>(e).unwrap().current, 80.0);
    }

    #[test]
    fn using_wearable_items_equips_them() {
        let mut app = app();
        let e = wearer(&mut app, &[("swift_boots", 1)]);
        trigger(&mut app, UseItem { entity: e, item: id("swift_boots") });
        assert!((stat(&app, e, Stat::MoveSpeed) - 6.25).abs() < 1e-4);
    }

    #[test]
    fn loading_a_save_rebuilds_equipment_modifiers() {
        let mut source = app();
        let e = wearer(&mut source, &[("iron_sword", 1)]);
        trigger(&mut source, Equip { entity: e, item: id("iron_sword") });
        let file = capture(source.world_mut()).unwrap();

        let mut target = app();
        restore(target.world_mut(), &file).unwrap();
        target.update();

        let world = target.world_mut();
        let stats = world.query::<&Stats>().single(world).unwrap();
        assert_eq!(stats.get(Stat::Attack), 18.0);
    }

    #[test]
    fn modifier_sync_does_not_mark_stats_changed_every_frame() {
        #[derive(Resource, Default)]
        struct ChangedFrames(u32);

        let mut app = app();
        app.init_resource::<ChangedFrames>().add_systems(
            Last,
            |changed: Query<(), Changed<Stats>>, mut frames: ResMut<ChangedFrames>| {
                if !changed.is_empty() {
                    frames.0 += 1;
                }
            },
        );
        let e = wearer(&mut app, &[("iron_sword", 1)]);
        trigger(&mut app, Equip { entity: e, item: id("iron_sword") });
        app.update();

        app.world_mut().resource_mut::<ChangedFrames>().0 = 0;
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<ChangedFrames>().0, 0);
    }
}
