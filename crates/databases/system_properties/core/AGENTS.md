# system_properties_core

The domain: models, ports and services. No I/O. Family guide: [`system_properties`](../AGENTS.md).

## Map

- `model`: Domain models for system properties.
- `port`: Port definitions for system properties.
- `service`: Service layer for system properties.
- `legacy_status_write`: deprecated; counts Status writes that name a system
  option (mapped to the task's catalog by
  `properties_outbound::status_facts::task_catalog_status_option`).
  Delete it once `tasks.status.legacy_writes` stays at zero.

## Boundaries

- Owns models, validation, and service ports for system-managed properties.
