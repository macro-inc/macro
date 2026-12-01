# scheduled_action_inbound

## What it is

Part of `scheduled_action` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `scheduled_action_core`.
- Used by: the `scheduled_action` facade and composition roots.

## Checks

- `cargo check -p scheduled_action_inbound --all-features --tests`
