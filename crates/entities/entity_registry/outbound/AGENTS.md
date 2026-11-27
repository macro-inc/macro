# entity_registry_outbound

## What it is

Part of `entity_registry` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `entity_registry_core`.
- Used by: the `entity_registry` facade and composition roots.

## Scope

- Owns pool-backed reads and row decoding; owner SQLx traits activate here.
- Transactional write helpers remain in sibling `entity_registry_db_utils`.

## Checks

- `cargo check -p entity_registry_outbound --all-features --tests`
- `cargo test -p entity_registry_outbound --all-features` with `SQLX_OFFLINE`
  unset against a verified, dedicated MacroDB instance.
