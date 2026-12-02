#![deny(missing_docs)]
//! Facade over the split `entity_mutation` crates, kept so imports such as
//! `entity_mutation::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `entity_mutation_core`: the domain: models, ports and services. No I/O.

/// Per-capability mutation traits implemented by each entity domain.
pub use entity_mutation_core::capability;

use entity_mutation_core::models;

use entity_mutation_core::ports;

pub use capability::{
    DeleteEntityPermanently, DuplicateEntity, MoveEntity, RenameEntity, RestoreEntity, TrashEntity,
    UpdateEntitySharePolicy,
};

pub use models::{
    DuplicateEntityRequest, EntityMutationActor, EntityMutationEffect, EntityMutationErrorCode,
    EntityMutationSuccess, MoveEntityRequest, RenameEntityRequest, UpdateEntitySharePolicyRequest,
    project_refs,
};

pub use ports::{EntityMutationService, MutateEntitiesResult, UnavailableEntityMutationService};
