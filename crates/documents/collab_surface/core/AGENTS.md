# collab_surface_core

## What it is

Part of `collab_surface` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: no family adapters; `document_permission_types` owns the shared
  JWT claims declaration also reexported by `shared_types::document`.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p collab_surface_core --all-features --tests`
