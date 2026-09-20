//! Item definitions. Inventory and equipment build on these later.

use bevy::prelude::*;
use serde::Deserialize;

use crate::data::{Def, DefPlugin};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ItemCategory {
    Consumable,
    Weapon,
    Armor,
    Material,
    Quest,
}

#[derive(Debug, Clone, Deserialize, TypePath)]
pub struct ItemDef {
    pub id: ItemId,
    pub name: String,
    pub description: String,
    pub category: ItemCategory,
    #[serde(default = "default_max_stack")]
    pub max_stack: u32,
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
}

pub struct ItemsPlugin;

impl Plugin for ItemsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(DefPlugin::<ItemDef>::new("data/items.ron"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Registry;

    const SAMPLE: &str = r#"[
        (id: "potion_small", name: "Small Potion", description: "Restores a little health.", category: Consumable, max_stack: 20),
        (id: "iron_sword", name: "Iron Sword", description: "A plain blade.", category: Weapon),
    ]"#;

    #[test]
    fn parses_definitions_with_defaults() {
        let defs: Vec<ItemDef> = ron::from_str(SAMPLE).unwrap();
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].max_stack, 20);
        assert_eq!(defs[1].max_stack, 1);
    }

    #[test]
    fn registry_looks_up_by_id() {
        let defs: Vec<ItemDef> = ron::from_str(SAMPLE).unwrap();
        let registry = Registry::from_defs(defs).unwrap();
        let sword = registry.get(&ItemId("iron_sword".into())).unwrap();
        assert_eq!(sword.category, ItemCategory::Weapon);
        assert!(registry.get(&ItemId("missing".into())).is_none());
    }

    #[test]
    fn registry_rejects_duplicate_ids() {
        let mut defs: Vec<ItemDef> = ron::from_str(SAMPLE).unwrap();
        defs.push(defs[0].clone());
        assert!(Registry::from_defs(defs).is_err());
    }
}
