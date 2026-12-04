//! A [`Catalog`] over a list of entities held in memory: the adapter the
//! generated SDK catalog (`crates/sdk_catalog`) is loaded into, and the fake
//! tests build by hand.

use std::collections::{HashMap, HashSet};

use crate::domain::model::{CatalogEntity, EntityName, MethodClass, MethodKey};
use crate::domain::ports::Catalog;

/// The catalog, indexed by method and entity.
#[derive(Debug, Clone)]
pub struct MemoryCatalog {
    entities: Vec<CatalogEntity>,
    /// Method key to (index into `entities`, kind).
    methods: HashMap<MethodKey, (usize, crate::domain::model::Kind)>,
    entity_names: HashSet<EntityName>,
}

/// A catalog listing one method under two entities.
#[derive(Debug, thiserror::Error)]
#[error("{0} is listed more than once")]
pub struct DuplicateMethod(pub MethodKey);

impl MemoryCatalog {
    /// Index `entities`. Every method must appear once.
    pub fn new(entities: Vec<CatalogEntity>) -> Result<Self, DuplicateMethod> {
        let mut methods = HashMap::new();
        for (index, entity) in entities.iter().enumerate() {
            for method in &entity.methods {
                if methods
                    .insert(method.method.clone(), (index, method.kind))
                    .is_some()
                {
                    return Err(DuplicateMethod(method.method.clone()));
                }
            }
        }

        let entity_names = entities
            .iter()
            .map(|entity| entity.entity.clone())
            .collect();
        Ok(Self {
            entities,
            methods,
            entity_names,
        })
    }
}

impl Catalog for MemoryCatalog {
    fn method(&self, key: &MethodKey) -> Option<MethodClass<'_>> {
        let (index, kind) = self.methods.get(key)?;
        let entity = self.entities.get(*index)?;
        Some(MethodClass {
            entity: &entity.entity,
            kind: *kind,
        })
    }

    fn has_entity(&self, entity: &EntityName) -> bool {
        self.entity_names.contains(entity)
    }

    fn entities(&self) -> &[CatalogEntity] {
        &self.entities
    }
}
