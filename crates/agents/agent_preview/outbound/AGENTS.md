# agent_preview_outbound

## What it is

Part of `agent_preview` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_preview_core`.
- Used by: the `agent_preview` facade and composition roots.

## Checks

- `cargo check -p agent_preview_outbound --all-features --tests`
