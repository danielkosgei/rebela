use bevy::prelude::*;
use serde::Deserialize;

use crate::data::Registry;
use crate::hud::Notify;
use crate::inventory::{Inventory, pickup};
use crate::items::{ItemDef, ItemId};
use crate::save::{SaveId, SaveTransform};

use super::quests::{QuestDef, QuestId, QuestLog, QuestProgress};
use super::WorldFlags;

/// Something that is true or false about the game right now.
///
/// In RON: `Flag("killed.wolf", Ge, 2)`, `HasItem("wolf_pelt", 3)`,
/// `Quest("wolf_trouble", AtStage(1))`, `All([...])`, `Any([...])`,
/// `Not(...)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum Condition {
    Flag(String, Cmp, i32),
    HasItem(ItemId, u32),
    Quest(QuestId, QuestCheck),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Cmp {
    fn holds(self, a: i32, b: i32) -> bool {
        match self {
            Cmp::Eq => a == b,
            Cmp::Ne => a != b,
            Cmp::Lt => a < b,
            Cmp::Le => a <= b,
            Cmp::Gt => a > b,
            Cmp::Ge => a >= b,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum QuestCheck {
    NotStarted,
    /// Started and not finished, at any stage.
    Active,
    /// Started, not finished, and on this stage (0-based).
    AtStage(usize),
    Completed,
}

/// Something content can make happen.
///
/// In RON: `SetFlag("door.unlocked", 1)`, `AddFlag("rep", 5)`,
/// `GiveItem("potion_small", 2)`, `TakeItem("wolf_pelt", 3)`,
/// `StartQuest("wolf_trouble")`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum Effect {
    SetFlag(String, i32),
    AddFlag(String, i32),
    GiveItem(ItemId, u32),
    TakeItem(ItemId, u32),
    StartQuest(QuestId),
}

/// What conditions are checked against.
pub struct Facts<'a> {
    pub flags: &'a WorldFlags,
    pub quests: &'a QuestLog,
    /// The inventory of whoever the condition is about (usually the player).
    pub inventory: Option<&'a Inventory>,
}

impl Facts<'_> {
    pub fn check(&self, condition: &Condition) -> bool {
        match condition {
            Condition::Flag(name, cmp, value) => cmp.holds(self.flags.get(name), *value),
            Condition::HasItem(item, count) => {
                self.inventory.is_some_and(|inv| inv.count(item) >= *count)
            }
            Condition::Quest(quest, check) => {
                let progress = self.quests.get(quest);
                match check {
                    QuestCheck::NotStarted => progress.is_none(),
                    QuestCheck::Active => matches!(progress, Some(QuestProgress::Active { .. })),
                    QuestCheck::AtStage(stage) => {
                        progress == Some(QuestProgress::Active { stage: *stage })
                    }
                    QuestCheck::Completed => progress == Some(QuestProgress::Completed),
                }
            }
            Condition::All(all) => all.iter().all(|c| self.check(c)),
            Condition::Any(any) => any.iter().any(|c| self.check(c)),
            Condition::Not(inner) => !self.check(inner),
        }
    }

    pub fn check_opt(&self, condition: Option<&Condition>) -> bool {
        condition.is_none_or(|c| self.check(c))
    }
}

/// Applies `effects` on behalf of `actor` (whose inventory items go to).
/// Items that don't fit are dropped at the actor's feet as pickups.
pub fn apply_effects(world: &mut World, actor: Entity, effects: &[Effect]) {
    for effect in effects {
        match effect {
            Effect::SetFlag(name, value) => world.resource_mut::<WorldFlags>().set(name, *value),
            Effect::AddFlag(name, delta) => world.resource_mut::<WorldFlags>().add(name, *delta),
            Effect::GiveItem(item, count) => give_item(world, actor, item, *count),
            Effect::TakeItem(item, count) => {
                if let Some(mut inventory) = world.get_mut::<Inventory>(actor)
                    && !inventory.remove(item, *count)
                {
                    warn!("TakeItem: actor lacks {count} x {item:?}");
                }
            }
            Effect::StartQuest(quest) => {
                if world.resource_mut::<QuestLog>().start(quest) {
                    let name = world
                        .get_resource::<Registry<QuestDef>>()
                        .and_then(|q| q.get(quest).map(|d| d.name.clone()))
                        .unwrap_or_else(|| quest.0.clone());
                    world.trigger(Notify(format!("Quest started: {name}")));
                }
            }
        }
    }
}

fn give_item(world: &mut World, actor: Entity, item: &ItemId, count: u32) {
    let (name, max_stack) = world
        .get_resource::<Registry<ItemDef>>()
        .and_then(|items| items.get(item))
        .map_or((item.0.clone(), 1), |d| (d.name.clone(), d.max_stack));
    let left = match world.get_mut::<Inventory>(actor) {
        Some(mut inventory) => inventory.add(item, count, max_stack),
        None => count,
    };
    if left < count {
        let got = count - left;
        let label = if got == 1 { name.clone() } else { format!("{name} x{got}") };
        world.trigger(Notify(format!("Received {label}")));
    }
    if left > 0 {
        // No room: put the rest on the ground rather than losing it.
        let at = world
            .get::<Transform>(actor)
            .map_or(Vec3::ZERO, |t| t.translation - Vec3::Y * 0.7);
        world.spawn((
            pickup(SaveId::unique("drop"), &name, item.clone(), left),
            SaveTransform,
            Transform::from_translation(at),
        ));
        world.trigger(Notify(format!("Inventory full: {name} dropped")));
    }
}

/// Every item and quest named by some content, for reference checks.
#[derive(Default)]
pub(super) struct Refs {
    pub items: Vec<ItemId>,
    pub quests: Vec<QuestId>,
}

impl Refs {
    pub fn condition(&mut self, condition: &Condition) {
        match condition {
            Condition::Flag(..) => {}
            Condition::HasItem(item, _) => self.items.push(item.clone()),
            Condition::Quest(quest, _) => self.quests.push(quest.clone()),
            Condition::All(list) | Condition::Any(list) => {
                list.iter().for_each(|c| self.condition(c))
            }
            Condition::Not(inner) => self.condition(inner),
        }
    }

    pub fn effect(&mut self, effect: &Effect) {
        match effect {
            Effect::SetFlag(..) | Effect::AddFlag(..) => {}
            Effect::GiveItem(item, _) | Effect::TakeItem(item, _) => self.items.push(item.clone()),
            Effect::StartQuest(quest) => self.quests.push(quest.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cond(ron: &str) -> Condition {
        ron::from_str(ron).unwrap()
    }

    #[test]
    fn conditions_read_flags_items_and_quests() {
        let mut flags = WorldFlags::default();
        flags.set("killed.wolf", 2);
        let mut quests = QuestLog::default();
        quests.start(&QuestId::new("wolf_trouble"));
        let mut inventory = Inventory::with_capacity(4);
        inventory.add(&ItemId::new("wolf_pelt"), 3, 10);
        let facts = Facts {
            flags: &flags,
            quests: &quests,
            inventory: Some(&inventory),
        };

        assert!(facts.check(&cond(r#"Flag("killed.wolf", Ge, 2)"#)));
        assert!(!facts.check(&cond(r#"Flag("killed.wolf", Gt, 2)"#)));
        assert!(facts.check(&cond(r#"Flag("never.set", Eq, 0)"#)));
        assert!(facts.check(&cond(r#"HasItem("wolf_pelt", 3)"#)));
        assert!(!facts.check(&cond(r#"HasItem("wolf_pelt", 4)"#)));
        assert!(facts.check(&cond(r#"Quest("wolf_trouble", Active)"#)));
        assert!(facts.check(&cond(r#"Quest("wolf_trouble", AtStage(0))"#)));
        assert!(!facts.check(&cond(r#"Quest("wolf_trouble", AtStage(1))"#)));
        assert!(facts.check(&cond(r#"Quest("other", NotStarted)"#)));
        assert!(facts.check(&cond(
            r#"All([Flag("killed.wolf", Eq, 2), Not(Quest("wolf_trouble", Completed))])"#
        )));
        assert!(facts.check(&cond(r#"Any([HasItem("iron_sword", 1), Flag("killed.wolf", Ge, 1)])"#)));
    }

    #[test]
    fn effects_change_flags_items_and_quests() {
        let mut world = World::new();
        world.init_resource::<WorldFlags>();
        world.init_resource::<QuestLog>();
        world.insert_resource(crate::items::test_registry());
        let actor = world.spawn(Inventory::with_capacity(4)).id();

        let effects: Vec<Effect> = ron::from_str(
            r#"[SetFlag("a", 5), AddFlag("a", 2), GiveItem("potion_small", 3),
                TakeItem("potion_small", 1), StartQuest("wolf_trouble")]"#,
        )
        .unwrap();
        apply_effects(&mut world, actor, &effects);

        assert_eq!(world.resource::<WorldFlags>().get("a"), 7);
        let inventory = world.get::<Inventory>(actor).unwrap();
        assert_eq!(inventory.count(&ItemId::new("potion_small")), 2);
        assert_eq!(
            world.resource::<QuestLog>().get(&QuestId::new("wolf_trouble")),
            Some(QuestProgress::Active { stage: 0 })
        );
    }

    #[test]
    fn items_that_do_not_fit_are_dropped_not_lost() {
        let mut world = World::new();
        world.init_resource::<WorldFlags>();
        world.init_resource::<QuestLog>();
        world.insert_resource(crate::items::test_registry());
        let actor = world
            .spawn((Inventory::with_capacity(1), Transform::default()))
            .id();

        apply_effects(&mut world, actor, &[Effect::GiveItem(ItemId::new("iron_sword"), 2)]);

        assert_eq!(world.get::<Inventory>(actor).unwrap().count(&ItemId::new("iron_sword")), 1);
        let dropped: Vec<u32> = world
            .query::<&crate::inventory::Pickup>()
            .iter(&world)
            .map(|p| p.count)
            .collect();
        assert_eq!(dropped, vec![1]);
    }
}
