# properties_core

The domain: models, ports and services. No I/O. Family guide: [`properties`](../AGENTS.md).

## Map

- `activity`: Event-to-activity mappings for this domain.
- `error`: Domain error types for properties.
- `events`: Kafka event models for the `macro.properties` topic.
- `managed`: Team definitions another feature owns, which the generic property writes (REST and GraphQL) must not create or…
- `metadata`: Read-only metadata properties computed on-the-fly from entity data.
- `model`: Domain models for properties.
- `ports`: Port definitions (traits) for properties.
- `service`: Service trait for properties.
- `service_impl`: Service implementation for properties.
- `status_options`: Editing personal and team Status catalogs; editing a built-in edits the named catalog's copy.
- `status_repoints`: The background job that moves a switched catalog's tasks to its copies, in small batches.
- `database_definition_writer`: Atomic schema composition for database-owned definitions.
- `database_cell_writer`: Atomic cell writes for database rows, and the transaction they share.
- `database_option_writer`: Atomic option writes for database select and tag properties.
- `tag_color`: The fixed tag color palette the AI may choose from, and that new options take their colors from by position.

## Domain contracts

- `model.rs` owns the typed property receipts and canonical target keys;
  `service_impl.rs` owns validation, permissions and post-commit events.
- `error::InvalidStoredPropertyValue` is the same hidden marker returned by
  persistence adapters and inspected by the service; do not duplicate it.
- Repository adapters build `EntityPropertyOptionSelection` through
  `from_persistence`; the receipt remains private and is omitted from responses.
- `tag_color::TagColor` is re-exported by the core;
  `ai_tools` enables its JSON schema, and `mock` exposes port mocks.

- Entity-access receipts and broker events use the canonical `entity_access_core`
  (`ports`) and `macro_event_broker_core` contracts with defaults disabled.
  Adapter and composition activation remains outside this core.
- Activity event mappings use the same ungated `activity_core` models with
  defaults disabled; delivery and consumer features stay on adapter edges.
