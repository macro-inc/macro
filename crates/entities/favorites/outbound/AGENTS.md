# favorites_outbound

## What it is

Part of `favorites` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `favorites_core`.
- Used by: the `favorites` facade and composition roots.

## Checks

- `cargo check -p favorites_outbound --all-features --tests`
