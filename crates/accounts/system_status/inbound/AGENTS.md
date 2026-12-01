# system_status_inbound

## What it is

Part of `system_status` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `system_status_core`.
- Used by: the `system_status` facade and composition roots.

## Checks

- `cargo check -p system_status_inbound --all-features --tests`
