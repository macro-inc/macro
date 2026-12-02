# agent_inmem_inbound

## What it is

Part of `agent_inmem` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_inmem_core`.
- Used by: the `agent_inmem` facade and composition roots.

## Checks

- `cargo check -p agent_inmem_inbound --all-features --tests`
