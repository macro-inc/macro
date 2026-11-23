# macro_event_broker_outbound

## What it is

Part of `macro_event_broker` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `macro_event_broker_core`.
- Used by: the `macro_event_broker` facade and composition roots.

## Checks

- `cargo check -p macro_event_broker_outbound --all-features --tests`
