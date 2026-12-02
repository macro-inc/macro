# task_dedup_outbound

## What it is

Part of `task_dedup` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `task_dedup_core`.
- Used by: the `task_dedup` facade and composition roots.

## Checks

- `cargo check -p task_dedup_outbound --all-features --tests`
