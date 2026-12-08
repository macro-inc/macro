---
pr: 14906
title: "fix(auth): count and check login codes under one address"
date: 2026-12-08
area: "auth"
crates:
  - "authentication_service"
  - "macro_cache_client"
  - "macro_redis"
paths:
  - "crates/clients/services/macro_cache_client/src/auth.rs"
  - "crates/clients/services/macro_cache_client/src/auth/test.rs"
  - "crates/clients/services/macro_cache_client/src/login_code_rate_limit.rs"
  - "crates/clients/vendors/macro_redis/src/incr.rs"
  - "services/authentication_service/src/api.rs"
  - "services/authentication_service/src/api/login_code_email.rs"
  - "services/authentication_service/src/api/login_code_email/test.rs"
  - "services/authentication_service/src/api/middleware/rate_limit/login_code.rs"
  - "services/authentication_service/src/api/middleware/rate_limit/login_code/test.rs"
  - "services/authentication_service/src/api/oauth/passwordless_callback.rs"
severity: user-facing
source: written
---

# fix(auth): count and check login codes under one address

[#14906](https://github.com/macro-inc/macro/pull/14906).

## Symptom

Email sign-in codes could be guessed far faster than the per-address limit
of 5 a minute and 100 a day allows: each percent-encoded spelling of an
address got a fresh limit while still reaching that address's code.

## Root cause

The login-code limiter keyed on the `email` query value after axum's decode;
`passwordless_callback.rs` ran `urlencoding::decode` on it a second time
before looking the code up. The address regex allows `%`, so `%256F` reached
the limiter as `%6f` and the lookup as `o`. The limiter also read the
counter before incrementing it, so concurrent requests all passed, and a
stored code accepted unlimited wrong guesses for its 10 minutes.

## Fix

One `LoginCodeEmail` (single decode, lowercase, validated, any `%` refused)
feeds both the limiter and the lookup. The limiter counts first in one Lua
script and refuses on any counter error. The code check is one Lua script
that deletes the code on its fifth wrong guess.

## How it was found

Code review of the login-code rate limiter and callback handler.

## Prevention

`login_code_email/test.rs` refuses double-encoded spellings (it fails on the
old double decode); `login_code/test.rs` covers the limits and refusing when
Redis is unreachable; `macro_cache_client` tests cover the wrong-guess cap
under concurrency and the atomic counter.

## Prior art

- [#7717](https://github.com/macro-inc/macro/pull/7717): made the callback's
  `email` parameter required; the address it checked was still decoded twice.
- [#9909](https://github.com/macro-inc/macro/pull/9909): made mobile session
  codes single-use with one atomic Redis script, the pattern reused here.
