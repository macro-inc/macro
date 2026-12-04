---
pr: 9909
title: "fix(auth): make sign-in session codes single-use and keep them out of traces"
date: 2026-11-11
area: "auth"
crates:
  - "authentication_service"
  - "macro_cache_client"
  - "macro_tower_layers"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/analytics/analytics.ts"
  - "apps/web/src/lib/core/util/telemetryUrl.test.ts"
  - "apps/web/src/lib/core/util/telemetryUrl.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "crates/macro_cache_client/AGENTS.md"
  - "crates/macro_cache_client/Cargo.toml"
  - "crates/macro_cache_client/src/auth.rs"
  - "crates/macro_cache_client/src/auth/test.rs"
  - "crates/macro_tower_layers/src/lib.rs"
  - "crates/macro_tower_layers/src/test.rs"
  - "deny.toml"
  - "docs/agent-guide/login.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api.rs"
  - "services/authentication_service/src/api/oauth/oauth_redirect.rs"
  - "services/authentication_service/src/api/oauth/oauth_redirect/tests.rs"
  - "services/authentication_service/src/api/oauth/passwordless_callback.rs"
  - "services/authentication_service/src/api/session/session_login.rs"
  - "services/authentication_service/src/api/session/session_login/test.rs"
  - "services/authentication_service/src/api/trace_capture.rs"
severity: user-facing
source: backfilled
---

# fix(auth): make sign-in session codes single-use and keep them out of traces

[#9909](https://github.com/macro-inc/macro/pull/9909), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Native mobile, desktop and dev-proxy SSO sign-in hand off through a session
code: `/oauth/redirect` stores a refresh token under a random code, puts the
code on the redirect URL as `?token=`, and the app redeems it at
`/session/login/{session_code}`.

- Redemption was a plain Redis `GET`, so a code worked any number of times
  for its 5 minutes. A test firing 32 concurrent redemptions of one code
  got 32 successes.
- The code reached telemetry: `#[instrument(ret)]` on the redirect helpers
  recorded the URL with `token=`, `SessionCode` derived `Debug`, the
  redemption handler's span recorded `session_code`, the shared HTTP span's
  `url.path` recorded `/session/login/<code>`, the cache client's Redis
  errors named the key (which embeds the code), and on the web the fetch
  span and PostHog's `$current_url` kept it. Native routes by hash, so
  `?token=` sits in the hash there.

## Fix

```
take:     EVAL  GET k; PTTL k; DEL k      -> (refresh_token, remaining_ms) | nil
refresh:  ok    -> 200, code gone
          error -> SET k refresh_token NX PX remaining_ms; 500 (client retries)
replay:   nil   -> 400
```

The take is one Lua script, so concurrent requests yield one success.
Clients retry `sessionLogin` on 5xx, so a failed token refresh puts the code
back for the rest of its original lifetime instead of burning it; it never
outlives the first deadline and never overwrites a live key.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/telemetryUrl.test.ts`
- `services/authentication_service/src/api/oauth/oauth_redirect/tests.rs`

## Prior art

_not recorded_
