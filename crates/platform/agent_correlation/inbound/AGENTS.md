# agent_correlation_inbound

## What it is

Part of `agent_correlation` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_correlation_core`.
- Used by: the `agent_correlation` facade and composition roots.

## Checks

- `cargo check -p agent_correlation_inbound --all-features --tests`
