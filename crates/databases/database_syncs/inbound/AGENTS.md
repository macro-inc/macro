# database_syncs_inbound

## What it is

Part of `database_syncs` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `database_syncs_core`.
- Used by: the `database_syncs` facade and composition roots.

## Checks

- `cargo check -p database_syncs_inbound --all-features --tests`
