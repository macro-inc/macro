# document_sync_router_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`document_sync_router`](../AGENTS.md).

## Map

- `do_downstream`: `DownstreamFactory` that dials the Cloudflare Durable Object sync-service, one websocket per `(connection, d…
