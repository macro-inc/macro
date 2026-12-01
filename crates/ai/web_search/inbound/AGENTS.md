# web_search_inbound

## What it is

Part of `web_search` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `web_search_core`.
- Used by: the `web_search` facade and composition roots.

## Checks

- `cargo check -p web_search_inbound --all-features --tests`
