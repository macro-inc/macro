# agent_inmem_outbound

## What it is

Part of `agent_inmem` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_inmem_core`.
- Used by: the `agent_inmem` facade and composition roots.

## Checks

- `cargo check -p agent_inmem_outbound --all-features --tests`
