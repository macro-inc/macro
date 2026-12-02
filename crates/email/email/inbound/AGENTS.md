# email_inbound

## What it is

Part of `email` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `email_core`.
- Used by: the `email` facade and composition roots.

## Checks

- `cargo check -p email_inbound --all-features --tests`
