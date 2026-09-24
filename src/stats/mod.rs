//! Character stats: base values plus a stack of modifiers.
//!
//! [`Stats`] holds the base values (persistent, saved, and authored in data
//! files) and the active modifiers (derived state, never saved). Equipment and
//! buffs add modifiers tagged with a [`ModifierSource`] and replace or remove
//! them by that same source, so the saved base values never drift.
//!
//! Final value = (base + Σ flat) × (1 + Σ percent) × Π multiply, floored at 0.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::save::PersistAppExt;

pub struct StatsPlugin;

impl Plugin for StatsPlugin {
    fn build(&self, app: &mut App) {
        // Saves base values only; modifiers are rebuilt by their sources.
        app.persist::<Stats>("stats");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stat {
    MaxHealth,
    Attack,
    Defense,
    MoveSpeed,
}

/// Unmodified stat values, as authored in data or saved.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseStats {
    pub max_health: f32,
    pub attack: f32,
    pub defense: f32,
    pub move_speed: f32,
}

impl Default for BaseStats {
    fn default() -> Self {
        Self {
            max_health: 100.0,
            attack: 10.0,
            defense: 0.0,
            move_speed: 5.0,
        }
    }
}

impl BaseStats {
    pub fn get(&self, stat: Stat) -> f32 {
        match stat {
            Stat::MaxHealth => self.max_health,
            Stat::Attack => self.attack,
            Stat::Defense => self.defense,
            Stat::MoveSpeed => self.move_speed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModifierKind {
    /// Added to the base value.
    Flat,
    /// Summed with other percent modifiers, then applied once: 0.1 = +10%.
    Percent,
    /// Applied multiplicatively after everything else: 1.5 = ×1.5.
    Multiply,
}

/// A stat change as authored in data (e.g. on an item), before it is
/// attached to a character.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StatModifier {
    pub stat: Stat,
    pub kind: ModifierKind,
    pub value: f32,
}

/// What granted a modifier, so it can be removed or replaced as a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModifierSource {
    /// An entity such as a buff or an aura.
    Entity(Entity),
    /// A named group owned by one system, e.g. `"equipment"`.
    Group(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Modifier {
    pub stat: Stat,
    pub kind: ModifierKind,
    pub value: f32,
    pub source: ModifierSource,
}

impl StatModifier {
    pub fn from_source(self, source: ModifierSource) -> Modifier {
        Modifier {
            stat: self.stat,
            kind: self.kind,
            value: self.value,
            source,
        }
    }
}

#[derive(Component, Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    pub base: BaseStats,
    #[serde(skip)]
    modifiers: Vec<Modifier>,
}

impl Stats {
    pub fn new(base: BaseStats) -> Self {
        Self {
            base,
            modifiers: Vec::new(),
        }
    }

    /// The final value of `stat` with all modifiers applied.
    pub fn get(&self, stat: Stat) -> f32 {
        let mut flat = 0.0;
        let mut percent = 0.0;
        let mut multiply = 1.0;
        for m in self.modifiers.iter().filter(|m| m.stat == stat) {
            match m.kind {
                ModifierKind::Flat => flat += m.value,
                ModifierKind::Percent => percent += m.value,
                ModifierKind::Multiply => multiply *= m.value,
            }
        }
        ((self.base.get(stat) + flat) * (1.0 + percent) * multiply).max(0.0)
    }

    pub fn add_modifier(&mut self, modifier: Modifier) {
        self.modifiers.push(modifier);
    }

    /// Removes every modifier granted by `source`.
    pub fn remove_modifiers_from(&mut self, source: ModifierSource) {
        self.modifiers.retain(|m| m.source != source);
    }

    pub fn modifiers_from(&self, source: ModifierSource) -> impl Iterator<Item = &Modifier> {
        self.modifiers.iter().filter(move |m| m.source == source)
    }

    /// Replaces all modifiers from `source` with `modifiers`.
    pub fn set_modifiers_from(
        &mut self,
        source: ModifierSource,
        modifiers: impl IntoIterator<Item = StatModifier>,
    ) {
        self.remove_modifiers_from(source);
        self.modifiers
            .extend(modifiers.into_iter().map(|m| m.from_source(source)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> ModifierSource {
        ModifierSource::Entity(World::new().spawn_empty().id())
    }

    fn modifier(kind: ModifierKind, value: f32, source: ModifierSource) -> Modifier {
        Modifier {
            stat: Stat::Attack,
            kind,
            value,
            source,
        }
    }

    #[test]
    fn base_value_without_modifiers() {
        let stats = Stats::new(BaseStats {
            attack: 12.0,
            ..default()
        });
        assert_eq!(stats.get(Stat::Attack), 12.0);
    }

    #[test]
    fn modifiers_apply_in_order_flat_percent_multiply() {
        let src = source();
        let mut stats = Stats::new(BaseStats {
            attack: 10.0,
            ..default()
        });
        stats.add_modifier(modifier(ModifierKind::Flat, 5.0, src));
        stats.add_modifier(modifier(ModifierKind::Percent, 0.1, src));
        stats.add_modifier(modifier(ModifierKind::Percent, 0.1, src));
        stats.add_modifier(modifier(ModifierKind::Multiply, 2.0, src));
        // (10 + 5) * (1 + 0.2) * 2
        assert!((stats.get(Stat::Attack) - 36.0).abs() < 1e-4);
        // other stats untouched
        assert_eq!(stats.get(Stat::Defense), 0.0);
    }

    #[test]
    fn removing_a_source_only_removes_its_modifiers() {
        let sword = ModifierSource::Group("equipment");
        let buff = ModifierSource::Entity(World::new().spawn_empty().id());
        let mut stats = Stats::new(BaseStats {
            attack: 10.0,
            ..default()
        });
        stats.add_modifier(modifier(ModifierKind::Flat, 5.0, sword));
        stats.add_modifier(modifier(ModifierKind::Flat, 3.0, buff));
        stats.remove_modifiers_from(sword);
        assert_eq!(stats.get(Stat::Attack), 13.0);
    }

    #[test]
    fn setting_a_source_replaces_only_that_source() {
        let equipment = ModifierSource::Group("equipment");
        let buff = source();
        let mut stats = Stats::new(BaseStats {
            attack: 10.0,
            ..default()
        });
        stats.add_modifier(modifier(ModifierKind::Flat, 3.0, buff));
        let sword = StatModifier {
            stat: Stat::Attack,
            kind: ModifierKind::Flat,
            value: 8.0,
        };
        stats.set_modifiers_from(equipment, [sword]);
        stats.set_modifiers_from(equipment, [sword]);
        assert_eq!(stats.get(Stat::Attack), 21.0);
        assert_eq!(stats.modifiers_from(equipment).count(), 1);

        stats.set_modifiers_from(equipment, []);
        assert_eq!(stats.get(Stat::Attack), 13.0);
    }

    #[test]
    fn values_never_go_negative() {
        let mut stats = Stats::new(BaseStats::default());
        stats.add_modifier(modifier(ModifierKind::Flat, -100.0, source()));
        assert_eq!(stats.get(Stat::Attack), 0.0);
    }

    #[test]
    fn saving_keeps_base_and_drops_modifiers() {
        let mut stats = Stats::new(BaseStats {
            attack: 7.0,
            ..default()
        });
        stats.add_modifier(modifier(ModifierKind::Flat, 5.0, source()));

        let saved = ron::to_string(&stats).unwrap();
        let loaded: Stats = ron::from_str(&saved).unwrap();

        assert_eq!(loaded.base, stats.base);
        assert_eq!(loaded.get(Stat::Attack), 7.0);
    }

    #[test]
    fn data_files_can_omit_stats() {
        let base: BaseStats = ron::from_str("(attack: 25.0)").unwrap();
        assert_eq!(base.attack, 25.0);
        assert_eq!(base.max_health, BaseStats::default().max_health);
    }
}
