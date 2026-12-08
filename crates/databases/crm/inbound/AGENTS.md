# crm_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`crm`](../AGENTS.md).

## Map

- `axum_extractors`: Axum extractors specific to the CRM domain.
- `axum_router`: Axum router for CRM endpoints.
- `call_archived`: Kafka consumer linking archived calls to CRM records.
- `toolset`: Toolset inbound adapter for the CRM domain.
- `pipelines`: Pipeline routes.
- `pipeline_workflows`: Pipeline entry, field, saved-view sort and CSV routes addressed by name.
- `record_merge`: Merge review and commit routes.
- `mailbox_removal`: Removing what one mailbox alone added, and the CRM Trash.

## Boundaries

- Existing extractor PostgreSQL tests retain their original axum gate and
  use the real provider through a dev-dependency on `crm_outbound`.
