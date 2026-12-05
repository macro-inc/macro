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
source: enriched
---

# fix(ios): auth failures

[#5530](https://github.com/macro-inc/macro/pull/5530), merged 2026-08-10.

## Symptom

iOS single sign-on could silently fail and leave the user at the login screen.

## Root cause

The PR traces the primary failure to the native authentication plugin. The app also lacked visible error handling and retries when redeeming a session code.

## Fix

The app bumps its Tauri plugin dependency, retries session-code redemption up to three times, and shows a toast on sign-in failure. The auth path adds structured failure fields for the handoff.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
