# hosted_runtimes_inbound

## What it is

Part of `hosted_runtimes` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `hosted_runtimes_core`.
- Used by: the `hosted_runtimes` facade and composition roots.

## Checks

- `cargo check -p hosted_runtimes_inbound --all-features --tests`
