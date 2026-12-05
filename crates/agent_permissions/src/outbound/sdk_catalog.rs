//! The [`Catalog`](crate::domain::ports::Catalog) the SDK's generated kind
//! table (`crates/sdk_catalog`) makes: every member a policy can name, by
//! key, with its entity and kind, and the entities with their labels. The
//! catalog the API serves is the table's own `catalog()` payload.

#[cfg(test)]
mod test;

use sdk_catalog::{Hint, KindTable, KindTableError};

use crate::domain::model::{
    CatalogEntity, CatalogMethod, EntityName, InvalidName, Kind, MethodKey,
};
use crate::outbound::memory_catalog::{DuplicateMethod, MemoryCatalog};

/// The kind table couldn't be made into a catalog.
#[derive(Debug, thiserror::Error)]
pub enum SdkCatalogError {
    /// The embedded table didn't load.
    #[error("the SDK kind table didn't load: {0}")]
    Table(#[from] KindTableError),
    /// An entity or member key has a shape policies can't store.
    #[error("the SDK kind table has a name policies can't store: {0}")]
    Name(#[from] InvalidName),
    /// A member is listed twice.
    #[error(transparent)]
    Duplicate(#[from] DuplicateMethod),
}

fn kind(hint: Hint) -> Kind {
    match hint {
        Hint::Read => Kind::Read,
        Hint::Write => Kind::Write,
        Hint::Send => Kind::Send,
        Hint::Delete => Kind::Delete,
    }
}

/// The catalog of `table`.
pub fn from_table(table: &KindTable) -> Result<MemoryCatalog, SdkCatalogError> {
    let entities = table
        .catalog()
        .entities
        .into_iter()
        .map(|entity| {
            let methods = entity
                .methods
                .into_iter()
                .map(|method| {
                    Ok(CatalogMethod {
                        method: MethodKey::parse(&method.method)?,
                        kind: kind(method.kind),
                        summary: method.summary,
                    })
                })
                .collect::<Result<Vec<_>, InvalidName>>()?;
            Ok(CatalogEntity {
                entity: EntityName::parse(&entity.entity)?,
                label: entity.label,
                description: entity.description,
                methods,
            })
        })
        .collect::<Result<Vec<_>, SdkCatalogError>>()?;

    Ok(MemoryCatalog::new(entities)?)
}

/// The catalog of the kind table this build embeds.
pub fn embedded() -> Result<MemoryCatalog, SdkCatalogError> {
    from_table(sdk_catalog::embedded()?)
}
