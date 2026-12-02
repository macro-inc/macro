# task_date_firings_inbound

## What it is

Part of `task_date_firings` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `task_date_firings_core`.
- Used by: the `task_date_firings` facade and composition roots.

## Checks

- `cargo check -p task_date_firings_inbound --all-features --tests`
