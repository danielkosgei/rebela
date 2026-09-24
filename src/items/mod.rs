//! Item definitions, loaded from `assets/data/items.ron`. Inventories and
//! equipment refer to items by [`ItemId`] and look the rest up here.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::data::{Def, DefPlugin};
use crate::stats::StatModifier;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub String);

impl ItemId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ItemCategory {
    Consumable,
    Weapon,
    Armor,
    Material,
    Quest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EquipSlot {
    MainHand,
    OffHand,
    Head,
    Body,
    Feet,
}

impl EquipSlot {
    pub const ALL: [EquipSlot; 5] = [
        EquipSlot::MainHand,
        EquipSlot::OffHand,
        EquipSlot::Head,
        EquipSlot::Body,
        EquipSlot::Feet,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EquipSlot::MainHand => "Main hand",
            EquipSlot::OffHand => "Off hand",
            EquipSlot::Head => "Head",
            EquipSlot::Body => "Body",
            EquipSlot::Feet => "Feet",
        }
    }
}

/// Makes an item wearable: which slot it goes in and what it changes.
#[derive(Debug, Clone, Deserialize)]
pub struct EquipDef {
    pub slot: EquipSlot,
    #[serde(default)]
    pub modifiers: Vec<StatModifier>,
}

/// What using (consuming) an item does.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum UseEffect {
    Heal(f32),
}

#[derive(Debug, Clone, Deserialize, TypePath)]
pub struct ItemDef {
    pub id: ItemId,
    pub name: String,
    pub description: String,
    pub category: ItemCategory,
    #[serde(default = "default_max_stack")]
    pub max_stack: u32,
    #[serde(default)]
    pub equip: Option<EquipDef>,
    #[serde(default)]
    pub on_use: Option<UseEffect>,
}

fn default_max_stack() -> u32 {
    1
}

impl Def for ItemDef {
    type Id = ItemId;
    const KIND: &'static str = "item";

    fn id(&self) -> &ItemId {
        &self.id
    }

    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("name is empty".into());
        }
        if self.max_stack == 0 {
            return Err("max_stack must be at least 1".into());
        }
        if self.equip.is_some() && self.max_stack != 1 {
            return Err("equippable items can't stack (max_stack must be 1)".into());
        }
        if self.equip.is_some() && self.on_use.is_some() {
            return Err("an item is either equipped or used, not both".into());
        }
        Ok(())
    }
}

pub struct ItemsPlugin;

impl Plugin for ItemsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(DefPlugin::<ItemDef>::new("data/items.ron"));
    }
}

/// The game's real item data, for tests that need a registry.
#[cfg(test)]
pub fn test_registry() -> crate::data::Registry<ItemDef> {
    let defs: Vec<ItemDef> = ron::from_str(include_str!("../../assets/data/items.ron")).unwrap();
    crate::data::Registry::from_defs(defs).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Registry;
    use crate::data::registry::RegistryError;
    use crate::stats::{ModifierKind, Stat};

    const SAMPLE: &str = r#"[
        (id: "potion_small", name: "Small Potion", description: "Restores a little health.", category: Consumable, max_stack: 20, on_use: Some(Heal(30.0))),
        (id: "iron_sword", name: "Iron Sword", description: "A plain blade.", category: Weapon,
            equip: Some((slot: MainHand, modifiers: [(stat: Attack, kind: Flat, value: 8.0)]))),
    ]"#;

    fn sample() -> Vec<ItemDef> {
        ron::from_str(SAMPLE).unwrap()
    }

    #[test]
    fn parses_definitions_with_defaults() {
        let defs = sample();
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].max_stack, 20);
        assert_eq!(defs[0].on_use, Some(UseEffect::Heal(30.0)));
        assert_eq!(defs[1].max_stack, 1);
        let equip = defs[1].equip.as_ref().unwrap();
        assert_eq!(equip.slot, EquipSlot::MainHand);
        assert_eq!(equip.modifiers[0].stat, Stat::Attack);
        assert_eq!(equip.modifiers[0].kind, ModifierKind::Flat);
    }

    #[test]
    fn registry_looks_up_by_id() {
        let registry = Registry::from_defs(sample()).unwrap();
        let sword = registry.get(&ItemId::new("iron_sword")).unwrap();
        assert_eq!(sword.category, ItemCategory::Weapon);
        assert!(registry.get(&ItemId::new("missing")).is_none());
    }

    #[test]
    fn registry_rejects_duplicate_ids() {
        let mut defs = sample();
        defs.push(defs[0].clone());
        assert!(matches!(
            Registry::from_defs(defs),
            Err(RegistryError::DuplicateId(_))
        ));
    }

    #[test]
    fn stackable_equipment_is_rejected() {
        let mut defs = sample();
        defs[1].max_stack = 5;
        assert!(matches!(
            Registry::from_defs(defs),
            Err(RegistryError::Invalid { .. })
        ));
    }

    #[test]
    fn game_item_data_is_valid() {
        let registry = test_registry();
        assert!(registry.len() >= 5);
    }
}
