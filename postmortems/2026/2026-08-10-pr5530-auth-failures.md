---
pr: 5530
title: "fix(ios): auth failures"
date: 2026-08-10
area: "ios"
crates:
  - "authentication_service"
  - "web"
paths:
  - "apps/web/package.json"
  - "apps/web/src/features/auth/Login.tsx"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/lib/core/auth/sso.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "services/authentication_service/src/api/login/sso.rs"
  - "services/authentication_service/src/api/oauth/oauth_redirect.rs"
  - "services/authentication_service/src/api/session/session_login.rs"
severity: user-facing
source: backfilled
---

# fix(ios): auth failures

[#5530](https://github.com/macro-inc/macro/pull/5530), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SSO authentication in the iOS app would sometimes silently fail, leaving the user on the login screen. The primary fix was to the tauri auth plugin (macro-inc/tauri-plugins#30); here we bump that dependency.

Additionally:

- Show a failure toast when the auth flow fails (previously all failures were silent; deliberate cancellation shows nothing)
- Retry session-code redemption up to 3x — codes are replayable server-side for 5 minutes, so transient network failures no longer kill the handoff
- Tag every failure branch in the handoff chain with a structured auth_handoff_failure = "<reason>" tracing field so failures are observable
- Delete dead core/auth/sso.ts, an unreferenced duplicate of the SSO flow

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
