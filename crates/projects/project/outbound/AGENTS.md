# project_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`project`](../AGENTS.md).

## Map

- `resources`: Adapters over the access and properties owning services.
- `event_publisher`: Initiative event publication through Macro's shared event broker.

## Boundaries

- `src/pg_initiative_repo/sql_types.rs` owns the private database access-level
  codec. Public signatures and policy use the domain permission type.
- Convert decoded rows before policy or public returns; keep SQL type names
  and query text unchanged.
