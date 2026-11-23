# activity_outbound

## What it is

Part of `activity` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `activity_core`.
- Used by: the `activity` facade and composition roots.

Postgres and broker transports implement the activity ports. Current-access
audience checks use entity_access_core contracts with the host's primary-backed
service. Preserve query bytes, SQL aliases, session indexes and fixture paths.

## Checks

- `cargo check -p activity_outbound --all-features --tests`

- `cargo test -p activity_outbound --all-features` (SQLX_OFFLINE unset, isolated local database).
