# agent_changes_outbound

## What it is

Part of `agent_changes` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_changes_core`.
- Used by: the `agent_changes` facade and composition roots.

## Checks

- `cargo check -p agent_changes_outbound --all-features --tests`
