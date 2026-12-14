# macro_cache_client

Redis-backed rate limiters for auth-adjacent flows (login codes, account creation,
passwordless, verification emails) and the `auth` cache helpers, including the
single-use mobile login sessions behind sign-in session codes. One module per limiter,
each behind its own Cargo feature; add a new one to `all` if it should ship by default.
General Redis operations → `macro_redis`.

## Checks

- `just rust-test -p macro_cache_client`: the `auth` tests need Redis, CI's on
  `127.0.0.1:6379` or `REDIS_URL`.

## Gotchas

- Code that must keep a key out of its errors (keys holding a session code or an email)
  calls `redis` directly: `macro_redis` names the key in its error context.
