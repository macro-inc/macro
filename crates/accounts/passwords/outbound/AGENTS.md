# passwords_outbound

## What it is

Part of `passwords` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `passwords_core`.
- Used by: the `passwords` facade and composition roots.

## Checks

- `cargo check -p passwords_outbound --all-features --tests`
