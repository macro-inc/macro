# cognition_outbound

## What it is

Part of `cognition` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `cognition_core`.
- Used by: the `cognition` facade and composition roots.

## Checks

- `cargo check -p cognition_outbound --all-features --tests`
