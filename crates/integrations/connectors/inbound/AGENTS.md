# connectors_inbound

## What it is

Part of `connectors` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `connectors_core`.
- Used by: the `connectors` facade and composition roots.

## Checks

- `cargo check -p connectors_inbound --all-features --tests`
