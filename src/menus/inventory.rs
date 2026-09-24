//! The inventory screen: the bag, what's worn, stats and item details.
//! It only sends the same `UseItem` / `Unequip` events the rest of the game
//! uses, so all item rules stay in `inventory`.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::Activate;

use crate::combat::Health;
use crate::data::Registry;
use crate::game::AppState;
use crate::inventory::{Equipment, Inventory, Unequip, UseItem};
use crate::items::{EquipSlot, ItemDef, ItemId, UseEffect};
use crate::player::Player;
use crate::stats::{ModifierKind, Stat, Stats};
use crate::ui::{self, ButtonLabel, theme};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::Inventory), spawn_inventory_screen)
        .add_observer(on_activate)
        .add_systems(
            Update,
            (refresh_slots, refresh_stats, refresh_details)
                .run_if(in_state(AppState::Inventory)),
        );
}

/// A button showing inventory slot `0`.
#[derive(Component, Debug)]
struct InventorySlot(usize);

/// A button showing what's worn in a slot.
#[derive(Component, Debug)]
struct EquipButton(EquipSlot);

#[derive(Component)]
struct StatsText;

#[derive(Component)]
struct DetailsText;

const COLUMNS: usize = 5;
const SLOT_WIDTH: f32 = 126.0;

fn spawn_inventory_screen(mut commands: Commands, player: Single<&Inventory, With<Player>>) {
    let slot_count = player.slots().len();

    let grid = commands
        .spawn(Node {
            width: px(COLUMNS as f32 * (SLOT_WIDTH + theme::GAP)),
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(theme::GAP),
            row_gap: px(theme::GAP),
            ..default()
        })
        .with_children(|grid| {
            for i in 0..slot_count {
                grid.spawn((
                    InventorySlot(i),
                    ui::button_frame(px(SLOT_WIDTH)),
                    children![(ButtonLabel, ui::dim(""))],
                ));
            }
        })
        .id();

    let equipment = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(6.0),
            ..default()
        })
        .with_children(|list| {
            for slot in EquipSlot::ALL {
                list.spawn((
                    EquipButton(slot),
                    ui::button_frame(px(300.0)),
                    children![(ButtonLabel, ui::dim(""))],
                ));
            }
        })
        .id();

    let heading = commands.spawn(ui::heading("Inventory")).id();
    let left = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(theme::GAP),
            ..default()
        })
        .add_children(&[heading, grid])
        .id();

    let right_children = [
        commands.spawn(ui::heading("Equipment")).id(),
        equipment,
        commands.spawn(ui::heading("Stats")).id(),
        commands.spawn((StatsText, ui::body(""))).id(),
        commands.spawn(ui::heading("Details")).id(),
        commands
            .spawn((
                DetailsText,
                ui::body("Hover an item to see what it does."),
                Node {
                    min_height: px(80.0),
                    ..default()
                },
            ))
            .id(),
        commands
            .spawn(ui::dim(
                "Click an item to use or equip it, equipment to take it off.\n[I] or [Esc] to close.",
            ))
            .id(),
    ];
    let right = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(theme::GAP),
            width: px(320.0),
            ..default()
        })
        .add_children(&right_children)
        .id();

    let body = commands.spawn(ui::panel_row()).add_children(&[left, right]).id();
    commands
        .spawn((Name::new("Inventory screen"), ui::screen(AppState::Inventory)))
        .add_child(body);
}

fn on_activate(
    activated: On<Activate>,
    slots: Query<&InventorySlot>,
    equip_buttons: Query<&EquipButton>,
    player: Single<(Entity, &Inventory), With<Player>>,
    mut commands: Commands,
) {
    let (entity, inventory) = player.into_inner();
    if let Ok(InventorySlot(i)) = slots.get(activated.entity) {
        if let Some(Some(stack)) = inventory.slots().get(*i) {
            commands.trigger(UseItem {
                entity,
                item: stack.item.clone(),
            });
        }
    } else if let Ok(EquipButton(slot)) = equip_buttons.get(activated.entity) {
        commands.trigger(Unequip {
            entity,
            slot: *slot,
        });
    }
}

fn item_name(items: &Registry<ItemDef>, id: &ItemId) -> String {
    items.get(id).map_or_else(|| id.0.clone(), |d| d.name.clone())
}

fn refresh_slots(
    items: Res<Registry<ItemDef>>,
    player: Single<(&Inventory, &Equipment), With<Player>>,
    slots: Query<(Entity, &InventorySlot, &Children, Has<InteractionDisabled>)>,
    equip_buttons: Query<(Entity, &EquipButton, &Children, Has<InteractionDisabled>)>,
    mut labels: Query<&mut Text, With<ButtonLabel>>,
    mut commands: Commands,
) {
    let (inventory, equipment) = player.into_inner();

    let mut set = |children: &Children, value: String| {
        for child in children.iter() {
            if let Ok(mut text) = labels.get_mut(child) {
                if text.0 != value {
                    text.0 = value;
                }
                return;
            }
        }
    };
    let mut enable = |entity: Entity, enabled: bool, disabled_now: bool| {
        if enabled && disabled_now {
            commands.entity(entity).remove::<InteractionDisabled>();
        } else if !enabled && !disabled_now {
            commands.entity(entity).insert(InteractionDisabled);
        }
    };

    for (entity, InventorySlot(i), children, disabled) in &slots {
        let stack = inventory.slots().get(*i).and_then(Option::as_ref);
        let label = match stack {
            Some(s) if s.count > 1 => format!("{} x{}", item_name(&items, &s.item), s.count),
            Some(s) => item_name(&items, &s.item),
            None => String::new(),
        };
        set(children, label);
        enable(entity, stack.is_some(), disabled);
    }
    for (entity, EquipButton(slot), children, disabled) in &equip_buttons {
        let worn = equipment.get(*slot);
        let label = format!(
            "{}: {}",
            slot.label(),
            worn.map_or_else(|| "empty".to_string(), |id| item_name(&items, id))
        );
        set(children, label);
        enable(entity, worn.is_some(), disabled);
    }
}

fn refresh_stats(
    player: Single<(&Stats, &Health), With<Player>>,
    mut text: Single<&mut Text, With<StatsText>>,
) {
    let (stats, health) = player.into_inner();
    let value = format!(
        "Health   {:.0} / {:.0}\nAttack   {:.0}\nDefense  {:.0}\nSpeed    {:.2}",
        health.current,
        stats.get(Stat::MaxHealth),
        stats.get(Stat::Attack),
        stats.get(Stat::Defense),
        stats.get(Stat::MoveSpeed),
    );
    if text.0 != value {
        text.0 = value;
    }
}

fn refresh_details(
    items: Res<Registry<ItemDef>>,
    player: Single<(&Inventory, &Equipment), With<Player>>,
    slots: Query<(&InventorySlot, &Hovered)>,
    equip_buttons: Query<(&EquipButton, &Hovered)>,
    mut text: Single<&mut Text, With<DetailsText>>,
) {
    let (inventory, equipment) = player.into_inner();
    let hovered = slots
        .iter()
        .find(|(_, h)| h.get())
        .and_then(|(InventorySlot(i), _)| inventory.slots().get(*i)?.as_ref())
        .map(|s| &s.item)
        .or_else(|| {
            equip_buttons
                .iter()
                .find(|(_, h)| h.get())
                .and_then(|(EquipButton(slot), _)| equipment.get(*slot))
        });
    let Some(def) = hovered.and_then(|id| items.get(id)) else {
        return;
    };
    let value = describe(def);
    if text.0 != value {
        text.0 = value;
    }
}

/// An item's name, description and what it does, for the details box.
pub fn describe(def: &ItemDef) -> String {
    let mut out = format!("{}\n{}", def.name, def.description);
    if let Some(UseEffect::Heal(amount)) = def.on_use {
        out += &format!("\nUse: restores {amount:.0} health");
    }
    if let Some(equip) = &def.equip {
        let effects: Vec<String> = equip
            .modifiers
            .iter()
            .map(|m| {
                let stat = match m.stat {
                    Stat::MaxHealth => "Max health",
                    Stat::Attack => "Attack",
                    Stat::Defense => "Defense",
                    Stat::MoveSpeed => "Speed",
                };
                match m.kind {
                    ModifierKind::Flat => format!("{stat} {:+}", m.value),
                    ModifierKind::Percent => format!("{stat} {:+.0}%", m.value * 100.0),
                    ModifierKind::Multiply => format!("{stat} x{}", m.value),
                }
            })
            .collect();
        out += &format!("\n{}: {}", equip.slot.label(), effects.join(", "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::test_registry;

    #[test]
    fn describes_what_items_do() {
        let items = test_registry();
        let helm = describe(items.get(&ItemId::new("iron_helm")).unwrap());
        assert!(helm.contains("Head: Max health +20, Defense +10"), "{helm}");
        let boots = describe(items.get(&ItemId::new("swift_boots")).unwrap());
        assert!(boots.contains("Speed +25%"), "{boots}");
        let potion = describe(items.get(&ItemId::new("potion_small")).unwrap());
        assert!(potion.contains("restores 30 health"), "{potion}");
    }
}
