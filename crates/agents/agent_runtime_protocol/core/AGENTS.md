# agent_runtime_protocol_core

## What it is

Part of `agent_runtime_protocol` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p agent_runtime_protocol_core --all-features --tests`
