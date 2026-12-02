# memory_inbound

## What it is

Part of `memory` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `memory_core`.
- Used by: the `memory` facade and composition roots.

## Checks

- `cargo check -p memory_inbound --all-features --tests`
