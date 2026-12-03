# time_tracking_inbound

## What it is

Part of `time_tracking` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `time_tracking_core`.
- Used by: composition roots.

## Checks

- `cargo check -p time_tracking_inbound --all-features --tests`
