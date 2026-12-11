---
pr: 668
title: "fix(auth): cap new email-code sign-ups across the service"
date: 2026-12-10
area: "auth"
crates:
  - "authentication_service"
  - "macro_cache_client"
  - "macro_redis"
  - "web"
  - "sdk"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/clients/services/macro_cache_client/Cargo.toml"
  - "crates/clients/services/macro_cache_client/src/email_code_signup_rate_limit.rs"
  - "crates/clients/services/macro_cache_client/src/lib.rs"
  - "crates/clients/vendors/macro_redis/Cargo.toml"
  - "crates/clients/vendors/macro_redis/src/incr.rs"
  - "crates/clients/vendors/macro_redis/src/incr/sliding_windows.lua"
  - "crates/clients/vendors/macro_redis/src/incr/test.rs"
  - "docs/agent-guide/login.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "postmortems/2026/2026-12-10-pr668-cap-new-email-code-sign-ups-across-the-service.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/login/passwordless.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/email_code_signup_ceiling.rs"
  - "services/authentication_service/src/service/user/email_code_signup_ceiling.rs"
  - "services/authentication_service/src/service/user/email_code_signup_ceiling/test.rs"
  - "services/authentication_service/src/service/user/mod.rs"
severity: user-facing
source: written
---

# fix(auth): cap new email-code sign-ups across the service

[#668](https://github.com/macro-inc/macro-internal/pull/668).

## Symptom

A client sending each `POST /login/passwordless` request with a new address
from a new client IP made one account, and sent one code mail, per request,
with nothing to slow it down.

## Root cause

The handler makes the account in its `UserDoesNotExist` branch, before any code
is redeemed. Its only limit was keyed per address
(`middleware/rate_limit/passwordless.rs`), and a client that never repeats an
address is never limited.

## Fix

Before making an account, the handler counts the new address in one
service-wide Redis hash of per-minute buckets (`macro_redis::incr::incr_in_sliding_windows`)
and answers 429 while the trailing 5-minute or 60-minute count runs above 10 or
35. Refused requests count, so a burst keeps it shut until it stops. Addresses
FusionAuth knows never reach the counter; a counter error admits.

## How it was found

Unusual account creation, measured against normal sign-up traffic.

## Prevention

Unit tests in `email_code_signup_ceiling/test.rs` replay a 25-in-5-minutes
burst, the busiest normal hour, and four hours of bursts against a fake of
the counter; Redis tests pin the Lua script's windows, pruning, and concurrency.

## Prior art

- `postmortems/2026/2026-12-08-pr14896-recover-stranded-sign-ups-after-timeout-or-failed-deletion.md`:
  explains the only addresses with a Macro row but no FusionAuth user (aborted
  sign-ups, deleted accounts), the ones that now count as new.
- `postmortems/2026/2026-11-10-pr10245-enforce-the-signup-allowlist-in-develop-again.md`:
  signup policy, which still runs before the count.
- `postmortems/2026/2026-11-11-pr9909-make-sign-in-session-codes-single-use-and-keep.md`:
  per-code limits on sign-in session codes; none limits account creation.
