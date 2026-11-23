# github_pull_requests_inbound

## What it is

Part of `github_pull_requests` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `github_pull_requests_core`.
- Used by: the `github_pull_requests` facade and composition roots.

## Checks

- `cargo check -p github_pull_requests_inbound --all-features --tests`
