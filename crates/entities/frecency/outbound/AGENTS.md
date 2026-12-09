# frecency_outbound

Part of frecency scoring: the adapters behind `frecency_core`'s ports. The Postgres storage (feature `postgres`) and `DefaultTime`, the system clock. Family guide: [`frecency`](../AGENTS.md).

## Map

- `postgres`: This module provides the implementation for storing frecency data in postgres
- `time`: this module provides an impl of [TimeGetter] suitable for most use cases

## Start here

- `src/postgres.rs`: the SQL-side scoring adapter.
- `src/postgres/dynamic.rs`: filter translation to SQL (recursive CTEs via
  the `recursion` crate).

## Checks

- `cargo test -p frecency_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Treat DATE property literals as non-matches; keep DATE filtering on Soup or
  OpenSearch instead of frecency.
