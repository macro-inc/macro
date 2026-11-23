# documents_outbound

## What it is

Document PostgreSQL, storage, editing-worker, sync and lexical adapters.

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

- `cargo test -p documents_outbound --all-features` with `SQLX_OFFLINE`
  unset and separately owned migrated MacroDB and Redis resources.
- Fixtures remain in the facade directory; keep relative fixture and
  embedded snapshot paths valid when moving source.
