# codex_cloud_agents_outbound

## What it is

Part of `codex_cloud_agents` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `codex_cloud_agents_core`.
- Used by: composition roots.

## Checks

- `cargo check -p codex_cloud_agents_outbound --all-features --tests`
