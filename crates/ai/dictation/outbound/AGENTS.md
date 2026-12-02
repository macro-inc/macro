# dictation_outbound

## What it is

Part of `dictation` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `dictation_core`.
- Used by: the `dictation` facade and composition roots.

## Checks

- `cargo check -p dictation_outbound --all-features --tests`
