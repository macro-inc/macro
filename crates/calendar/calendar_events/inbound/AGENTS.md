# calendar_events_inbound

## What it is

Part of `calendar_events` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `calendar_events_core`.
- Used by: the `calendar_events` facade and composition roots.

## Checks

- `cargo check -p calendar_events_inbound --all-features --tests`
