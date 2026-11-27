#![deny(missing_docs)]
//! Facade over the split `entity_registry` crates, kept so imports such as
//! `entity_registry::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `entity_registry_core`: the domain: models, ports and services. No I/O.
//! - `entity_registry_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `entity_registry_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! ```
//! use entity_registry::{NewEntityRecord, Owner, RegisteredEntityType};
//! use entity_kind::EntityType;
//! use model_owner::OwnerType;
//! use uuid::Uuid;
//!
//! let owner = Owner::parse(OwnerType::User, "macro|hutch@macro.com").unwrap();
//! let record = NewEntityRecord::try_new(Uuid::nil(), EntityType::Chat, owner.clone()).unwrap();
//! assert_eq!(record.entity_type, RegisteredEntityType::Chat);
//! assert!(NewEntityRecord::try_new(Uuid::nil(), EntityType::Initiative, owner).is_err());
//! ```

/// The domain: models, ports and services. No I/O (`entity_registry_core`).
pub use entity_registry_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`entity_registry_inbound`).
#[cfg(feature = "axum")]
pub use entity_registry_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`entity_registry_outbound`).
#[cfg(feature = "postgres")]
pub use entity_registry_outbound as outbound;

pub use domain::creation_principal::{
    CreationPrincipalError, NonUserOwners, resolve_creation_principal,
};

pub use domain::models::{EntityRecord, EntityTypeCount};

pub use domain::owner_grant_policy::OwnerGrantPolicy;

pub use domain::ports::{BotFacts, EntityRegistryRepository, EntityRegistryService};

pub use domain::service::EntityRegistryServiceImpl;

pub use shared_entity_registry::{
    EntityRegistryError, EntityRegistryResult, InsertOutcome, NewEntityRecord, OwnedPurgeOutcome,
    Owner, PurgeOwnedEntity, RegisteredEntityType, UnregisteredEntityType, WriteOutcome,
};

#[cfg(feature = "axum")]
pub use inbound::CreationPrincipalExtractor;

#[cfg(feature = "postgres")]
pub use outbound::pg_entity_registry_repo::PgEntityRegistryRepository;
