# dictation_inbound

## What it is

Part of `dictation` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `dictation_core`.
- Used by: the `dictation` facade and composition roots.

## Checks

- `cargo check -p dictation_inbound --all-features --tests`
