# webhook_inbound

## What it is

Part of `webhook` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `webhook_core`.
- Used by: the `webhook` facade and composition roots.

## Checks

- `cargo check -p webhook_inbound --all-features --tests`

## Stream heartbeat tests

- Keep the heartbeat callback test drain-based across unasserted beats; core
  stream tests separately cover broadcast delivery and replay.
- `topics` owns the shared subscription declaration for both Kafka consumers.
