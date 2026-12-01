# bots_inbound

## What it is

Part of `bots` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `bots_core`.
- Used by: the `bots` facade and composition roots.

## Checks

- `cargo check -p bots_inbound --all-features --tests`
