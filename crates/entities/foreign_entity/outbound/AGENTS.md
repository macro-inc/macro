# foreign_entity_outbound

## What it is

Part of `foreign_entity` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `foreign_entity_core`.
- Used by: the `foreign_entity` facade and composition roots.

## Scope

- Owns SQLx CRUD and query adapters; native filter traits stay here.

## Checks

- `cargo check -p foreign_entity_outbound --all-features --tests`
- `cargo test -p foreign_entity_outbound --all-features` with `SQLX_OFFLINE`
  unset against a verified, dedicated MacroDB instance.
