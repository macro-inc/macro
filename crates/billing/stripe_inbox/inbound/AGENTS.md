# stripe_inbox_inbound

## What it is

Part of `stripe_inbox` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `stripe_inbox_core`.
- Used by: the `stripe_inbox` facade and composition roots.

## Checks

- `cargo check -p stripe_inbox_inbound --all-features --tests`
