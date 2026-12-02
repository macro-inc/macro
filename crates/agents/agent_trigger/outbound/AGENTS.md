# agent_trigger_outbound

## What it is

Part of `agent_trigger` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_trigger_core`.
- Used by: the `agent_trigger` facade and composition roots.

## Checks

- `cargo check -p agent_trigger_outbound --all-features --tests`
