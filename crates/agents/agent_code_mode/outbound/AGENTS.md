# agent_code_mode_outbound

## What it is

Part of `agent_code_mode` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_code_mode_core`.
- Used by: the `agent_code_mode` facade and composition roots.

## Checks

- `cargo check -p agent_code_mode_outbound --all-features --tests`
