# suggestions_outbound

## What it is

Part of `suggestions` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `suggestions_core`.
- Used by: the `suggestions` facade and composition roots.

## Checks

- `cargo check -p suggestions_outbound --all-features --tests`
