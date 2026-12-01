# agent_runtime_protocol_outbound

## What it is

Part of `agent_runtime_protocol` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_runtime_protocol_core`.
- Used by: the `agent_runtime_protocol` facade and composition roots.

## Checks

- `cargo check -p agent_runtime_protocol_outbound --all-features --tests`
