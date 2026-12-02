# email_outbound

## What it is

Part of `email` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `email_core`.
- Used by: the `email` facade and composition roots.

## Checks

- `cargo check -p email_outbound --all-features --tests`
