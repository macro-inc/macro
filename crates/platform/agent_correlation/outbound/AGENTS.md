# agent_correlation_outbound

## What it is

Part of `agent_correlation` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_correlation_core`.
- Used by: the `agent_correlation` facade and composition roots.

## Checks

- `cargo check -p agent_correlation_outbound --all-features --tests`
