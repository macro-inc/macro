# agent_egress_inbound

## What it is

Part of `agent_egress` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_egress_core`.
- Used by: the `agent_egress` facade and composition roots.

## Checks

- `cargo check -p agent_egress_inbound --all-features --tests`
