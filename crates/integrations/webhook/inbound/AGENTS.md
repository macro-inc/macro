# webhook_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`webhook`](../AGENTS.md).

## Map

- `axum_router`: Axum router for webhook APIs.
- `kafka_consumer`: Kafka consumer that feeds broker events into webhook ingestion.
- `kafka_stream_consumer`: Process-level Kafka consumer feeding the local webhook stream channel.
- `stream_router`: Axum SSE router for live webhook event streaming.
- `worker`: Inbound worker for queued webhook events.
- `topics`: Broker topics shared by every webhook consumption path.

## Stream heartbeat tests

- Keep the heartbeat callback test drain-based across unasserted beats; core
  stream tests separately cover broadcast delivery and replay.
- `topics` owns the shared subscription declaration for both Kafka consumers.
