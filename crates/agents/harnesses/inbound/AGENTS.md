# harnesses_inbound

## What it is

Part of `harnesses` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `harnesses_core`.
- Used by: the `harnesses` facade and composition roots.

## Checks

- `cargo check -p harnesses_inbound --all-features --tests`
