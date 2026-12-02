# calendar_scheduling_inbound

## What it is

Part of `calendar_scheduling` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `calendar_scheduling_core`.
- Used by: the `calendar_scheduling` facade and composition roots.

## Checks

- `cargo check -p calendar_scheduling_inbound --all-features --tests`
