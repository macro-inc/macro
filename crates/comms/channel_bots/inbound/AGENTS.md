# channel_bots_inbound

## What it is

Part of `channel_bots` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `channel_bots_core`.
- Used by: the `channel_bots` facade and composition roots.

## Checks

- `cargo check -p channel_bots_inbound --all-features --tests`
