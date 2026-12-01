# team_agents_inbound

## What it is

Part of `team_agents` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `team_agents_core`.
- Used by: the `team_agents` facade and composition roots.

## Checks

- `cargo check -p team_agents_inbound --all-features --tests`
