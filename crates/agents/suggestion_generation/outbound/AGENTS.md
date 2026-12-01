# suggestion_generation_outbound

## What it is

Part of `suggestion_generation` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `suggestion_generation_core`.
- Used by: the `suggestion_generation` facade and composition roots.

## Checks

- `cargo check -p suggestion_generation_outbound --all-features --tests`
