# github_pull_requests_outbound

## What it is

Part of `github_pull_requests` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `github_pull_requests_core`.
- Used by: the `github_pull_requests` facade and composition roots.

## Checks

- `cargo check -p github_pull_requests_outbound --all-features --tests`
