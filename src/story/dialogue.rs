//! Data-driven conversations (`assets/data/dialogue.ron`).
//!
//! A dialogue is a set of nodes, each a line of text and some choices. Where
//! a conversation starts is picked by condition (`entries`, first match), so
//! one NPC can greet, assign a quest, check on it and thank you. Choices can
//! be hidden by a condition, apply effects, and lead to another node or end
//! the conversation.
//!
//! Talking to an entity with a [`Talker`] sets [`ActiveDialogue`] and enters
//! `AppState::Dialogue`; the UI lives in `menus`.

use std::collections::HashSet;

use bevy::prelude::*;
use serde::Deserialize;

use crate::data::{Def, Registry};
use crate::game::AppState;
use crate::interaction::Interact;
use crate::inventory::Inventory;

use super::{Condition, Effect, Facts, QuestLog, WorldFlags, apply_effects};

pub(super) fn plugin(app: &mut App) {
    app.add_observer(start_talking)
        .add_systems(OnExit(AppState::Dialogue), |mut commands: Commands| {
            commands.remove_resource::<ActiveDialogue>();
        });
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct DialogueId(pub String);

impl DialogueId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub when: Option<Condition>,
    pub node: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChoiceDef {
    pub text: String,
    /// Hidden unless this holds.
    #[serde(default)]
    pub when: Option<Condition>,
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// The node to go to; `None` ends the conversation.
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NodeDef {
    pub id: String,
    /// May use `{flag}` placeholders.
    pub text: String,
    /// No choices means a single "Leave" that ends the conversation.
    #[serde(default)]
    pub choices: Vec<ChoiceDef>,
}

#[derive(Debug, Clone, Deserialize, TypePath)]
pub struct DialogueDef {
    pub id: DialogueId,
    pub speaker: String,
    pub entries: Vec<Entry>,
    pub nodes: Vec<NodeDef>,
}

impl DialogueDef {
    pub fn node(&self, id: &str) -> Option<&NodeDef> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Where a conversation starts right now: the first entry that holds.
    pub fn entry(&self, facts: &Facts) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| facts.check_opt(e.when.as_ref()))
            .map(|e| e.node.as_str())
    }
}

/// Indices of the choices on `node` that can be picked right now.
pub fn visible_choices(node: &NodeDef, facts: &Facts) -> Vec<usize> {
    node.choices
        .iter()
        .enumerate()
        .filter(|(_, c)| facts.check_opt(c.when.as_ref()))
        .map(|(i, _)| i)
        .collect()
}

impl Def for DialogueDef {
    type Id = DialogueId;
    const KIND: &'static str = "dialogue";

    fn id(&self) -> &DialogueId {
        &self.id
    }

    fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if !ids.insert(node.id.as_str()) {
                return Err(format!("duplicate node {:?}", node.id));
            }
        }
        if self.entries.is_empty() {
            return Err("needs at least one entry".into());
        }
        let targets = self
            .entries
            .iter()
            .map(|e| &e.node)
            .chain(self.nodes.iter().flat_map(|n| n.choices.iter().filter_map(|c| c.next.as_ref())));
        for target in targets {
            if !ids.contains(target.as_str()) {
                return Err(format!("refers to missing node {target:?}"));
            }
        }
        Ok(())
    }
}

/// Makes an entity someone to talk to.
#[derive(Component, Debug, Clone)]
pub struct Talker {
    pub dialogue: DialogueId,
}

/// The conversation in progress, while in `AppState::Dialogue`.
#[derive(Resource, Debug, Clone)]
pub struct ActiveDialogue {
    pub dialogue: DialogueId,
    pub node: String,
    /// Who is talking (effects apply to them).
    pub actor: Entity,
}

fn start_talking(
    interact: On<Interact>,
    talkers: Query<&Talker>,
    dialogues: Res<Registry<DialogueDef>>,
    flags: Res<WorldFlags>,
    quests: Res<QuestLog>,
    inventories: Query<&Inventory>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
) {
    let Ok(talker) = talkers.get(interact.entity) else {
        return;
    };
    let Some(def) = dialogues.get(&talker.dialogue) else {
        warn!("unknown dialogue {:?}", talker.dialogue);
        return;
    };
    let facts = Facts {
        flags: &flags,
        quests: &quests,
        inventory: inventories.get(interact.actor).ok(),
    };
    let Some(node) = def.entry(&facts) else {
        return;
    };
    commands.insert_resource(ActiveDialogue {
        dialogue: talker.dialogue.clone(),
        node: node.to_string(),
        actor: interact.actor,
    });
    next.set(AppState::Dialogue);
}

/// Picks choice `index` (into the node's full choice list) of the active
/// dialogue: applies its effects, then moves on or ends the conversation.
/// Ignores choices that aren't currently visible.
pub fn choose(world: &mut World, index: usize) {
    let Some(active) = world.get_resource::<ActiveDialogue>().cloned() else {
        return;
    };
    let Some(choice) = picked_choice(world, &active, index) else {
        return;
    };
    apply_effects(world, active.actor, &choice.effects);
    match choice.next {
        Some(next) => world.resource_mut::<ActiveDialogue>().node = next,
        None => world
            .resource_mut::<NextState<AppState>>()
            .set(AppState::Playing),
    }
}

/// Ends the active conversation (the node had no choices).
pub fn leave(world: &mut World) {
    world
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
}

fn picked_choice(world: &World, active: &ActiveDialogue, index: usize) -> Option<ChoiceDef> {
    let def = world
        .resource::<Registry<DialogueDef>>()
        .get(&active.dialogue)?;
    let node = def.node(&active.node)?;
    let facts = Facts {
        flags: world.resource::<WorldFlags>(),
        quests: world.resource::<QuestLog>(),
        inventory: world.get::<Inventory>(active.actor),
    };
    visible_choices(node, &facts)
        .contains(&index)
        .then(|| node.choices[index].clone())
}

/// The game's real dialogue data, for tests that need a registry.
#[cfg(test)]
pub fn test_registry() -> Registry<DialogueDef> {
    let defs: Vec<DialogueDef> =
        ron::from_str(include_str!("../../assets/data/dialogue.ron")).unwrap();
    Registry::from_defs(defs).unwrap()
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;
    use crate::player::Player;
    use crate::story::quests::{QuestId, QuestProgress};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((StatesPlugin, super::super::runtime))
            .init_state::<AppState>()
            .insert_resource(test_registry())
            .insert_resource(super::super::quests::test_registry())
            .insert_resource(crate::items::test_registry());
        app
    }

    fn setup(app: &mut App) -> (Entity, Entity) {
        let player = app
            .world_mut()
            .spawn((Player, Inventory::with_capacity(8)))
            .id();
        let hunter = app
            .world_mut()
            .spawn(Talker {
                dialogue: DialogueId::new("hunter"),
            })
            .id();
        (player, hunter)
    }

    fn talk(app: &mut App, player: Entity, hunter: Entity) {
        app.world_mut().trigger(Interact {
            entity: hunter,
            actor: player,
        });
        app.update();
    }

    fn node(app: &App) -> Option<String> {
        app.world().get_resource::<ActiveDialogue>().map(|a| a.node.clone())
    }

    fn state(app: &App) -> AppState {
        *app.world().resource::<State<AppState>>().get()
    }

    fn choose_text(app: &mut App, text: &str) {
        let active = app.world().resource::<ActiveDialogue>().clone();
        let defs = app.world().resource::<Registry<DialogueDef>>();
        let index = defs
            .get(&active.dialogue)
            .and_then(|d| d.node(&active.node))
            .and_then(|n| n.choices.iter().position(|c| c.text == text))
            .unwrap_or_else(|| panic!("no choice {text:?} on {:?}", active.node));
        choose(app.world_mut(), index);
        app.update();
    }

    fn quest(app: &App) -> Option<QuestProgress> {
        app.world()
            .resource::<QuestLog>()
            .get(&QuestId::new("wolf_trouble"))
    }

    #[test]
    fn the_hunter_gives_the_quest_then_rewards_it() {
        let mut app = app();
        let (player, hunter) = setup(&mut app);

        talk(&mut app, player, hunter);
        assert_eq!(state(&app), AppState::Dialogue);
        assert_eq!(node(&app).as_deref(), Some("intro"));

        choose_text(&mut app, "I'll deal with them.");
        assert_eq!(quest(&app), Some(QuestProgress::Active { stage: 0 }));
        choose_text(&mut app, "I'll be back.");
        assert_eq!(state(&app), AppState::Playing, "conversation ended");
        assert!(app.world().get_resource::<ActiveDialogue>().is_none());

        // Talking again before the job is done.
        talk(&mut app, player, hunter);
        assert_eq!(node(&app).as_deref(), Some("waiting"));
        choose_text(&mut app, "On it.");

        // Both wolves dead: the quest moves on and the hunter notices.
        app.world_mut().resource_mut::<WorldFlags>().set("killed.wolf", 2);
        app.update();
        talk(&mut app, player, hunter);
        assert_eq!(node(&app).as_deref(), Some("report"));
        choose_text(&mut app, "Both wolves are dead.");
        app.update();
        assert_eq!(quest(&app), Some(QuestProgress::Completed));
        let potions = app
            .world()
            .get::<Inventory>(player)
            .unwrap()
            .count(&crate::items::ItemId::new("potion_small"));
        assert_eq!(potions, 3);

        choose_text(&mut app, "Thanks.");
        talk(&mut app, player, hunter);
        assert_eq!(node(&app).as_deref(), Some("thanks"));
    }

    #[test]
    fn gated_choices_are_hidden_until_their_condition_holds() {
        let dialogues = test_registry();
        let report = dialogues
            .get(&DialogueId::new("hunter"))
            .unwrap()
            .node("report")
            .unwrap();
        let quests = QuestLog::default();
        let mut flags = WorldFlags::default();
        let visible = |flags: &WorldFlags| {
            visible_choices(
                report,
                &Facts {
                    flags,
                    quests: &quests,
                    inventory: None,
                },
            )
        };

        assert!(visible(&flags).is_empty(), "can't claim the wolves are dead yet");
        flags.set("killed.wolf", 2);
        assert_eq!(visible(&flags), vec![0]);
    }

    #[test]
    fn broken_node_links_are_rejected() {
        let bad: Vec<DialogueDef> = ron::from_str(
            r#"[(id: "x", speaker: "X", entries: [(node: "a")],
                 nodes: [(id: "a", text: "hi", choices: [(text: "go", next: Some("nowhere"))])])]"#,
        )
        .unwrap();
        assert!(Registry::from_defs(bad).is_err());
    }
}
