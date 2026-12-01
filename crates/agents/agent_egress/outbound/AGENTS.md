# agent_egress_outbound

## What it is

Part of `agent_egress` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_egress_core`.
- Used by: the `agent_egress` facade and composition roots.

## Checks

- `cargo check -p agent_egress_outbound --all-features --tests`
