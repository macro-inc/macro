# system_status_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`system_status`](../AGENTS.md).

## Map

- `connection_gateway_broadcaster`: Pushes the current status to every open app through the connection gateway.
- `pg_system_status_repo`: PostgreSQL implementation of the `SystemStatusRepo` port.
