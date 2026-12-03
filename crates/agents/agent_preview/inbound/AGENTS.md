# agent_preview_inbound

## What it is

Part of `agent_preview` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_preview_core`.
- Used by: composition roots.

## Checks

- `cargo check -p agent_preview_inbound --all-features --tests`
