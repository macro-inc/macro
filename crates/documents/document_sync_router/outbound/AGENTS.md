# document_sync_router_outbound

## What it is

Part of `document_sync_router` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `document_sync_router_core`.
- Used by: the `document_sync_router` facade and composition roots.

## Checks

- `cargo check -p document_sync_router_outbound --all-features --tests`
