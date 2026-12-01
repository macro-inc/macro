# web_search_outbound

## What it is

Part of `web_search` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `web_search_core`.
- Used by: the `web_search` facade and composition roots.

## Checks

- `cargo check -p web_search_outbound --all-features --tests`
