# call_core

The domain: models, ports and services. No direct adapter I/O. Family guide: [`call`](../AGENTS.md).

## Map

- `activity`: Event-to-activity mappings for this domain.
- `events`: Kafka event contracts for call lifecycle events.
- `notification_events`: Public call notifications for access-checked subscribers.
- `models`: Domain models for calls.
- `soup`: Conversion into the Soup wire model.
- `entity_mutation`: Unified entity-mutation capability impls.
- `ports`: Port traits for calls.
- `service`: Service orchestration for calls.
- `meetings`: Persistent meeting invitations and guest models.
- `records`: Provider-independent durable call entities and optional resources.
- `imports`: Authorized ingestion and owner-scoped reads of imported calls.

## Boundaries

- Models, lifecycle and access policy use canonical core contracts with defaults
  disabled. `ports` enables services, import entry points and typed authorization.
  Schema and orchestration dependencies can have transitive I/O activation;
  this boundary excludes direct adapter imports, not the entire transitive closure.
- `test-utils` is default-off and supplies generated mock ports plus a test-only
  delegation to the private production enrollment helper. Adapter dev-dependencies
  opt in; keep SQLx fixtures, pools and adapters out of core tests.
