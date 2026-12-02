# unfurl_inbound

## What it is

Part of `unfurl` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `unfurl_core`.
- Used by: the `unfurl` facade and composition roots.

## Checks

- `cargo check -p unfurl_inbound --all-features --tests`
