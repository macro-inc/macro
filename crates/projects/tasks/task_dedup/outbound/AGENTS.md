# task_dedup_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`task_dedup`](../AGENTS.md).

## Map

- `cohere`: Cohere reranker adapter for task duplicate detection.
- `connection_gateway`: Connection-gateway live-update adapter.
- `judge`: Duplicate judge adapters.
- `postgres`: Postgres adapters for task duplicate detection.
