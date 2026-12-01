# agent_git_inbound

## What it is

Part of `agent_git` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_git_core`.
- Used by: the `agent_git` facade and composition roots.

## Checks

- `cargo check -p agent_git_inbound --all-features --tests`
