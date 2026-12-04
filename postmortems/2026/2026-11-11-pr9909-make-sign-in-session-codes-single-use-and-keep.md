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
source: enriched
---

# fix(auth): make sign-in session codes single-use and keep them out of traces

[#9909](https://github.com/macro-inc/macro/pull/9909), merged 2026-11-11.

## Symptom

Native and proxied sign-in codes could be accepted more than once, and sensitive sign-in values appeared in telemetry.

## Root cause

The session login path retrieved codes without consuming them atomically. Server and web telemetry recorded sensitive sign-in fields or URLs.

## Fix

Make session code consumption atomic in `macro_cache_client`, and preserve the original expiry if a provider refresh fails. Redact sign-in values in the authentication service, shared HTTP tracing, and web telemetry.

## How it was found

A concurrency test confirmed multiple successful redemptions of a single test code.

## Prevention

Add redemption and telemetry coverage in `macro_cache_client/src/auth/test.rs`, `authentication_service/src/api/session/session_login/test.rs`, and `lib/core/util/telemetryUrl.test.ts`.

## Prior art

None found.
