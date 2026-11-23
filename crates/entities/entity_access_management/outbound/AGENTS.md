# entity_access_management_outbound

## What it is

Part of `entity_access_management` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `entity_access_management_core`, `entity_access_db_utils`, and
  SQLx. Shared source-type SQLx traits are enabled here, never in the core.
- Used by: the `entity_access_management` facade and composition roots.

## Scope

- Owns grant propagation transactions and `fixtures/`; preserve guard ordering
  and the refusal check before deleting old grants.

## Checks

- `cargo check -p entity_access_management_outbound --all-features --tests`
- `cargo test -p entity_access_management_outbound` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance.
