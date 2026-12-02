# routines_outbound

## What it is

Part of `routines` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `routines_core`.
- Used by: the `routines` facade and composition roots.

## Checks

- `cargo check -p routines_outbound --all-features --tests`
