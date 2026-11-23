# rate_limit_inbound

## What it is

Part of `rate_limit` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `rate_limit_core`.
- Used by: the `rate_limit` facade and composition roots.

## Checks

- `cargo check -p rate_limit_inbound --all-features --tests`
