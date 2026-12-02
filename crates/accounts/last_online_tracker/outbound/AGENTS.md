# last_online_tracker_outbound

## What it is

Part of `last_online_tracker` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `last_online_tracker_core`.
- Used by: the `last_online_tracker` facade and composition roots.

## Checks

- `cargo check -p last_online_tracker_outbound --all-features --tests`
