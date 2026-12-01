# cursor_cloud_agents_outbound

## What it is

Part of `cursor_cloud_agents` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `cursor_cloud_agents_core`.
- Used by: the `cursor_cloud_agents` facade and composition roots.

## Checks

- `cargo check -p cursor_cloud_agents_outbound --all-features --tests`
