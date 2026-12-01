# suggestion_generation_inbound

## What it is

Part of `suggestion_generation` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `suggestion_generation_core`.
- Used by: the `suggestion_generation` facade and composition roots.

## Checks

- `cargo check -p suggestion_generation_inbound --all-features --tests`
