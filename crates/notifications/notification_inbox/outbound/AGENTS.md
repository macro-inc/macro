# notification_inbox_outbound

## What it is

Part of `notification_inbox` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `notification_inbox_core`.
- Used by: the `notification_inbox` facade and composition roots.

## Checks

- `cargo check -p notification_inbox_outbound --all-features --tests`
