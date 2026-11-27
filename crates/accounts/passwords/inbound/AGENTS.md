# passwords_inbound

## What it is

Part of `passwords` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `passwords_core`.
- Used by: the `passwords` facade and composition roots.

## Checks

- `cargo check -p passwords_inbound --all-features --tests`
