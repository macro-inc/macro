# calendar_events_outbound

## What it is

Part of `calendar_events` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `calendar_events_core`.
- Used by: the `calendar_events` facade and composition roots.

## Checks

- `cargo check -p calendar_events_outbound --all-features --tests`
