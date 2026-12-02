# soup_inbound

## What it is

Part of `soup` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `soup_core`.
- Used by: the `soup` facade and composition roots.

## Checks

- `cargo check -p soup_inbound --all-features --tests`
