# webhook_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`webhook`](../AGENTS.md).

## Map

- `http_delivery`: Signed HTTP webhook delivery client.
- `http_validator`: HTTP webhook validation client.
- `pg_delivery_repository`: PostgreSQL webhook delivery repository.
- `pg_repository`: PostgreSQL webhook repository.
- `sqs_queue`: SQS-backed webhook event queue.
