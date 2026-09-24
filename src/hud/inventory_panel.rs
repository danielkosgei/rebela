//! Placeholder inventory panel (I): lists the bag, what's worn and the
//! player's stats, with dev hotkeys to use and unequip items. Step 9 replaces
//! this with real UI on top of the same `UseItem` / `Unequip` events.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::combat::Health;
use crate::data::Registry;
use crate::game::{AppState, GameSet};
use crate::inventory::{Equipment, Inventory, Unequip, UseItem};
use crate::items::{EquipSlot, ItemDef};
use crate::player::Player;
use crate::stats::{Stat, Stats};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<PanelOpen>()
        .add_systems(Startup, spawn_panel)
        .add_systems(Update, (toggle_panel, panel_hotkeys).in_set(GameSet::Input))
        .add_systems(Update, update_panel.in_set(GameSet::Presentation))
        .add_systems(OnExit(AppState::Playing), close_panel);
}

#[derive(Resource, Default)]
struct PanelOpen(bool);

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct PanelText;

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

fn spawn_panel(mut commands: Commands) {
    commands.spawn((
        Panel,
        Node {
            position_type: PositionType::Absolute,
            right: px(24.0),
            top: px(24.0),
            padding: UiRect::all(px(16.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.8)),
        Visibility::Hidden,
        children![(
            PanelText,
            Text::default(),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::WHITE),
        )],
    ));
}

fn toggle_panel(
    keys: Res<ButtonInput<KeyCode>>,
    mut open: ResMut<PanelOpen>,
    panel: Single<&mut Visibility, With<Panel>>,
) {
    if keys.just_pressed(KeyCode::KeyI) {
        open.0 = !open.0;
    }
    let mut visibility = panel.into_inner();
    visibility.set_if_neq(if open.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

fn close_panel(mut open: ResMut<PanelOpen>) {
    open.0 = false;
}

fn panel_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    open: Res<PanelOpen>,
    player: Single<(Entity, &Inventory), With<Player>>,
    mut commands: Commands,
) {
    if !open.0 {
        return;
    }
    let (entity, inventory) = player.into_inner();
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    for (i, key) in DIGITS.iter().enumerate() {
        if !keys.just_pressed(*key) {
            continue;
        }
        if shift {
            if let Some(&slot) = EquipSlot::ALL.get(i) {
                commands.trigger(Unequip { entity, slot });
            }
        } else if let Some(Some(stack)) = inventory.slots().get(i) {
            commands.trigger(UseItem {
                entity,
                item: stack.item.clone(),
            });
        }
    }
}

fn update_panel(
    open: Res<PanelOpen>,
    items: Res<Registry<ItemDef>>,
    player: Single<(&Inventory, &Equipment, &Stats, &Health), With<Player>>,
    mut text: Single<&mut Text, With<PanelText>>,
) {
    if !open.0 {
        return;
    }
    let (inventory, equipment, stats, health) = player.into_inner();
    let name = |id: &crate::items::ItemId| {
        items
            .get(id)
            .map_or_else(|| id.0.clone(), |d| d.name.clone())
    };

    let mut out = String::from("Inventory\n");
    for (i, slot) in inventory.slots().iter().enumerate() {
        match slot {
            Some(stack) if stack.count > 1 => {
                out += &format!("{}. {} x{}\n", i + 1, name(&stack.item), stack.count)
            }
            Some(stack) => out += &format!("{}. {}\n", i + 1, name(&stack.item)),
            None => {}
        }
    }
    if inventory.is_empty() {
        out += "(empty)\n";
    }
    out += "\nEquipped\n";
    for (i, slot) in EquipSlot::ALL.iter().enumerate() {
        let worn = equipment.get(*slot).map_or_else(|| "-".to_string(), name);
        out += &format!("{}. {}: {}\n", i + 1, slot.label(), worn);
    }
    out += &format!(
        "\nHP {:.0}/{:.0}   ATK {:.0}   DEF {:.0}   SPD {:.2}\n",
        health.current,
        stats.get(Stat::MaxHealth),
        stats.get(Stat::Attack),
        stats.get(Stat::Defense),
        stats.get(Stat::MoveSpeed),
    );
    out += "\n[1-9] use / equip   [Shift+1-5] unequip";

    if text.0 != out {
        text.0 = out;
    }
}
