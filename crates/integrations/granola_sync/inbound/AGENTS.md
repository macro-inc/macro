# granola_sync_inbound

## What it is

Part of `granola_sync` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `granola_sync_core`.
- Used by: the `granola_sync` facade and composition roots.

## Checks

- `cargo check -p granola_sync_inbound --all-features --tests`
