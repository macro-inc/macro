# search_service_outbound

## What it is

Part of `search_service` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `search_service_core`.
- Used by: composition roots.

## Checks

- `cargo check -p search_service_outbound --all-features --tests`
