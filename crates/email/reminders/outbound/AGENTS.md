# reminders_outbound

## What it is

Part of `reminders` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `reminders_core`.
- Used by: the `reminders` facade and composition roots.

## Checks

- `cargo check -p reminders_outbound --all-features --tests`
