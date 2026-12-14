# stream

## What it is

Shared infrastructure for durable payload streams: Redis stores ordered items
and lifecycle notifications, PostgreSQL indexes active streams, and a manager
merges an entity's streams for each subscriber. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Start here

- `core/src/traits.rs`: the stream port(s) consumers implement against.
- `core/src/types.rs`: stream entry and cursor types.
- `outbound/src/redis_pg/`: Redis storage and PostgreSQL active-stream indexing.
- `cli/src/bin/stream_stdin/main.rs`: a local-only CLI for piping stdin lines onto a stream, handy
  for manual testing against local Redis and PostgreSQL.

## Scope

- Owns: append/read/close and subscription contracts, their shared stream-key
  representation, and the Redis/PostgreSQL adapters.
- Not here: Kafka topics or `macro_event_broker` — this is for services that
  want an ordered, consumer-group log without a full Kafka dependency.

## Boundaries

- `stream_core` owns the same public models, ports, key parsing/formatting and
  stream-writing extension. `stream_outbound` owns Redis and SQLx, including
  mapping provider errors to the unchanged domain storage-error text.
- Used by: `services/agent_harness_service`, `services/connection_gateway_service`.

## Checks

- `just rust-test -p stream_core` for pure key and domain tests.
- `just rust-test -p stream_outbound` includes the seven SQLx query tests; bind a
  verified owned database endpoint, never an ambient/default database.
- `just crates/platform/events/stream/test_integration` — starts a local Redis container via
  the `redis-test` feature, for the `#[ignore]`d integration tests.
- Run integration tests only with separately owned Redis/PostgreSQL resources;
  the recipe's default container is not an ownership guarantee.
- Preserve the existing schema descriptions on stream DTOs; their narrow
  documentation lint expectations avoid changing generated API specs.

## Related

- Rules: `.agents/rules/rust/architecture.md`
