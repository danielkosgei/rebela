use std::collections::HashMap;
use std::fmt;

use bevy::prelude::*;

use super::Def;

/// All loaded definitions of kind `D`, looked up by id.
#[derive(Resource)]
pub struct Registry<D: Def> {
    defs: HashMap<D::Id, D>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DuplicateId(pub String);

impl fmt::Display for DuplicateId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "duplicate id {}", self.0)
    }
}

impl<D: Def> Registry<D> {
    pub fn from_defs(defs: impl IntoIterator<Item = D>) -> Result<Self, DuplicateId> {
        let mut map = HashMap::new();
        for def in defs {
            let id = def.id().clone();
            if map.insert(id.clone(), def).is_some() {
                return Err(DuplicateId(format!("{id:?}")));
            }
        }
        Ok(Self { defs: map })
    }

    pub fn get(&self, id: &D::Id) -> Option<&D> {
        self.defs.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &D> {
        self.defs.values()
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }
}
