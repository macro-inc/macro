# codex_cloud_agents_inbound

## What it is

Part of `codex_cloud_agents` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `codex_cloud_agents_core`.
- Used by: the `codex_cloud_agents` facade and composition roots.

## Checks

- `cargo check -p codex_cloud_agents_inbound --all-features --tests`
