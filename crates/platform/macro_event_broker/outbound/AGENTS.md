# macro_event_broker_outbound

## What it is

Part of `macro_event_broker` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `macro_event_broker_core`.
- Used by: composition roots that publish events or spawn publication tasks.

## Checks

- `cargo check -p macro_event_broker_outbound --all-features --tests`
