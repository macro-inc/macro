# scheduled_action_outbound

## What it is

Part of `scheduled_action` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `scheduled_action_core`.
- Used by: the `scheduled_action` facade and composition roots.

## Checks

- `cargo check -p scheduled_action_outbound --all-features --tests`
