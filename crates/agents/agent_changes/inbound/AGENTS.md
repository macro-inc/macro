# agent_changes_inbound

## What it is

Part of `agent_changes` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_changes_core`.
- Used by: the `agent_changes` facade and composition roots.

## Checks

- `cargo check -p agent_changes_inbound --all-features --tests`
