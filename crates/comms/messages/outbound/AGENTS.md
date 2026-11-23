# messages_outbound

## What it is

Part of `messages` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `messages_core`.
- Used by: the `messages` facade and composition roots.

## Checks

- `cargo check -p messages_outbound --all-features --tests`
