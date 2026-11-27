# github_outbound

## What it is

Part of `github` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `github_core`.
- Used by: the `github` facade and composition roots.

## Checks

- `cargo check -p github_outbound --all-features --tests`

The sync client resolves task-comment URLs from the deployment environment and
frontend port on each request; keep the production, development, and local URL
behavior unchanged.
