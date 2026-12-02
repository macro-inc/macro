# soup_outbound

## What it is

Part of `soup` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `soup_core`.
- Used by: the `soup` facade and composition roots.

## Checks

- `cargo check -p soup_outbound --all-features --tests`
