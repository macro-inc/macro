#![deny(missing_docs)]
//! Owning crate for the `entity` table: one recorded owner per in-scope resource.
//!
//! Effective access lives in `entity_access`, not here. Reads go through
//! [`EntityRegistryService`], backed by [`EntityRegistryRepository`].
//! Transactional writes live in `entity_registry_db_utils` so other crates can
//! join them to their own resource-row transactions. Shared types live in
//! `shared_entity_registry`; this crate does not depend on the write helpers.
//!
//! [`RegisteredEntityType`] is the table CHECK as a type. Use
//! [`NewEntityRecord::try_new`] when the caller holds a wide
//! [`entity_kind::EntityType`].
//!
//! Domain models, ports, and the service implementation.

pub mod creation_principal;
pub mod models;
pub mod owner_grant_policy;
pub mod ports;
pub mod service;

// Keep the registry's existing convenience paths on its owning core as well.
pub use creation_principal::{CreationPrincipalError, NonUserOwners, resolve_creation_principal};
pub use models::{EntityRecord, EntityTypeCount};
pub use owner_grant_policy::OwnerGrantPolicy;
pub use ports::{BotFacts, EntityRegistryRepository, EntityRegistryService};
pub use service::EntityRegistryServiceImpl;
pub use shared_entity_registry::{
    EntityRegistryError, EntityRegistryResult, InsertOutcome, NewEntityRecord, OwnedPurgeOutcome,
    Owner, PurgeOwnedEntity, RegisteredEntityType, UnregisteredEntityType, WriteOutcome,
};
