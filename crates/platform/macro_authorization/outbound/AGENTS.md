# macro_authorization_outbound

## What it is

Part of `macro_authorization` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `macro_authorization_core`.
- Used by: the `macro_authorization` facade and composition roots.

## Checks

- `cargo check -p macro_authorization_outbound --all-features --tests`
