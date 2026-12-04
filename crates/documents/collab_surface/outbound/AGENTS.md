# collab_surface_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`collab_surface`](../AGENTS.md).

## Map

- `document_ids`: The document id namespace, which surfaces share in sync-service, read through macro_db_client's helper for the…
- `pg_collab_surface_repo`: PostgreSQL implementation of the `CollabSurfaceRepo` port.
- `surface_init`: Sync-service session initializer backed by lexical-service and sync-service HTTP clients.
