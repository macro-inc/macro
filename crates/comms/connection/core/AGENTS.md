# connection_core

## What it is

Part of `connection` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No direct adapter I/O.

## Boundaries

- Depends on: `entity_access_core` models and, under `ports`, its service port.
- Keep recipient filtering in this service; delivery uses `ConnectionGateway`.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p connection_core --all-features --tests`
