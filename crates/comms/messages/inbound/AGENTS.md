# messages_inbound

## What it is

Part of `messages` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `messages_core`.
- Used by: the `messages` facade and composition roots.

## Checks

- `cargo check -p messages_inbound --all-features --tests`
