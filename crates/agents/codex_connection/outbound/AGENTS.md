# codex_connection_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`codex_connection`](../AGENTS.md).

## Map

- `cipher`: AWS KMS envelope encryption for arbitrarily sized OAuth payloads.
- `postgres`: PostgreSQL owner transaction locking and encrypted state persistence.
