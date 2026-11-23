# connectors_outbound

## What it is

Part of `connectors` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `connectors_core`.
- Used by: the `connectors` facade and composition roots.

## Checks

- `cargo check -p connectors_outbound --all-features --tests`
