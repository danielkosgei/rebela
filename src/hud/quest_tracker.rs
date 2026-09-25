//! Active quests and their current objective, top right.

use bevy::prelude::*;

use crate::data::Registry;
use crate::game::GameSet;
use crate::story::quests::stage_text;
use crate::story::{QuestDef, QuestLog, WorldFlags};
use crate::ui::{self, theme};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_tracker).add_systems(
        Update,
        update_tracker.in_set(GameSet::Presentation),
    );
}

#[derive(Component)]
struct Tracker;

fn spawn_tracker(mut commands: Commands) {
    commands.spawn((
        Tracker,
        ui::text("", theme::BODY_SIZE, theme::TEXT),
        TextShadow::default(),
        TextLayout::justify(Justify::Right),
        Node {
            position_type: PositionType::Absolute,
            right: px(24.0),
            top: px(24.0),
            max_width: px(380.0),
            ..default()
        },
    ));
}

fn update_tracker(
    log: Res<QuestLog>,
    flags: Res<WorldFlags>,
    quests: Option<Res<Registry<QuestDef>>>,
    mut text: Single<&mut Text, With<Tracker>>,
) {
    let Some(quests) = quests else { return };
    let value = log
        .active()
        .filter_map(|(id, stage)| {
            let def = quests.get(id)?;
            Some(format!("{}\n{}", def.name, stage_text(def, stage, &flags)))
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.0 != value {
        text.0 = value;
    }
}
