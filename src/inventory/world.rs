//! Items in the world: pickups on the ground and chests with contents.
//!
//! Levels respawn these on every launch, so what's been taken is saved on the
//! entity itself: a taken [`Pickup`] stays hidden and a looted chest's
//! [`Inventory`] stays empty after loading.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::data::Registry;
use crate::game::GameSet;
use crate::hud::Notify;
use crate::interaction::{Interact, Interactable};
use crate::items::{ItemDef, ItemId};
use crate::save::{PersistAppExt, SaveId};

use super::Inventory;

pub(super) fn plugin(app: &mut App) {
    app.persist::<Pickup>("pickup")
        .add_observer(pick_up)
        .add_observer(loot_chest)
        .add_systems(Update, show_or_hide_pickups.in_set(GameSet::Simulation));
}

/// `count` of `item` lying in the world.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[require(Visibility, Transform)]
pub struct Pickup {
    pub item: ItemId,
    pub count: u32,
    pub taken: bool,
}

/// A container whose items are taken with one interaction. Its contents are
/// its [`Inventory`], saved like any other.
#[derive(Component, Debug, Default)]
pub struct Chest;

const PICK_UP: &str = "Pick up";

/// Bundle for a pickup. Level pickups get a stable id from level data;
/// runtime drops use [`SaveId::unique`].
pub fn pickup(id: SaveId, name: &str, item: ItemId, count: u32) -> impl Bundle {
    (
        Name::new(name.to_string()),
        id,
        Pickup {
            item,
            count,
            taken: false,
        },
        Interactable::new(PICK_UP),
    )
}

fn pick_up(
    event: On<Interact>,
    items: Res<Registry<ItemDef>>,
    mut pickups: Query<&mut Pickup>,
    mut inventories: Query<&mut Inventory>,
    mut commands: Commands,
) {
    let Ok(mut pickup) = pickups.get_mut(event.entity) else {
        return;
    };
    let Ok(mut inventory) = inventories.get_mut(event.actor) else {
        return;
    };
    if pickup.taken {
        return;
    }
    let Some(def) = items.get(&pickup.item) else {
        warn!("pickup of unknown item {:?}", pickup.item);
        return;
    };

    let left = inventory.add(&pickup.item, pickup.count, def.max_stack);
    let moved = pickup.count - left;
    if moved == 0 {
        commands.trigger(Notify("Inventory is full".into()));
        return;
    }
    commands.trigger(Notify(describe(&def.name, moved)));
    if left == 0 {
        pickup.taken = true;
    } else {
        pickup.count = left;
    }
}

/// Hides taken pickups and makes them non-interactable; also restores them
/// if a load says they're back.
fn show_or_hide_pickups(
    mut pickups: Query<(Entity, &Pickup, &mut Visibility, Has<Interactable>), Changed<Pickup>>,
    mut commands: Commands,
) {
    for (entity, pickup, mut visibility, interactable) in &mut pickups {
        if pickup.taken {
            *visibility = Visibility::Hidden;
            if interactable {
                commands.entity(entity).remove::<Interactable>();
            }
        } else {
            *visibility = Visibility::Inherited;
            if !interactable {
                commands.entity(entity).insert(Interactable::new(PICK_UP));
            }
        }
    }
}

fn loot_chest(
    event: On<Interact>,
    items: Res<Registry<ItemDef>>,
    mut chests: Query<&mut Inventory, With<Chest>>,
    mut actors: Query<&mut Inventory, Without<Chest>>,
    mut commands: Commands,
) {
    let Ok(mut chest) = chests.get_mut(event.entity) else {
        return;
    };
    let Ok(mut inventory) = actors.get_mut(event.actor) else {
        return;
    };
    if chest.is_empty() {
        commands.trigger(Notify("It's empty".into()));
        return;
    }

    let mut taken = Vec::new();
    for stack in chest.take_all() {
        let (name, max_stack) = items
            .get(&stack.item)
            .map_or((stack.item.0.as_str(), 1), |d| (d.name.as_str(), d.max_stack));
        let left = inventory.add(&stack.item, stack.count, max_stack);
        if left < stack.count {
            taken.push(describe(name, stack.count - left));
        }
        if left > 0 {
            // Whatever didn't fit stays in the chest.
            chest.add(&stack.item, left, max_stack);
        }
    }

    let message = if taken.is_empty() {
        "Inventory is full".to_string()
    } else if chest.is_empty() {
        format!("Took {}", taken.join(", "))
    } else {
        format!("Took {} (inventory full)", taken.join(", "))
    };
    commands.trigger(Notify(message));
}

fn describe(name: &str, count: u32) -> String {
    if count == 1 {
        name.to_string()
    } else {
        format!("{name} x{count}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ItemStack;
    use crate::items::test_registry;
    use crate::save::{capture, restore};

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(test_registry()).add_plugins(plugin);
        app
    }

    fn id(s: &str) -> ItemId {
        ItemId::new(s)
    }

    fn actor(app: &mut App, capacity: usize) -> Entity {
        app.world_mut().spawn(Inventory::with_capacity(capacity)).id()
    }

    fn interact(app: &mut App, entity: Entity, actor: Entity) {
        app.world_mut().trigger(Interact { entity, actor });
        app.update();
    }

    fn spawn_pickup(app: &mut App, item: &str, count: u32) -> Entity {
        app.world_mut()
            .spawn(pickup(SaveId::new("p"), "P", id(item), count))
            .id()
    }

    #[test]
    fn picking_up_moves_items_and_hides_the_pickup() {
        let mut app = app();
        let player = actor(&mut app, 4);
        let p = spawn_pickup(&mut app, "potion_small", 3);

        interact(&mut app, p, player);

        let inv = app.world().get::<Inventory>(player).unwrap();
        assert_eq!(inv.count(&id("potion_small")), 3);
        assert!(app.world().get::<Pickup>(p).unwrap().taken);
        assert_eq!(app.world().get::<Visibility>(p), Some(&Visibility::Hidden));
        assert!(app.world().get::<Interactable>(p).is_none());
    }

    #[test]
    fn a_full_inventory_leaves_the_rest_on_the_ground() {
        let mut app = app();
        let player = actor(&mut app, 1);
        app.world_mut()
            .get_mut::<Inventory>(player)
            .unwrap()
            .add(&id("potion_small"), 18, 20);
        let p = spawn_pickup(&mut app, "potion_small", 5);

        interact(&mut app, p, player);

        let pickup = app.world().get::<Pickup>(p).unwrap();
        assert!(!pickup.taken);
        assert_eq!(pickup.count, 3);
        assert!(app.world().get::<Interactable>(p).is_some());
    }

    #[test]
    fn taken_pickups_stay_taken_after_loading() {
        let mut app = app();
        let player = actor(&mut app, 4);
        let p = spawn_pickup(&mut app, "iron_sword", 1);
        interact(&mut app, p, player);
        let file = capture(app.world_mut()).unwrap();

        // A fresh launch spawns the level's pickup untaken, then loads.
        let mut fresh = self::app();
        let p = spawn_pickup(&mut fresh, "iron_sword", 1);
        restore(fresh.world_mut(), &file).unwrap();
        fresh.update();

        assert!(fresh.world().get::<Pickup>(p).unwrap().taken);
        assert!(fresh.world().get::<Interactable>(p).is_none());
    }

    #[test]
    fn chests_give_everything_that_fits() {
        let mut app = app();
        let player = actor(&mut app, 2);
        let chest = app
            .world_mut()
            .spawn((
                Chest,
                Inventory::with_items(
                    4,
                    [
                        ItemStack { item: id("iron_helm"), count: 1 },
                        ItemStack { item: id("wolf_pelt"), count: 4 },
                        ItemStack { item: id("iron_sword"), count: 1 },
                    ],
                ),
            ))
            .id();

        interact(&mut app, chest, player);

        let inv = app.world().get::<Inventory>(player).unwrap();
        assert_eq!(inv.count(&id("iron_helm")), 1);
        assert_eq!(inv.count(&id("wolf_pelt")), 4);
        let chest = app.world().get::<Inventory>(chest).unwrap();
        assert_eq!(chest.count(&id("iron_sword")), 1, "no room: stays in the chest");
    }
}
