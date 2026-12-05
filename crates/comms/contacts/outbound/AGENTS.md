# contacts_outbound

Part of Contacts: the adapters behind `contacts_core`'s ports. The Postgres repository, the SQS ingress queue, and the connection gateway notifier that announces graph changes. Family guide: [`contacts`](../AGENTS.md).

## Map

- `gateway`: Connection gateway notifier adapter.
- `ingress`: SQS-backed contacts ingress queue adapter.
- `names`: Existing viewer-aware user-name resolution behind the directory's name port.
- `picture_gateway`: Connection gateway notifier for user picture changes.
- `repository`: Database-backed contacts repository.

Details: [README.md](README.md).
