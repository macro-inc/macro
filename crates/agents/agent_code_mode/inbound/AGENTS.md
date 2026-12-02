# agent_code_mode_inbound

## What it is

Part of `agent_code_mode` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_code_mode_core`.
- Used by: the `agent_code_mode` facade and composition roots.

## Checks

- `cargo check -p agent_code_mode_inbound --all-features --tests`
