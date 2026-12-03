# search_service_inbound

## What it is

Part of `search_service` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Reads through `search_service_core::adapters::SearchAdapters` for CRM search,
  property enrichment, and the host's authorization service.
- Used by `document_storage_service`, which composes the concrete adapters.

## Checks

- `cargo check -p search_service_inbound --all-features --tests`
