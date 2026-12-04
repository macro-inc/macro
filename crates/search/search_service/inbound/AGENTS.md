# search_service_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`search_service`](../AGENTS.md).

## Map

- `api`

## Boundaries

- Reads through `search_service_core::adapters::SearchAdapters` for CRM search,
  property enrichment, and the host's authorization service.
- Used by `document_storage_service`, which composes the concrete adapters.
