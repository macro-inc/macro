# user_language_outbound

## What it is

Part of `user_language` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `user_language_core`.
- Used by: the `user_language` facade and composition roots.

## Checks

- `cargo check -p user_language_outbound --all-features --tests`
