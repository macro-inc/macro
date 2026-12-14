# document_permission_types

## What it is

The existing document permission JWT claims shared by document storage and
collab surfaces, with their unchanged serialization and OpenAPI schema.

## Start here

- `src/lib.rs`: the single `DocumentPermissionsToken` declaration.

## Scope

- Owns: the shared claims declaration.
- Token signing and validation remain in `macro_sync_service_jwt`; receipt
  authorization and claims construction remain in their owning domains.

## Boundaries

- Depends on: `macro_user_id`, `permissions_types`, serde and utoipa.
- `shared_types::document` reexports this same nominal type at its old path.
- Do not add storage derives or token runtime dependencies here.

## Checks

- `just rust-check -p document_permission_types --all-features`; there are no unit tests.
- Run the owning Collab token tests and shared-types schema checks when
  changing the declaration.

## Gotchas

- Keep the existing field order, names, docs, serde omission behavior and
  unconditional `ToSchema` derive; adding a struct doc changes its schema.
