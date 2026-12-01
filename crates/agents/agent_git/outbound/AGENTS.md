# agent_git_outbound

## What it is

Part of `agent_git` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_git_core`.
- Used by: the `agent_git` facade and composition roots.

## Checks

- `cargo check -p agent_git_outbound --all-features --tests`
