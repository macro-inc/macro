# frecency

Frecency (frequency + recency) scoring for Search, Soup and other item lists,
computed in Postgres (`src/outbound/postgres.rs`) and persisted by the polling
aggregator (`src/inbound/polling_aggregator.rs`). Callers combine scores with
their own entity filters.

## Checks

- `cargo test -p frecency --all-features`
- `just integration_test` from this directory (the DynamoDB-backed cases).

## Gotchas

- Classify task completion from the selected option's stored category; the open-work filter excludes completed and canceled, never labels or one builtin UUID.

- Treat DATE property literals as non-matches; keep DATE filtering on Soup or
  OpenSearch instead of frecency.
