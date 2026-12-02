# saved_views_outbound

## What it is

Part of `saved_views` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `saved_views_core`.
- Used by: the `saved_views` facade and composition roots.

## Checks

- `cargo check -p saved_views_outbound --all-features --tests`
