# roles_and_permissions

## What it is

Part of shared infrastructure. Domain for user roles and permissions (not
item-level sharing — see Scope).

## Start here

- `core/src/model.rs`: the role/permission types.
- `core/src/port.rs` + `core/src/service.rs`: the port trait and its
  default implementation.
- `outbound/src/pgpool.rs`: the Postgres adapter (`outbound` feature).

## Scope

- Owns: user-level role/permission domain logic and its Postgres adapter.
- Not here: item/document share permissions → `share_permission_db_utils`;
  authorization decisions for a request → `macro_authorization`.

## Boundaries

- The facade preserves `domain` and feature-gated `outbound` paths; default
  activation remains `outbound` + `ports`. Domain callers use
  `roles_and_permissions_core` with feature `ports`.

- Depends on: `macro_user_id`, `non_empty`.
- Used by: `agent_inmem`, `ai_billing`, `teams`, and authentication services.

## Recipes

- Add a permission check: `core/src/model.rs` → `core/src/port.rs` →
  `core/src/service.rs` → `outbound/src/pgpool.rs`.

## Checks

- `cargo test -p roles_and_permissions_core` for domain behavior.
- `cargo test -p roles_and_permissions_outbound` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance; fixtures live in `outbound/fixtures`.
- `cargo test -p roles_and_permissions` for the facade.

## Related

- Skill: `cloud-storage-hexagonal-architecture` · Rules: `.agents/rules/rust/security.md`
