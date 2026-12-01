# harnesses_outbound

## What it is

Part of `harnesses` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `harnesses_core`.
- Used by: the `harnesses` facade and composition roots.

## Checks

- `cargo check -p harnesses_outbound --all-features --tests`
