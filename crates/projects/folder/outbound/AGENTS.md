# folder_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`folder`](../AGENTS.md).

## Map

- `dynamo_bulk_upload`: DynamoDB bulk-upload request adapter.
- `pg_project_repo`: PostgreSQL project repository.
- `s3_upload_urls`: S3 project-upload URL adapter.
- `sha_counter`: Redis content-hash counter adapter.
- `sqs_search_indexer`: Kafka search-cleanup and SQS document-deletion adapter.

## Boundaries

- `src/pg_project_repo/sql_types.rs` owns private database codecs; public
  access levels and link sharing remain the domain declarations.
- Convert decoded rows to domain values before policy, ordering, or public
  returns; keep SQL type names and query text unchanged.

## Checks

- `just rust-test -p folder_outbound`: PostgreSQL integration
  coverage, including duplication through the public core service and ports.
  Fixtures live in `fixtures/`; SQLX_OFFLINE must be unset and MacroDB available.
