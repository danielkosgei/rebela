use std::fmt;
use std::marker::PhantomData;

use bevy::asset::{AssetLoader, LoadContext, io::Reader};
use bevy::reflect::TypePath;

use super::{Def, DefFile};

#[derive(TypePath)]
pub(super) struct DefLoader<D: Def>(PhantomData<D>);

impl<D: Def> Default for DefLoader<D> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

#[derive(Debug)]
pub enum DefLoadError {
    Io(std::io::Error),
    Ron(ron::error::SpannedError),
}

impl fmt::Display for DefLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "could not read definition file: {err}"),
            Self::Ron(err) => write!(f, "could not parse definition file: {err}"),
        }
    }
}

impl std::error::Error for DefLoadError {}

impl From<std::io::Error> for DefLoadError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<ron::error::SpannedError> for DefLoadError {
    fn from(err: ron::error::SpannedError) -> Self {
        Self::Ron(err)
    }
}

impl<D: Def> AssetLoader for DefLoader<D> {
    type Asset = DefFile<D>;
    type Settings = ();
    type Error = DefLoadError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(ron::de::from_bytes(&bytes)?)
    }

    fn extensions(&self) -> &[&str] {
        &["ron"]
    }
}
