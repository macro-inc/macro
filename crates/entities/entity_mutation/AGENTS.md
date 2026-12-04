# entity_mutation

## What it is

Shared infrastructure used across every entity-owning feature: the
canonical mutation vocabulary (`rename`, `move`, `trash`, `restore`,
`duplicate`, `permanently delete`, `update share policy`, `set appearance`) that each entity
domain crate implements, so a composition-layer router can dispatch to any
entity kind generically.

## Start here

- `core/src/capability.rs`: the per-capability traits (`RenameEntity`,
  `MoveEntity`, `TrashEntity`, `RestoreEntity`, `DuplicateEntity`,
  `DeleteEntityPermanently`, `UpdateEntitySharePolicy`) — implemented by each
  entity domain crate, not by anything here.
- `core/src/models.rs`: shared request/effect/error types
  (`EntityMutationEffect`, `EntityMutationErrorCode`).
- `core/src/ports.rs`: `EntityMutationService`, the router-facing port.

## Scope

- Owns: the shared mutation vocabulary and effect types.
- Not here: any entity kind's actual rename/move/trash logic (lives in that
  entity's own domain crate, e.g. `crates/documents/documents`, `crates/comms/ai_chat`); the
  router dispatching to them → the DSS entity mutation service.

## Boundaries

- Depends on: `entity_access_core` (for `EntityAccessReceipt`/`RequiredPermission`),
  `entity_kind`, `permissions_types`.
- Used by: `crates/comms/channels`, `crates/email/email`, `crates/databases/forms`, `crates/databases/databases`,
  `crates/projects/folder`, `crates/comms/call`, `crates/comms/ai_chat`, `crates/documents/documents`,
  `crates/graphql/graphql_entity_mutation`, `crates/graphql/graphql_favorite`,
  `services/document_storage_service`.

## Recipes

- Add a capability: a trait in `core/src/capability.rs` (with an associated
  `Receipt: RequiredPermission`) → export it from `core/src/lib.rs` → implement it
  in each entity domain crate that supports it.

## Checks

- `cargo test -p entity_mutation_core`.

## Related

- Rules: `.agents/rules/rust/architecture.md`
