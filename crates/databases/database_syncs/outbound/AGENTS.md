# database_syncs_outbound

## What it is

Part of `database_syncs` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `database_syncs_core`.
- Used by: the `database_syncs` facade and composition roots.

## Checks

- `cargo check -p database_syncs_outbound --all-features --tests`
