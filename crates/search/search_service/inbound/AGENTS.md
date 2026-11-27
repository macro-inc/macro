# search_service_inbound

## What it is

Part of `search_service` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `search_service_core`.
- Used by: the `search_service` facade and composition roots.

## Checks

- `cargo check -p search_service_inbound --all-features --tests`
