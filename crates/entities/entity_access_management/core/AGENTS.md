# entity_access_management_core

## What it is

Part of `entity_access_management` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Keeps service validation and orchestration behind repository ports; no I/O.
- Feature `ports` exposes the repository/service traits and implementation.

## Checks

- `cargo check -p entity_access_management_core --all-features --tests`
- `cargo test -p entity_access_management_core`
