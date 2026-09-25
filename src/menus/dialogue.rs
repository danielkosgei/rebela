//! The conversation panel: speaker, line and a button per available choice.
//! Rebuilt whenever the conversation moves to another node.

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};

use crate::data::Registry;
use crate::game::AppState;
use crate::inventory::Inventory;
use crate::story::dialogue::{self, visible_choices};
use crate::story::{ActiveDialogue, DialogueDef, Facts, QuestLog, WorldFlags, render_text};
use crate::ui::{self, theme};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::Dialogue), spawn_dialogue_screen)
        .add_systems(
            Update,
            show_node
                .run_if(in_state(AppState::Dialogue))
                .run_if(resource_exists_and_changed::<ActiveDialogue>),
        );
}

#[derive(Component)]
struct DialoguePanel;

fn spawn_dialogue_screen(mut commands: Commands) {
    commands.spawn((
        Name::new("Dialogue"),
        DespawnOnExit(AppState::Dialogue),
        GlobalZIndex(10),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.0),
            height: percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::FlexEnd,
            padding: UiRect::bottom(px(40.0)),
            ..default()
        },
        children![(DialoguePanel, ui::panel_width(px(760.0)))],
    ));
}

fn show_node(
    active: Res<ActiveDialogue>,
    dialogues: Res<Registry<DialogueDef>>,
    flags: Res<WorldFlags>,
    quests: Res<QuestLog>,
    inventories: Query<&Inventory>,
    panel: Single<Entity, With<DialoguePanel>>,
    mut commands: Commands,
) {
    let Some(def) = dialogues.get(&active.dialogue) else {
        return;
    };
    let Some(node) = def.node(&active.node) else {
        return;
    };
    let facts = Facts {
        flags: &flags,
        quests: &quests,
        inventory: inventories.get(active.actor).ok(),
    };

    let panel = *panel;
    commands.entity(panel).despawn_related::<Children>();
    commands.entity(panel).with_children(|panel| {
        panel.spawn(ui::heading(def.speaker.clone()));
        panel.spawn(ui::body(render_text(&node.text, &flags)));

        let choices = visible_choices(node, &facts);
        if choices.is_empty() {
            panel.spawn((
                ui::button("Leave"),
                observe(|_: On<Activate>, mut commands: Commands| {
                    commands.queue(dialogue::leave);
                }),
            ));
        }
        for (n, index) in choices.into_iter().enumerate() {
            let label = format!("{}. {}", n + 1, node.choices[index].text);
            // `index` is into the node's full choice list; hidden ones are skipped.
            panel.spawn((
                ui::button_frame(percent(100.0)),
                children![(ui::ButtonLabel, ui::text(label, theme::BODY_SIZE, theme::TEXT))],
                observe(move |_: On<Activate>, mut commands: Commands| {
                    commands.queue(move |world: &mut World| dialogue::choose(world, index));
                }),
            ));
        }
    });
}
