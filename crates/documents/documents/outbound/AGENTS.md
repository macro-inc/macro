# documents_outbound

Document PostgreSQL, storage, editing-worker, sync and lexical adapters. Family guide: [`documents`](../AGENTS.md).

## Map

- `adapters`: The production adapters behind the document routes and tools.
- `document_sync`: Sync-service implementation of the collaborative document storage port.
- `document_bytes_upload`: Outbound adapter for uploading document bytes to presigned object-storage URLs.
- `editing_activity`: Redis storage for shared document editing-session inactivity windows.
- `editing_worker_client`: Outbound adapter for the AI editing worker.
- `import_copies`: Statements an import runs on its own Pending document copies inside the import's transaction.
- `lexical_comment_marks`: Lexical-service lookup of the live text a comment mark covers.
- `markdown_init`: Outbound adapter for initializing markdown content through lexical-service and sync-service.
- `mention_tracker`: Outbound adapter for recording the mentions embedded in document content.
- `pg_document_repo`: PostgreSQL implementation of the `DocumentRepo` port.
- `pg_released_attachments`: PostgreSQL implementation of the released-attachment queue (`ReleasedAttachmentRepo`).
- `s3_document_files`: Files of single-file documents kept as document versions: the newest version's bytes in the document storage b…
- `s3_markdown_source`: S3 adapter for reading uploaded markdown source bytes.
- `s3_upload_url`: S3 adapter for generating presigned upload URLs and direct S3 storage operations.
- also: `s3_utf8_object_reader`, `scan_state_file`, `sync_service_probe`, `document_purge`, `markdown_text`, `signing_mode`, `clients`

## Boundaries

- `clients` owns the sync/lexical wrappers that implement core ports;
  wrappers share the existing client handles and configuration.
- `pg_document_repo::sql_types` owns private permission codecs. Convert
  storage values back to public enums before domain policy/comparisons;
  keep SQL/cache strings and existing string/text-array binds unchanged.
- `signing_mode` delegates the existing local-AWS lookup for every URL.
- Markdown initializer tests use local port mocks; the live Markdown test
  still exercises the real lexical HTTP adapter through wiremock.

## Checks

- `just rust-test -p documents_outbound --all-features` with `SQLX_OFFLINE`
  unset and separately owned migrated MacroDB and Redis resources.
- Fixtures remain in the family root; keep relative fixture and
  embedded snapshot paths valid when moving source.
