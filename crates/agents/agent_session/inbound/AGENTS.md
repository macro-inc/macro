# agent_session_inbound

## What it is

Part of `agent_session` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_session_core`.
- Used by: the `agent_session` facade and composition roots.

## Checks

- `cargo check -p agent_session_inbound --all-features --tests`
