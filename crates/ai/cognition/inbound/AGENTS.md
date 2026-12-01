# cognition_inbound

## What it is

Part of `cognition` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `cognition_core`.
- Used by: the `cognition` facade and composition roots.

## Checks

- `cargo check -p cognition_inbound --all-features --tests`
