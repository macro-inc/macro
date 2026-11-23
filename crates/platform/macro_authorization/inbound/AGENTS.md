# macro_authorization_inbound

## What it is

Part of `macro_authorization` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `macro_authorization_core`.
- Used by: the `macro_authorization` facade and composition roots.

## Checks

- `cargo check -p macro_authorization_inbound --all-features --tests`
