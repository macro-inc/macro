# collab_surface_inbound

## What it is

Part of `collab_surface` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `collab_surface_core`.
- Used by: the `collab_surface` facade and composition roots.

## Checks

- `cargo check -p collab_surface_inbound --all-features --tests`
