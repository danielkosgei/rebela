//! Saving and loading game state.
//!
//! Conventions every feature follows:
//! - An entity is saved only if it has a [`SaveId`]. The id is stable across
//!   sessions: authored entities get theirs from level data, the player is
//!   `"player"`, and runtime-spawned entities must be given a unique one.
//! - Only *persistent* state is saved. Each feature registers the components
//!   it owns with [`PersistAppExt::persist`]. Derived state (stat modifiers
//!   from equipment or buffs, caches, visuals) is not saved and is rebuilt
//!   after loading by the systems that own it.
//! - A save file is a versioned list of records, each a `SaveId` plus its
//!   registered components stored as RON. Loading updates the entity that has
//!   the same `SaveId`, or spawns one if none exists. A record is the entity's
//!   whole saved state: registered components it doesn't list are removed.
//! - Global state (world flags, the quest log...) lives in resources saved
//!   with [`PersistAppExt::persist_resource`]; one missing from a save is
//!   reset to its default.
//! - Entities created during play (loot drops...) use [`SaveId::unique`] and
//!   must be re-creatable from their saved components alone; visuals are added
//!   by systems reacting to those components.
//!
//! While playing, the `QuickSave` / `QuickLoad` controls save to and load
//! from [`QUICKSAVE_PATH`]; the pause menu uses the same slot.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::path::Path;

use bevy::prelude::*;
use ron::value::RawValue;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use bevy_enhanced_input::prelude::Start;

use crate::controls::{QuickLoad, QuickSave};
use crate::hud::Notify;

/// Bump when the save layout changes in a way old saves can't be read as-is.
pub const SAVE_VERSION: u32 = 1;

pub const QUICKSAVE_PATH: &str = "saves/quicksave.ron";

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PersistRegistry>()
            .persist::<SaveTransform>("save_transform")
            .add_observer(quicksave)
            .add_observer(quickload);
    }
}

/// Stable identity of a saved entity.
#[derive(Component, Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SaveId(pub String);

impl SaveId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// A fresh id for an entity created during play, unique across sessions.
    pub fn unique(prefix: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};

        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self(format!("{prefix}/{nanos:x}-{n}"))
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u32,
    /// Registered resource name -> the resource as RON.
    #[serde(default)]
    pub resources: BTreeMap<String, Box<RawValue>>,
    pub entities: Vec<EntityRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EntityRecord {
    pub id: SaveId,
    /// Registered component name -> the component as RON.
    pub components: BTreeMap<String, Box<RawValue>>,
}

#[derive(Debug)]
pub enum SaveError {
    Io(std::io::Error),
    Encode(ron::Error),
    Decode(ron::error::SpannedError),
    UnsupportedVersion(u32),
    Component { name: &'static str, reason: String },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "save file i/o failed: {err}"),
            Self::Encode(err) => write!(f, "could not encode save: {err}"),
            Self::Decode(err) => write!(f, "could not read save: {err}"),
            Self::UnsupportedVersion(v) => write!(
                f,
                "save version {v} is newer than this game supports ({SAVE_VERSION})"
            ),
            Self::Component { name, reason } => {
                write!(f, "could not load component `{name}`: {reason}")
            }
        }
    }
}

impl std::error::Error for SaveError {}

impl From<std::io::Error> for SaveError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

type SaveFn = fn(&EntityRef) -> Option<Result<Box<RawValue>, ron::Error>>;
type LoadFn = fn(&mut EntityWorldMut, &RawValue) -> Result<(), ron::error::SpannedError>;
type RemoveFn = fn(&mut EntityWorldMut);

#[derive(Clone, Copy)]
struct Persister {
    name: &'static str,
    save: SaveFn,
    load: LoadFn,
    /// Removes the component when a record doesn't list it. `None` for marked
    /// components, whose absence can just mean the marker wasn't there.
    remove: Option<RemoveFn>,
}

/// The component types that are saved, by name.
#[derive(Resource, Default)]
pub struct PersistRegistry {
    persisters: Vec<Persister>,
    resources: Vec<ResourcePersister>,
}

type SaveResourceFn = fn(&World) -> Option<Result<Box<RawValue>, ron::Error>>;
type LoadResourceFn = fn(&mut World, &RawValue) -> Result<(), ron::error::SpannedError>;
type ResetResourceFn = fn(&mut World);

#[derive(Clone, Copy)]
struct ResourcePersister {
    name: &'static str,
    save: SaveResourceFn,
    load: LoadResourceFn,
    reset: ResetResourceFn,
}

pub trait PersistAppExt {
    /// Saves component `C` on every entity with a [`SaveId`], under `name`.
    /// The name is written into save files, so never change it once shipped.
    fn persist<C>(&mut self, name: &'static str) -> &mut Self
    where
        C: Component + Serialize + DeserializeOwned;

    /// Like [`persist`](Self::persist), but only for entities that also have
    /// marker `M`. For common components that are only sometimes state,
    /// e.g. `Transform` is saved for things that roam ([`SaveTransform`]) but
    /// not for authored level objects, whose placement comes from the level.
    fn persist_marked<C, M>(&mut self, name: &'static str) -> &mut Self
    where
        C: Component + Serialize + DeserializeOwned,
        M: Component;

    /// Saves resource `R` under `name` (initialising it if needed). Loading a
    /// save without it resets it to `R::default()`.
    fn persist_resource<R>(&mut self, name: &'static str) -> &mut Self
    where
        R: Resource<Mutability = bevy::ecs::component::Mutable>
            + Default
            + Serialize
            + DeserializeOwned;
}

/// Marks a saved entity whose `Transform` is part of its saved state. Saved
/// itself, so entities re-created from a save keep saving their transform.
#[derive(Component, Debug, Default, Serialize, Deserialize)]
pub struct SaveTransform;

impl PersistAppExt for App {
    fn persist<C>(&mut self, name: &'static str) -> &mut Self
    where
        C: Component + Serialize + DeserializeOwned,
    {
        register(
            self,
            name,
            save_component::<C>,
            load_component::<C>,
            Some(remove_component::<C>),
        )
    }

    fn persist_marked<C, M>(&mut self, name: &'static str) -> &mut Self
    where
        C: Component + Serialize + DeserializeOwned,
        M: Component,
    {
        register(self, name, save_marked_component::<C, M>, load_component::<C>, None)
    }

    fn persist_resource<R>(&mut self, name: &'static str) -> &mut Self
    where
        R: Resource<Mutability = bevy::ecs::component::Mutable>
            + Default
            + Serialize
            + DeserializeOwned,
    {
        self.init_resource::<R>();
        let mut registry = self
            .world_mut()
            .get_resource_or_insert_with(PersistRegistry::default);
        assert!(
            registry.resources.iter().all(|p| p.name != name),
            "persisted resource name `{name}` registered twice"
        );
        registry.resources.push(ResourcePersister {
            name,
            save: |world| world.get_resource::<R>().map(RawValue::from_rust),
            load: |world, raw| {
                let value: R = raw.into_rust()?;
                world.insert_resource(value);
                Ok(())
            },
            reset: |world| world.insert_resource(R::default()),
        });
        self
    }
}

fn register<'a>(
    app: &'a mut App,
    name: &'static str,
    save: SaveFn,
    load: LoadFn,
    remove: Option<RemoveFn>,
) -> &'a mut App {
    let mut registry = app
        .world_mut()
        .get_resource_or_insert_with(PersistRegistry::default);
    assert!(
        registry.persisters.iter().all(|p| p.name != name),
        "persisted component name `{name}` registered twice"
    );
    registry.persisters.push(Persister {
        name,
        save,
        load,
        remove,
    });
    app
}

fn save_component<C: Component + Serialize>(
    entity: &EntityRef,
) -> Option<Result<Box<RawValue>, ron::Error>> {
    entity.get::<C>().map(RawValue::from_rust)
}

fn save_marked_component<C: Component + Serialize, M: Component>(
    entity: &EntityRef,
) -> Option<Result<Box<RawValue>, ron::Error>> {
    if entity.contains::<M>() {
        save_component::<C>(entity)
    } else {
        None
    }
}

fn remove_component<C: Component>(entity: &mut EntityWorldMut) {
    entity.remove::<C>();
}

fn load_component<C: Component + DeserializeOwned>(
    entity: &mut EntityWorldMut,
    raw: &RawValue,
) -> Result<(), ron::error::SpannedError> {
    let component: C = raw.into_rust()?;
    entity.insert(component);
    Ok(())
}

/// Snapshot of every entity with a [`SaveId`].
pub fn capture(world: &mut World) -> Result<SaveFile, SaveError> {
    let persisters = world.resource::<PersistRegistry>().persisters.clone();
    let mut query = world.query_filtered::<(EntityRef, &SaveId), ()>();

    let mut entities = Vec::new();
    for (entity, id) in query.iter(world) {
        let mut components = BTreeMap::new();
        for p in &persisters {
            if let Some(raw) = (p.save)(&entity) {
                components.insert(p.name.to_string(), raw.map_err(SaveError::Encode)?);
            }
        }
        entities.push(EntityRecord {
            id: id.clone(),
            components,
        });
    }
    entities.sort_by(|a, b| a.id.cmp(&b.id));

    let mut resources = BTreeMap::new();
    for p in world.resource::<PersistRegistry>().resources.clone() {
        if let Some(raw) = (p.save)(world) {
            resources.insert(p.name.to_string(), raw.map_err(SaveError::Encode)?);
        }
    }

    Ok(SaveFile {
        version: SAVE_VERSION,
        resources,
        entities,
    })
}

/// Applies a save onto the world. Entities are matched by [`SaveId`]; missing
/// ones are spawned. Components this build doesn't know are skipped.
pub fn restore(world: &mut World, file: &SaveFile) -> Result<(), SaveError> {
    if file.version > SAVE_VERSION {
        return Err(SaveError::UnsupportedVersion(file.version));
    }

    for p in world.resource::<PersistRegistry>().resources.clone() {
        match file.resources.get(p.name) {
            Some(raw) => (p.load)(world, raw).map_err(|err| SaveError::Component {
                name: p.name,
                reason: err.to_string(),
            })?,
            None => (p.reset)(world),
        }
    }
    for name in file.resources.keys() {
        let known = world
            .resource::<PersistRegistry>()
            .resources
            .iter()
            .any(|p| p.name == name);
        if !known {
            warn!("save: skipping unknown resource `{name}`");
        }
    }

    let persisters: HashMap<&str, Persister> = world
        .resource::<PersistRegistry>()
        .persisters
        .iter()
        .map(|p| (p.name, *p))
        .collect();

    let mut existing: HashMap<SaveId, Entity> = world
        .query::<(Entity, &SaveId)>()
        .iter(world)
        .map(|(entity, id)| (id.clone(), entity))
        .collect();

    for record in &file.entities {
        let entity = *existing
            .entry(record.id.clone())
            .or_insert_with(|| world.spawn(record.id.clone()).id());
        let mut entity = world.entity_mut(entity);

        for (name, raw) in &record.components {
            let Some(p) = persisters.get(name.as_str()) else {
                warn!("save: skipping unknown component `{name}` on {:?}", record.id);
                continue;
            };
            (p.load)(&mut entity, raw).map_err(|err| SaveError::Component {
                name: p.name,
                reason: err.to_string(),
            })?;
        }
        // Not in the record means not part of the saved state (e.g. `Dead`
        // on an entity that was alive when saved).
        for p in persisters.values() {
            if let Some(remove) = p.remove
                && !record.components.contains_key(p.name)
            {
                remove(&mut entity);
            }
        }
    }
    Ok(())
}

pub fn save_to_path(world: &mut World, path: &Path) -> Result<(), SaveError> {
    let file = capture(world)?;
    let text = ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default())
        .map_err(SaveError::Encode)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // Write then rename, so a crash mid-write never corrupts the previous save.
    let tmp = path.with_extension("ron.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_from_path(world: &mut World, path: &Path) -> Result<(), SaveError> {
    let text = fs::read_to_string(path)?;
    let file: SaveFile = ron::from_str(&text).map_err(SaveError::Decode)?;
    restore(world, &file)
}

fn quicksave(_: On<Start<QuickSave>>, mut commands: Commands) {
    commands.queue(|world: &mut World| {
        let message = match save_to_path(world, Path::new(QUICKSAVE_PATH)) {
            Ok(()) => "Game saved".to_string(),
            Err(err) => format!("Save failed: {err}"),
        };
        world.trigger(Notify(message));
    });
}

fn quickload(_: On<Start<QuickLoad>>, mut commands: Commands) {
    commands.queue(|world: &mut World| {
        let message = match load_from_path(world, Path::new(QUICKSAVE_PATH)) {
            Ok(()) => "Game loaded".to_string(),
            Err(err) => format!("Load failed: {err}"),
        };
        world.trigger(Notify(message));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Gold(u32);

    #[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
    enum Stance {
        Idle,
        Guarding { strength: f32 },
    }

    /// Never registered: must not end up in saves.
    #[derive(Component)]
    struct Cache;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<PersistRegistry>()
            .persist::<Gold>("gold")
            .persist::<Stance>("stance");
        app
    }

    fn roundtrip_text(file: &SaveFile) -> SaveFile {
        let text = ron::ser::to_string_pretty(file, Default::default()).unwrap();
        ron::from_str(&text).unwrap()
    }

    #[test]
    fn saved_state_restores_into_a_fresh_world() {
        let mut source = app();
        source.world_mut().spawn((
            SaveId::new("player"),
            Gold(42),
            Stance::Guarding { strength: 0.5 },
            Cache,
        ));
        source.world_mut().spawn(Gold(999)); // no SaveId: not saved
        let file = roundtrip_text(&capture(source.world_mut()).unwrap());

        assert_eq!(file.entities.len(), 1);
        assert_eq!(
            file.entities[0].components.keys().collect::<Vec<_>>(),
            ["gold", "stance"]
        );

        let mut target = app();
        restore(target.world_mut(), &file).unwrap();
        let world = target.world_mut();
        let (gold, stance) = world
            .query_filtered::<(&Gold, &Stance), With<SaveId>>()
            .single(world)
            .unwrap();
        assert_eq!(gold, &Gold(42));
        assert_eq!(stance, &Stance::Guarding { strength: 0.5 });
    }

    #[test]
    fn loading_updates_existing_entities_instead_of_duplicating() {
        let mut app = app();
        let player = app
            .world_mut()
            .spawn((SaveId::new("player"), Gold(10), Stance::Idle))
            .id();
        let file = capture(app.world_mut()).unwrap();

        app.world_mut().entity_mut(player).insert(Gold(0));
        restore(app.world_mut(), &file).unwrap();

        let world = app.world_mut();
        assert_eq!(world.query::<&SaveId>().iter(world).count(), 1);
        assert_eq!(world.get::<Gold>(player), Some(&Gold(10)));
    }

    #[test]
    fn unknown_components_are_skipped() {
        let mut app = app();
        let file: SaveFile = ron::from_str(
            r#"(version: 1, entities: [(id: "chest_01", components: {"gold": (5), "removed_feature": (1, 2)})])"#,
        )
        .unwrap();
        restore(app.world_mut(), &file).unwrap();
        let world = app.world_mut();
        assert_eq!(world.query::<&Gold>().single(world).unwrap(), &Gold(5));
    }

    #[test]
    fn marked_components_are_saved_only_with_their_marker() {
        #[derive(Component)]
        struct Roams;

        let mut app = app();
        app.persist_marked::<Transform, Roams>("transform");
        app.world_mut()
            .spawn((SaveId::new("npc"), Roams, Transform::from_xyz(1.0, 2.0, 3.0)));
        app.world_mut()
            .spawn((SaveId::new("door"), Transform::from_xyz(5.0, 0.0, 0.0)));

        let file = capture(app.world_mut()).unwrap();
        let has_transform = |id: &str| {
            file.entities
                .iter()
                .find(|r| r.id.0 == id)
                .unwrap()
                .components
                .contains_key("transform")
        };
        assert!(has_transform("npc"));
        assert!(!has_transform("door"));
    }

    #[test]
    fn components_missing_from_the_record_are_removed() {
        let mut app = app();
        let npc = app.world_mut().spawn((SaveId::new("npc"), Gold(5))).id();
        let file = capture(app.world_mut()).unwrap();

        // Gains a stance after saving; loading must take it away again.
        app.world_mut().entity_mut(npc).insert(Stance::Idle);
        restore(app.world_mut(), &file).unwrap();

        assert!(app.world().get::<Stance>(npc).is_none());
        assert_eq!(app.world().get::<Gold>(npc), Some(&Gold(5)));
    }

    #[derive(Resource, Default, Debug, PartialEq, Serialize, Deserialize)]
    struct Counters(BTreeMap<String, i32>);

    #[test]
    fn resources_round_trip_and_reset_when_missing() {
        let mut app = app();
        app.persist_resource::<Counters>("counters");
        app.world_mut()
            .resource_mut::<Counters>()
            .0
            .insert("wolves".into(), 2);
        let file = roundtrip_text(&capture(app.world_mut()).unwrap());

        app.world_mut().resource_mut::<Counters>().0.clear();
        restore(app.world_mut(), &file).unwrap();
        assert_eq!(app.world().resource::<Counters>().0.get("wolves"), Some(&2));

        // A save from before the resource existed resets it.
        let old: SaveFile = ron::from_str("(version: 1, entities: [])").unwrap();
        restore(app.world_mut(), &old).unwrap();
        assert!(app.world().resource::<Counters>().0.is_empty());
    }

    #[test]
    fn unique_ids_differ() {
        assert_ne!(SaveId::unique("drop"), SaveId::unique("drop"));
    }

    #[test]
    fn newer_save_versions_are_rejected() {
        let mut app = app();
        let file = SaveFile {
            version: SAVE_VERSION + 1,
            resources: BTreeMap::new(),
            entities: Vec::new(),
        };
        assert!(matches!(
            restore(app.world_mut(), &file),
            Err(SaveError::UnsupportedVersion(_))
        ));
    }

    #[test]
    fn saves_round_trip_through_disk() {
        let dir = std::env::temp_dir().join(format!("rebela-save-test-{}", std::process::id()));
        let path = dir.join("slot.ron");

        let mut source = app();
        source.world_mut().spawn((SaveId::new("player"), Gold(7)));
        save_to_path(source.world_mut(), &path).unwrap();

        let mut target = app();
        load_from_path(target.world_mut(), &path).unwrap();
        let world = target.world_mut();
        assert_eq!(world.query::<&Gold>().single(world).unwrap(), &Gold(7));

        fs::remove_dir_all(dir).ok();
    }
}
