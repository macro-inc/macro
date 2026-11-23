# stripe_inbox_outbound

## What it is

Part of `stripe_inbox` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `stripe_inbox_core`.
- Used by: the `stripe_inbox` facade and composition roots.

## Checks

- `cargo check -p stripe_inbox_outbound --all-features --tests`
