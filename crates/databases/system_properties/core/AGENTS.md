# system_properties_core

## What it is

Part of `system_properties` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Owns models, validation, and service ports for system-managed properties.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p system_properties_core --all-features --tests`
