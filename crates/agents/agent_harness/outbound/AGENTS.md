# agent_harness_outbound

## What it is

Part of `agent_harness` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_harness_core`.
- Used by: the `agent_harness` facade and composition roots.

## Checks

- `cargo check -p agent_harness_outbound --all-features --tests`
