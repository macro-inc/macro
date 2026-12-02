# cursor_cloud_agents_core

## What it is

Part of `cursor_cloud_agents` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p cursor_cloud_agents_core --all-features --tests`
