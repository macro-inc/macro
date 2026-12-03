#![deny(missing_docs)]
//! The `entity_mutation` family: re-exports its layer as `domain`. Depend on a
//! layer crate directly when you need only one:
//! - `entity_mutation_core`: the domain: models, ports and services. No I/O.

/// The domain: models, ports and services. No I/O (`entity_mutation_core`).
pub use entity_mutation_core as domain;

/// Per-capability mutation traits implemented by each entity domain.
pub use entity_mutation_core::capability;

pub use entity_mutation_core::{
    DeleteEntityPermanently, DuplicateEntity, DuplicateEntityRequest, EntityMutationActor,
    EntityMutationEffect, EntityMutationErrorCode, EntityMutationService, EntityMutationSuccess,
    MoveEntity, MoveEntityRequest, MutateEntitiesResult, RenameEntity, RenameEntityRequest,
    RestoreEntity, TrashEntity, UnavailableEntityMutationService, UpdateEntitySharePolicy,
    UpdateEntitySharePolicyRequest, project_refs,
};
