//! Data-driven definitions.
//!
//! Content (items, abilities, enemies...) lives in RON files under
//! `assets/data/`, keyed by stable string ids. A kind of definition implements
//! [`Def`] and is registered with [`DefPlugin`]; once loaded, its entries are
//! available through the [`Registry`] resource. The app stays in
//! `AppState::Loading` until every registered kind is loaded, so gameplay
//! systems can rely on the registry existing.

mod loader;
pub(crate) mod registry;

pub use registry::Registry;

use std::any::type_name;
use std::hash::Hash;
use std::marker::PhantomData;

use bevy::asset::LoadState;
use bevy::prelude::*;
use serde::de::DeserializeOwned;

use crate::game::LoadingGate;
use loader::DefLoader;

/// A kind of data definition loaded from a RON file containing a list of them.
pub trait Def: DeserializeOwned + TypePath + Clone + Send + Sync + 'static {
    type Id: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static;

    /// Name of this kind of definition, for logs and the loading gate.
    const KIND: &'static str;

    fn id(&self) -> &Self::Id;

    /// Checks rules the types can't express. Loading fails on an error.
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

/// The parsed contents of one definition file.
#[derive(Asset, TypePath, serde::Deserialize)]
#[serde(transparent, bound(deserialize = "D: Def"))]
pub struct DefFile<D: Def>(pub Vec<D>);

#[derive(Resource)]
struct DefHandle<D: Def>(Handle<DefFile<D>>);

/// Loads the definitions of kind `D` from `path` (relative to `assets/`).
pub struct DefPlugin<D: Def> {
    path: &'static str,
    _marker: PhantomData<D>,
}

impl<D: Def> DefPlugin<D> {
    pub fn new(path: &'static str) -> Self {
        Self {
            path,
            _marker: PhantomData,
        }
    }
}

impl<D: Def> Plugin for DefPlugin<D> {
    fn build(&self, app: &mut App) {
        let path = self.path;
        app.world_mut()
            .get_resource_or_insert_with(LoadingGate::default)
            .begin(D::KIND);
        app.init_asset::<DefFile<D>>()
            .register_asset_loader(DefLoader::<D>::default())
            .add_systems(
                Startup,
                move |server: Res<AssetServer>, mut commands: Commands| {
                    commands.insert_resource(DefHandle::<D>(server.load(path)));
                },
            )
            .add_systems(Update, build_registry::<D>);
    }
}

fn build_registry<D: Def>(
    handle: Option<Res<DefHandle<D>>>,
    files: Res<Assets<DefFile<D>>>,
    server: Res<AssetServer>,
    mut gate: ResMut<LoadingGate>,
    mut commands: Commands,
) {
    let Some(handle) = handle else { return };

    if let Some(LoadState::Failed(err)) = server.get_load_state(&handle.0) {
        panic!("failed to load {} definitions: {err}", D::KIND);
    }
    let Some(file) = files.get(&handle.0) else { return };

    let registry = Registry::from_defs(file.0.iter().cloned())
        .unwrap_or_else(|err| panic!("invalid {} definitions: {err}", D::KIND));
    info!(
        "loaded {} {} definitions ({})",
        registry.len(),
        D::KIND,
        type_name::<D>()
    );

    commands.insert_resource(registry);
    commands.remove_resource::<DefHandle<D>>();
    gate.finish(D::KIND);
}
