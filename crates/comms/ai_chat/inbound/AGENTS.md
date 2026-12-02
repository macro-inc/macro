# ai_chat_inbound

## What it is

Part of `ai_chat` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `ai_chat_core`.
- Used by: the `ai_chat` facade and composition roots.

## Checks

- `cargo check -p ai_chat_inbound --all-features --tests`
