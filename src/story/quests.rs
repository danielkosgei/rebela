//! Data-driven quests (`assets/data/quests.ron`).
//!
//! A quest is an ordered list of stages. The current stage completes as soon
//! as its condition holds; its effects (rewards, flags, the next quest...)
//! are applied and the quest moves on, finishing after the last stage.
//! Progress lives in the saved [`QuestLog`].

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::data::{Def, Registry};
use crate::hud::Notify;
use crate::inventory::Inventory;
use crate::player::Player;

use super::{Condition, Effect, Facts, WorldFlags, apply_effects, render_text};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        advance_quests.run_if(resource_exists::<Registry<QuestDef>>),
    );
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct QuestId(pub String);

impl QuestId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StageDef {
    /// Shown in the quest tracker; may use `{flag}` placeholders.
    pub description: String,
    pub complete_when: Condition,
    #[serde(default)]
    pub on_complete: Vec<Effect>,
}

#[derive(Debug, Clone, Deserialize, TypePath)]
pub struct QuestDef {
    pub id: QuestId,
    pub name: String,
    pub stages: Vec<StageDef>,
}

impl Def for QuestDef {
    type Id = QuestId;
    const KIND: &'static str = "quest";

    fn id(&self) -> &QuestId {
        &self.id
    }

    fn validate(&self) -> Result<(), String> {
        if self.stages.is_empty() {
            return Err("a quest needs at least one stage".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestProgress {
    Active { stage: usize },
    Completed,
}

/// Every started quest and how far along it is. Saved.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct QuestLog(BTreeMap<QuestId, QuestProgress>);

impl QuestLog {
    pub fn get(&self, quest: &QuestId) -> Option<QuestProgress> {
        self.0.get(quest).copied()
    }

    /// Starts `quest` at its first stage. False if it was already started.
    pub fn start(&mut self, quest: &QuestId) -> bool {
        if self.0.contains_key(quest) {
            return false;
        }
        self.0.insert(quest.clone(), QuestProgress::Active { stage: 0 });
        true
    }

    /// Active quests and their current stage, in id order.
    pub fn active(&self) -> impl Iterator<Item = (&QuestId, usize)> {
        self.0.iter().filter_map(|(id, p)| match p {
            QuestProgress::Active { stage } => Some((id, *stage)),
            QuestProgress::Completed => None,
        })
    }
}

/// The tracker line for an active quest's current stage.
pub fn stage_text(def: &QuestDef, stage: usize, flags: &WorldFlags) -> String {
    def.stages
        .get(stage)
        .map_or_else(String::new, |s| render_text(&s.description, flags))
}

/// Completes every active stage whose condition holds, applying its effects.
/// Repeats so a quest can move through several already-met stages at once.
fn advance_quests(world: &mut World) {
    for _ in 0..16 {
        let Some((player, quest, stage, effects, finished, name)) = next_completion(world) else {
            return;
        };
        world.resource_mut::<QuestLog>().0.insert(
            quest,
            if finished {
                QuestProgress::Completed
            } else {
                QuestProgress::Active { stage: stage + 1 }
            },
        );
        if let Some(player) = player {
            apply_effects(world, player, &effects);
        }
        if finished {
            world.trigger(Notify(format!("Quest complete: {name}")));
        }
    }
    warn!("quests kept advancing for 16 steps in one frame; stopping");
}

type Completion = (Option<Entity>, QuestId, usize, Vec<Effect>, bool, String);

fn next_completion(world: &mut World) -> Option<Completion> {
    let player = world
        .query_filtered::<Entity, With<Player>>()
        .iter(world)
        .next();
    let quests = world.resource::<Registry<QuestDef>>();
    let log = world.resource::<QuestLog>();
    let facts = Facts {
        flags: world.resource::<WorldFlags>(),
        quests: log,
        inventory: player.and_then(|p| world.get::<Inventory>(p)),
    };
    log.active().find_map(|(id, stage)| {
        let def = quests.get(id)?;
        let current = def.stages.get(stage)?;
        facts.check(&current.complete_when).then(|| {
            (
                player,
                id.clone(),
                stage,
                current.on_complete.clone(),
                stage + 1 >= def.stages.len(),
                def.name.clone(),
            )
        })
    })
}

/// The game's real quest data, for tests that need a registry.
#[cfg(test)]
pub fn test_registry() -> Registry<QuestDef> {
    let defs: Vec<QuestDef> = ron::from_str(include_str!("../../assets/data/quests.ron")).unwrap();
    Registry::from_defs(defs).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ItemId;
    use crate::save::{SaveId, capture, restore};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(super::super::runtime)
            .insert_resource(test_registry())
            .insert_resource(super::super::dialogue::test_registry())
            .insert_resource(crate::items::test_registry());
        app
    }

    fn player(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((Player, SaveId::new("player"), Inventory::with_capacity(8)))
            .id()
    }

    fn wolf_trouble() -> QuestId {
        QuestId::new("wolf_trouble")
    }

    fn progress(app: &App) -> Option<QuestProgress> {
        app.world().resource::<QuestLog>().get(&wolf_trouble())
    }

    #[test]
    fn a_quest_advances_through_its_stages_and_pays_out() {
        let mut app = app();
        let player = player(&mut app);
        app.world_mut().resource_mut::<QuestLog>().start(&wolf_trouble());
        app.update();
        assert_eq!(progress(&app), Some(QuestProgress::Active { stage: 0 }));

        app.world_mut().resource_mut::<WorldFlags>().add("killed.wolf", 2);
        app.update();
        assert_eq!(progress(&app), Some(QuestProgress::Active { stage: 1 }));

        app.world_mut().resource_mut::<WorldFlags>().set("wolf_trouble.reported", 1);
        app.update();
        assert_eq!(progress(&app), Some(QuestProgress::Completed));
        let inventory = app.world().get::<Inventory>(player).unwrap();
        assert_eq!(inventory.count(&ItemId::new("potion_small")), 3, "reward");
    }

    #[test]
    fn already_met_stages_complete_in_one_go() {
        let mut app = app();
        player(&mut app);
        {
            let mut flags = app.world_mut().resource_mut::<WorldFlags>();
            flags.set("killed.wolf", 2);
            flags.set("wolf_trouble.reported", 1);
        }
        app.world_mut().resource_mut::<QuestLog>().start(&wolf_trouble());
        app.update();
        assert_eq!(progress(&app), Some(QuestProgress::Completed));
    }

    #[test]
    fn quests_that_were_not_started_do_not_progress() {
        let mut app = app();
        player(&mut app);
        app.world_mut().resource_mut::<WorldFlags>().add("killed.wolf", 2);
        app.update();
        assert_eq!(progress(&app), None);
    }

    #[test]
    fn quest_progress_and_flags_survive_save_and_load() {
        let mut app = app();
        player(&mut app);
        app.world_mut().resource_mut::<QuestLog>().start(&wolf_trouble());
        app.world_mut().resource_mut::<WorldFlags>().add("killed.wolf", 2);
        app.update();
        let file = capture(app.world_mut()).unwrap();

        let mut fresh = self::app();
        player(&mut fresh);
        restore(fresh.world_mut(), &file).unwrap();
        assert_eq!(progress(&fresh), Some(QuestProgress::Active { stage: 1 }));
        assert_eq!(fresh.world().resource::<WorldFlags>().get("killed.wolf"), 2);
    }

    #[test]
    fn stage_text_shows_live_counts() {
        let quests = test_registry();
        let def = quests.get(&wolf_trouble()).unwrap();
        let mut flags = WorldFlags::default();
        flags.set("killed.wolf", 1);
        assert!(stage_text(def, 0, &flags).contains("(1/2)"));
    }
}
