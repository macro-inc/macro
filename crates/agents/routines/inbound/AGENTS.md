# routines_inbound

## What it is

Part of `routines` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `routines_core`.
- Used by: the `routines` facade and composition roots.

## Checks

- `cargo check -p routines_inbound --all-features --tests`
