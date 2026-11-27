# document_sync_inbound

## What it is

Part of `document_sync` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `document_sync_core`.
- Used by: the `document_sync` facade and composition roots.

## Checks

- `cargo check -p document_sync_inbound --all-features --tests`
