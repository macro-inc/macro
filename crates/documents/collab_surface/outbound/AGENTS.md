# collab_surface_outbound

## What it is

Part of `collab_surface` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `collab_surface_core`.
- Used by: the `collab_surface` facade and composition roots.

## Checks

- `cargo check -p collab_surface_outbound --all-features --tests`
