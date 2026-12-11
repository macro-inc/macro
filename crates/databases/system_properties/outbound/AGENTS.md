# system_properties_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`system_properties`](../AGENTS.md).

## Map

- `pgpool`: PostgreSQL implementation for system properties repository.
- `time_logged`: The Time logged total on a task, written inside the time tracking repository's transactions.

## Boundaries

- Owns PostgreSQL query and error mapping for system properties.
- Status writes store the value's group and source with it through
  `properties_outbound::status_facts`, the shared rules every Status writer uses.
- Time logged is written under the caller's task lock, in the caller's transaction.
