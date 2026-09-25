//! Story state and content: world flags, conditions and effects, quests and
//! dialogue.
//!
//! - [`WorldFlags`]: named integers recording what has happened
//!   (`killed.wolf = 2`, `wolf_trouble.reported = 1`). Saved.
//! - [`Condition`] / [`Effect`]: one vocabulary for "is this true?" and "make
//!   this happen", shared by dialogue and quests so content can combine them.
//! - [`quests`]: data-driven quests whose stages complete on conditions.
//! - [`dialogue`]: data-driven conversations with conditional lines and
//!   choices, started by talking to an NPC with a [`Talker`].
//!
//! Text in dialogue and quest stages can show flags: `{killed.wolf}` becomes
//! the flag's current value.

mod conditions;
pub mod dialogue;
pub mod quests;

pub use conditions::{Condition, Effect, Facts, apply_effects};
pub use dialogue::{ActiveDialogue, DialogueDef, Talker};
pub use quests::{QuestDef, QuestLog};

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::data::{DefPlugin, Registry};
use crate::game::AppState;
use crate::items::ItemDef;
use crate::save::PersistAppExt;

pub struct StoryPlugin;

impl Plugin for StoryPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            DefPlugin::<QuestDef>::new("data/quests.ron"),
            DefPlugin::<DialogueDef>::new("data/dialogue.ron"),
            runtime,
        ))
        .add_systems(OnExit(AppState::Loading), check_references);
    }
}

/// Everything except loading the definitions, so tests can supply their own.
pub fn runtime(app: &mut App) {
    app.persist_resource::<WorldFlags>("flags")
        .persist_resource::<QuestLog>("quests")
        .add_plugins((quests::plugin, dialogue::plugin));
}

/// Named integer facts about the world. Missing flags read as 0.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorldFlags(BTreeMap<String, i32>);

impl WorldFlags {
    pub fn get(&self, name: &str) -> i32 {
        self.0.get(name).copied().unwrap_or(0)
    }

    pub fn set(&mut self, name: impl Into<String>, value: i32) {
        self.0.insert(name.into(), value);
    }

    pub fn add(&mut self, name: impl Into<String>, delta: i32) {
        *self.0.entry(name.into()).or_insert(0) += delta;
    }
}

/// Replaces `{flag.name}` with the flag's value. Unclosed braces are kept.
pub fn render_text(text: &str, flags: &WorldFlags) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                out.push_str(&flags.get(&after[..close]).to_string());
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn check_references(
    quests: Res<Registry<QuestDef>>,
    dialogues: Res<Registry<DialogueDef>>,
    items: Res<Registry<ItemDef>>,
) {
    let problems = reference_errors(&quests, &dialogues, &items);
    if !problems.is_empty() {
        panic!("invalid story data:\n{}", problems.join("\n"));
    }
}

/// Items and quests named by quest and dialogue content that don't exist.
pub fn reference_errors(
    quests: &Registry<QuestDef>,
    dialogues: &Registry<DialogueDef>,
    items: &Registry<ItemDef>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let mut check = |owner: String, conditions: Vec<&Condition>, effects: Vec<&Effect>| {
        let mut refs = conditions::Refs::default();
        for c in conditions {
            refs.condition(c);
        }
        for e in effects {
            refs.effect(e);
        }
        for item in refs.items {
            if items.get(&item).is_none() {
                problems.push(format!("{owner}: unknown item {item:?}"));
            }
        }
        for quest in refs.quests {
            if quests.get(&quest).is_none() {
                problems.push(format!("{owner}: unknown quest {quest:?}"));
            }
        }
    };

    for quest in quests.iter() {
        for (i, stage) in quest.stages.iter().enumerate() {
            check(
                format!("quest {:?} stage {i}", quest.id),
                vec![&stage.complete_when],
                stage.on_complete.iter().collect(),
            );
        }
    }
    for dialogue in dialogues.iter() {
        for entry in &dialogue.entries {
            check(
                format!("dialogue {:?} entry", dialogue.id),
                entry.when.iter().collect(),
                vec![],
            );
        }
        for node in &dialogue.nodes {
            for choice in &node.choices {
                check(
                    format!("dialogue {:?} node {:?}", dialogue.id, node.id),
                    choice.when.iter().collect(),
                    choice.effects.iter().collect(),
                );
            }
        }
    }
    problems.sort();
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_flags_read_as_zero_and_add_up() {
        let mut flags = WorldFlags::default();
        assert_eq!(flags.get("killed.wolf"), 0);
        flags.add("killed.wolf", 1);
        flags.add("killed.wolf", 1);
        assert_eq!(flags.get("killed.wolf"), 2);
        flags.set("killed.wolf", 0);
        assert_eq!(flags.get("killed.wolf"), 0);
    }

    #[test]
    fn text_shows_flag_values() {
        let mut flags = WorldFlags::default();
        flags.set("killed.wolf", 1);
        assert_eq!(render_text("Wolves ({killed.wolf}/2)", &flags), "Wolves (1/2)");
        assert_eq!(render_text("{unset} left", &flags), "0 left");
        assert_eq!(render_text("no flags", &flags), "no flags");
        assert_eq!(render_text("broken {brace", &flags), "broken {brace");
    }

    #[test]
    fn game_story_data_refers_to_real_items_and_quests() {
        let problems = reference_errors(
            &quests::test_registry(),
            &dialogue::test_registry(),
            &crate::items::test_registry(),
        );
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
