# ai_chat_outbound

## What it is

Part of `ai_chat` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `ai_chat_core`.
- Used by: the `ai_chat` facade and composition roots.

## Checks

- `cargo check -p ai_chat_outbound --all-features --tests`
