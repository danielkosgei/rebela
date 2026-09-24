//! Inventories, equipment and moving items around the world.
//!
//! - [`Inventory`]: fixed number of slots holding stacks of items. Saved.
//! - [`Equipment`]: one item per [`EquipSlot`](crate::items::EquipSlot). Saved. The stat modifiers it
//!   grants are derived from it and rebuilt whenever it changes or is loaded.
//! - Changes happen through events ([`Equip`], [`Unequip`], [`UseItem`]) so
//!   rules like "swap the old item back into the bag" live in one place.
//! - [`Pickup`]s on the ground and [`Chest`]s move items into an interactor's
//!   inventory.

mod equipment;
mod world;

pub use equipment::{Equipment, Unequip, UseItem};
pub use world::{Chest, Pickup, pickup};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::items::ItemId;
use crate::save::PersistAppExt;

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.persist::<Inventory>("inventory")
            .add_plugins((equipment::plugin, world::plugin));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    pub item: ItemId,
    pub count: u32,
}

#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    slots: Vec<Option<ItemStack>>,
}

impl Inventory {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: vec![None; capacity],
        }
    }

    /// Builds an inventory holding `stacks`, e.g. a chest's contents.
    pub fn with_items(capacity: usize, stacks: impl IntoIterator<Item = ItemStack>) -> Self {
        let mut inventory = Self::with_capacity(capacity);
        for (slot, stack) in inventory.slots.iter_mut().zip(stacks) {
            *slot = Some(stack);
        }
        inventory
    }

    pub fn slots(&self) -> &[Option<ItemStack>] {
        &self.slots
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub fn count(&self, item: &ItemId) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|s| &s.item == item)
            .map(|s| s.count)
            .sum()
    }

    /// How many of `item` would fit.
    pub fn space_for(&self, item: &ItemId, max_stack: u32) -> u32 {
        let max_stack = max_stack.max(1);
        self.slots
            .iter()
            .map(|slot| match slot {
                None => max_stack,
                Some(s) if &s.item == item => max_stack.saturating_sub(s.count),
                Some(_) => 0,
            })
            .sum()
    }

    /// Adds up to `count` of `item`, topping up existing stacks before using
    /// empty slots. Returns how many didn't fit.
    pub fn add(&mut self, item: &ItemId, mut count: u32, max_stack: u32) -> u32 {
        let max_stack = max_stack.max(1);
        for stack in self.slots.iter_mut().flatten() {
            if count == 0 {
                break;
            }
            if &stack.item == item && stack.count < max_stack {
                let moved = count.min(max_stack - stack.count);
                stack.count += moved;
                count -= moved;
            }
        }
        for slot in &mut self.slots {
            if count == 0 {
                break;
            }
            if slot.is_none() {
                let moved = count.min(max_stack);
                *slot = Some(ItemStack {
                    item: item.clone(),
                    count: moved,
                });
                count -= moved;
            }
        }
        count
    }

    /// Removes exactly `count` of `item`, or nothing if there aren't enough.
    pub fn remove(&mut self, item: &ItemId, mut count: u32) -> bool {
        if self.count(item) < count {
            return false;
        }
        // Take from the last stacks first so the first slots stay full.
        for slot in self.slots.iter_mut().rev() {
            if count == 0 {
                break;
            }
            if let Some(stack) = slot
                && &stack.item == item
            {
                let taken = count.min(stack.count);
                stack.count -= taken;
                count -= taken;
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
        true
    }

    pub fn take_all(&mut self) -> Vec<ItemStack> {
        self.slots.iter_mut().filter_map(Option::take).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn potion() -> ItemId {
        ItemId::new("potion")
    }

    fn sword() -> ItemId {
        ItemId::new("sword")
    }

    #[test]
    fn stacks_fill_before_new_slots_are_used() {
        let mut inv = Inventory::with_capacity(3);
        assert_eq!(inv.add(&potion(), 15, 20), 0);
        assert_eq!(inv.add(&potion(), 10, 20), 0);
        assert_eq!(
            inv.slots(),
            &[
                Some(ItemStack { item: potion(), count: 20 }),
                Some(ItemStack { item: potion(), count: 5 }),
                None,
            ]
        );
    }

    #[test]
    fn overflow_is_returned() {
        let mut inv = Inventory::with_capacity(2);
        inv.add(&sword(), 1, 1);
        assert_eq!(inv.add(&potion(), 25, 20), 5);
        assert_eq!(inv.count(&potion()), 20);
        assert_eq!(inv.space_for(&potion(), 20), 0);
    }

    #[test]
    fn non_stackables_take_a_slot_each() {
        let mut inv = Inventory::with_capacity(3);
        assert_eq!(inv.add(&sword(), 2, 1), 0);
        assert_eq!(inv.slots().iter().flatten().count(), 2);
        assert_eq!(inv.space_for(&sword(), 1), 1);
    }

    #[test]
    fn remove_is_all_or_nothing() {
        let mut inv = Inventory::with_capacity(3);
        inv.add(&potion(), 5, 20);
        assert!(!inv.remove(&potion(), 6));
        assert_eq!(inv.count(&potion()), 5);
        assert!(inv.remove(&potion(), 5));
        assert!(inv.is_empty());
    }

    #[test]
    fn remove_spans_stacks() {
        let mut inv = Inventory::with_capacity(3);
        inv.add(&potion(), 30, 20);
        assert!(inv.remove(&potion(), 15));
        assert_eq!(inv.count(&potion()), 15);
        assert_eq!(inv.slots()[0].as_ref().unwrap().count, 15);
        assert!(inv.slots()[1].is_none());
    }

    #[test]
    fn take_all_empties_the_inventory() {
        let mut inv = Inventory::with_items(
            4,
            [
                ItemStack { item: sword(), count: 1 },
                ItemStack { item: potion(), count: 3 },
            ],
        );
        let taken = inv.take_all();
        assert_eq!(taken.len(), 2);
        assert!(inv.is_empty());
    }

    #[test]
    fn inventories_round_trip_through_ron() {
        let mut inv = Inventory::with_capacity(3);
        inv.add(&potion(), 4, 20);
        let loaded: Inventory = ron::from_str(&ron::to_string(&inv).unwrap()).unwrap();
        assert_eq!(loaded, inv);
    }
}
