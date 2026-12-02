# slack_integration_inbound

## What it is

Part of `slack_integration` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `slack_integration_core`.
- Used by: the `slack_integration` facade and composition roots.

## Checks

- `cargo check -p slack_integration_inbound --all-features --tests`
