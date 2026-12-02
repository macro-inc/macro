# suggestions_inbound

## What it is

Part of `suggestions` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `suggestions_core`.
- Used by: the `suggestions` facade and composition roots.

## Checks

- `cargo check -p suggestions_inbound --all-features --tests`
