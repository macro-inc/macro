# time_tracking_outbound

## What it is

Part of `time_tracking` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `time_tracking_core`.
- Used by: the `time_tracking` facade and composition roots.

## Checks

- `cargo check -p time_tracking_outbound --all-features --tests`
