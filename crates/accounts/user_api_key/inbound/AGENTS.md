# user_api_key_inbound

## What it is

Part of `user_api_key` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `user_api_key_core`.
- Used by: the `user_api_key` facade and composition roots.

## Checks

- `cargo check -p user_api_key_inbound --all-features --tests`
