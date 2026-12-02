# team_agents_outbound

## What it is

Part of `team_agents` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `team_agents_core`.
- Used by: the `team_agents` facade and composition roots.

## Checks

- `cargo check -p team_agents_outbound --all-features --tests`
