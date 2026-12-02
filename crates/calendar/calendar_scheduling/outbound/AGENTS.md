# calendar_scheduling_outbound

## What it is

Part of `calendar_scheduling` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `calendar_scheduling_core`.
- Used by: the `calendar_scheduling` facade and composition roots.

## Checks

- `cargo check -p calendar_scheduling_outbound --all-features --tests`
