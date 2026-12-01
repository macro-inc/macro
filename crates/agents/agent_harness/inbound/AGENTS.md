# agent_harness_inbound

## What it is

Part of `agent_harness` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_harness_core`.
- Used by: the `agent_harness` facade and composition roots.

## Checks

- `cargo check -p agent_harness_inbound --all-features --tests`
