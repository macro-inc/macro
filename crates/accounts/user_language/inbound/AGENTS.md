# user_language_inbound

## What it is

Part of `user_language` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `user_language_core`.
- Used by: the `user_language` facade and composition roots.

## Checks

- `cargo check -p user_language_inbound --all-features --tests`
