# last_online_tracker_inbound

## What it is

Part of `last_online_tracker` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `last_online_tracker_core`.
- Used by: the `last_online_tracker` facade and composition roots.

## Checks

- `cargo check -p last_online_tracker_inbound --all-features --tests`
