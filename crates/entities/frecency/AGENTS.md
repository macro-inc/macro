# frecency

Frecency (frequency + recency) scoring for Search, Soup and other item lists,
computed in Postgres (`outbound/src/postgres.rs`) and persisted by the polling
aggregator (`inbound/src/polling_aggregator.rs`). Callers combine scores with
their own entity filters. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p frecency_core -p frecency_inbound -p frecency_outbound --all-features`
- `just integration_test` from this directory (the DynamoDB-backed cases).

## Gotchas

- Treat DATE property literals as non-matches; keep DATE filtering on Soup or
  OpenSearch instead of frecency.
