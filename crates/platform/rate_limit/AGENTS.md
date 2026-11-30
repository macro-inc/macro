# rate_limit

## What it is

Part of shared infrastructure. Generic rate limiting over hashed keys in
Redis: a fixed-window counter (expires one window after its first count),
checked and rolled back atomically or spent several units at a time, and a
token bucket that lets bursts through while bounding the sustained rate.

## Start here

- `core/src/ports.rs`: `RateLimitPort` (atomic check/decrement),
  `RateLimitService` (ticket-returning `check_rate_limit` +
  `rollback_ticket`), `TokenBucketPort` (`take` one token) and
  `RateBudgetPort` (`spend` a cost) — read these before the implementation.
  `RateBudgetPort::spend` is for actions that cost more than one each: it adds
  the whole cost or none of it, and is not rolled back.
- `outbound/src/redis.rs`: the Redis-backed adapter for all three;
  `outbound/src/redis/token_bucket.lua` refills and takes in one script on
  Redis time, so processes with different clocks share one bucket. The
  counter opens a connection per call on a `redis::Client` (so does the cost
  spend there); the token bucket, and the cost spend for callers that spend
  per action (DSS's sync stream budget), run on a
  `redis::aio::ConnectionManager`, one shared connection, because a connection per take made a burst of concurrent takes
  wait hundreds of milliseconds each. The manager reconnects only after an I/O error and keeps
  any other failed connection setup (AUTH, SELECT, HELLO) until the process
  restarts; DSS's URL has no password or database, so setup sends none of
  those. Revisit before giving that URL a password or a database.
- `core/src/models.rs`: `RateLimitKey`/`RateLimitKeyBuilder` — callers
  build the key from whatever data should be rate-limited; the crate never
  interprets it.

## Scope

- Owns: the check/decrement/ticket protocol, cost spends, the token bucket,
  and their Redis implementation.
- Not here: what gets rate-limited or at what threshold — that's each
  caller's `RateLimitConfig` and key construction.

## Boundaries

- `rate_limit_core` owns the models, ports and check/rollback service;
  other cores depend on it directly. The facade preserves existing imports.
- `rate_limit_inbound` owns Axum integration. `RateLimitRejection` wraps the
  unchanged `RateLimitExceeded` domain error and responds with HTTP 429.
- `rate_limit_outbound` owns Redis operations and returns raw
  `RateLimitCheckResult` counts. The core service alone builds rollback
  tickets from those counts and its original key/config; ticket fields stay private.
- Used by: `dictation`, `contacts`, `webhook`, `call`, `notification`,
  `referral`, `gtm_invite`, `search_service` (token bucket),
  `services/document_storage_service`,
  `services/notification_service`, `services/contacts_service`,
  `services/authentication_service`.

## Recipes

- Rate-limit a new action: build a `RateLimitKey` with
  `RateLimitKeyBuilder` → call `check_rate_limit` before the action →
  `rollback_ticket` if the action then fails.
- Allow bursts but bound the rate: build a `RateLimitKey` → `take` from
  `TokenBucketPort` with a `TokenBucketConfig` (capacity, refill interval)
  before the action; there is no rollback, a taken token stays taken.
- Limit something counted in units (recipients, items): the same key and
  config → `RateBudgetPort::spend(key, config, cost)` before the action.

## Checks

- `cargo test -p rate_limit_core` and `cargo test -p rate_limit_inbound`.
- `cargo test -p rate_limit_outbound` (`SQLX_OFFLINE` unset), with an owned
  Redis at `REDIS_URL`.
- `cargo test -p rate_limit_core --features testing` to exercise the
  testing-only constructors in `core/src/models.rs`.
- Check the facade separately with no default features, `axum`, and `testing`.

## Related

- Rules: `.agents/rules/rust/architecture.md`
