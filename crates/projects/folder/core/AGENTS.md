# folder_core

The domain: models, ports and services. No I/O. Family guide: [`folder`](../AGENTS.md).

## Map

- `activity`: Event-to-activity mappings for this domain.
- `duplicate`: Folder duplication through the unified entity-mutation vocabulary.
- `entity_mutation`: Unified entity-mutation capability impls.
- `events`: Kafka event models for the `macro.projects` topic.
- `models`: Domain-owned project models.
- `response`: Domain-owned project response types.
- `ports`: Port definitions for the projects domain.
- `service`: Concrete project service composition.
- `upload`: Project folder-upload helpers.

## Boundaries

- Broker events and ports come from `macro_event_broker_core`; Kafka adapters
  stay in composition roots.
  `entity_access_management_core` with `ports`; no adapter in the family.
- Keep repository integration tests in `../outbound/`; core tests use port fakes.
