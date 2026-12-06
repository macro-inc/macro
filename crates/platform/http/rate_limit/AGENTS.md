# rate_limit

Role model for `pattern-redis`; keep it exemplary, change the skill when you change the shape.

Generic rate limiting over hashed keys in Redis. Callers build the key
(`RateLimitKeyBuilder`) and pick the threshold; the crate never interprets it. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- Count actions: `check_rate_limit` before the action, `rollback_ticket` if it
  then fails (a fixed window that expires one window after its first count).
- Allow bursts but bound the rate: `TokenBucketPort::take` with a
  `TokenBucketConfig`; no rollback. `token_bucket.lua` refills and takes on
  Redis time, so processes with different clocks share one bucket.
- Units (recipients, items): `RateBudgetPort::spend(key, config, cost)` adds the
  whole cost or none, and is not rolled back.
- Cap concurrent holders (open event streams): `ConcurrencyLimitPort::acquire`
  at start and on every renewal, `release` at the end; a dead holder stops
  counting when its lease (Redis server clock) lapses.

## Checks

- `cargo test -p rate_limit_core -p rate_limit_inbound -p rate_limit_outbound` with Redis at `REDIS_URL` (default
  `redis://127.0.0.1:6379`); `--features testing` for test-only constructors.

## Gotchas

- The counter opens a connection per call. The token bucket, and the cost spend
  for per-action callers (DSS's sync stream budget), share one
  `redis::aio::ConnectionManager`, because a connection per take made concurrent
  bursts wait hundreds of milliseconds each.
- The manager reconnects only after an I/O error and keeps any other failed
  setup (AUTH, SELECT, HELLO) until restart. DSS's URL has no password or
  database: revisit before adding either.
