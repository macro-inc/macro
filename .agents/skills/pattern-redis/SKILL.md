---
name: pattern-redis
description: "What Redis is used for here and how — rate limits, short-lived token caches, debounce windows, cross-instance relay, Redis Streams — and the in-process alternatives (single_flight, cached). Load before adding a cache, rate limit, counter, expiring key, or Redis client, or when deciding whether state belongs in Redis or Postgres."
---

# Redis pattern

Redis holds state that may be lost: a lost key costs a recomputation, a
refetch, or a new window, never data. Anything that must survive, be
consistent with a write, or decide ownership lives in Postgres
([pattern-sqlx](../pattern-sqlx/SKILL.md)); agent session locks and
claims are rows, not Redis keys.

## Role model

`crates/platform/http/rate_limit`: Redis behind domain ports (`RateLimitPort`,
`TokenBucketPort`, `RateBudgetPort`) and atomic Lua on Redis time.

Don't copy: raw `macro_redis` calls from a domain service, or Redis keys used
for ownership or locks (those are Postgres rows).

## Uses and where to copy

| Use | Copy |
| --- | --- |
| Rate limit (fixed window, token bucket, cost budget) | `crates/platform/http/rate_limit` (`RateLimitPort`, `TokenBucketPort`, `RateBudgetPort`; Lua on Redis time in `outbound/src/redis/token_bucket.lua`) |
| Auth-flow limits (login codes, sign-up) | `crates/clients/services/macro_cache_client`, one feature per limiter |
| Cached provider token with expiry | `crates/email/google_token/src/lib.rs`, `crates/integrations/github/outbound/src/github_auth_client.rs` |
| Best-effort debounce or activity window | `crates/documents/documents/outbound/src/editing_activity.rs` (`SET NX` with expiry) |
| Batching or digest windows | `crates/notifications/notification/outbound/src/digest_batcher.rs` (sorted set) |
| Cross-instance relay of pushes | `services/connection_gateway_service/src/service/redis.rs` (pub/sub) |
| Ordered log with consumer groups and acks | `crates/platform/events/stream`, `crates/ai/sessions/agent_session_realtime/outbound/src/redis_stream.rs` |
| Basic get/set/incr/delete helpers | `crates/clients/vendors/macro_redis` |

## How we do it

- The Redis client lives in an outbound adapter behind a domain port; domain
  code never imports `redis` (CS-51).
- The URL is config: `database_env_vars::RedisUri` on the service's
  `MacroConfig` ([pattern-config](../pattern-config/SKILL.md)).
- Share a connection: `redis::aio::MultiplexedConnection` or `ConnectionManager`
  built once and cloned. A connection per call made bursts of token-bucket takes
  wait hundreds of milliseconds each ([rate_limit](../../../crates/platform/http/rate_limit/AGENTS.md)).
- Every key has a TTL and a namespaced, versioned prefix
  (`agent_session_log:v1`). Hash or omit anything sensitive in key names; keys
  holding a session code or an email call `redis` directly because
  `macro_redis` puts the key in its errors.
- Multi-step read-modify-write is one Lua script or one atomic command, not
  `GET` then `SET`.

## In-process alternatives

- Overlapping identical lookups in one process: `single_flight::SingleFlight`
  (permission lookups use it).
- A short-lived memoized result in one process: the `cached` crate around a
  private function, as `crates/entities/access/entity_access/outbound/src/pg_access_repo/queries.rs`
  does. Its staleness is a product decision; the channel roster cache is up to
  ten seconds old and callers that need current members read uncached.

## Gotchas

- A cache in front of Postgres is a second source of truth; prefer an index or
  a better query first ([`query-writing`](../query-writing/SKILL.md)), and
  invalidate on the owning write, not on a timer alone.
- Redis pub/sub drops messages when a subscriber is slow or reconnecting; use a
  Stream when delivery must be acknowledged.
- Locally, Redis comes up with `just run_dbs -d`; CI's is on
  `127.0.0.1:6379` (override with `REDIS_URL` in tests that read it).

## Test

Domain code is tested with a fake of the port. Adapter tests that need Redis
are marked and run against the local instance (`cargo test -p macro_cache_client`,
`just crates/platform/events/stream/test_integration` for Streams).
