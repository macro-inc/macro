# external_chat_outbound

## What it is

Part of `external_chat` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `external_chat_core`.
- Used by: the `external_chat` facade and composition roots.

## Checks

- `cargo check -p external_chat_outbound --all-features --tests`
