# favorites_inbound

## What it is

Part of `favorites` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `favorites_core`.
- Used by: the `favorites` facade and composition roots.

## Checks

- `cargo check -p favorites_inbound --all-features --tests`
