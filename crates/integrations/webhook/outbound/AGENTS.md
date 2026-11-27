# webhook_outbound

## What it is

Part of `webhook` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `webhook_core`.
- Used by: the `webhook` facade and composition roots.

## Checks

- `cargo check -p webhook_outbound --all-features --tests`
