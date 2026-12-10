# slack_integration_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`slack_integration`](../AGENTS.md).

## Map

- `gateway_notifier`: Requester-only gateway invalidation.
- `import_ledger`: Translation to the import domain's canonical ledger port.
- `pg_slack_import_repo`: PostgreSQL job and manifest persistence.
- `s3_storage`: Immutable, checksum-bound uploads and bounded streaming reads using the S3 SDK.
- `search_backfill`: Private gRPC adapter for scoped search-processing backfills.
- `sqs_queue`: SQS publication and worker delivery controls, including a separate DLQ path.
