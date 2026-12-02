# external_chat_inbound

## What it is

Part of `external_chat` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `external_chat_core`.
- Used by: the `external_chat` facade and composition roots.

## Checks

- `cargo check -p external_chat_inbound --all-features --tests`
