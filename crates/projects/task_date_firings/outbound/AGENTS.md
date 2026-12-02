# task_date_firings_outbound

## What it is

Part of `task_date_firings` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `task_date_firings_core`.
- Used by: the `task_date_firings` facade and composition roots.

## Checks

- `cargo check -p task_date_firings_outbound --all-features --tests`
