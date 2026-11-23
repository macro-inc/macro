# connection_outbound

## What it is

Part of `connection` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `connection_core`.
- Used by: the `connection` facade and composition roots.

## Checks

- `cargo check -p connection_outbound --all-features --tests`
