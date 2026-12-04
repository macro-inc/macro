---
pr: 8278
title: "fix(auth): disable graphql cache on confirmed session expiry"
date: 2026-10-19
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/routes/Root.tsx"
  - "apps/web/src/routes/use-sync-login-cookie.test.ts"
  - "apps/web/src/routes/use-sync-login-cookie.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(auth): disable graphql cache on confirmed session expiry

[#8278](https://github.com/macro-inc/macro/pull/8278), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Why:
Expired sessions could retain normalized caching because the login sync ignored auth errors, even when a 401 confirmed the user was signed out.

What:
Handle definitive unauthorized responses before retained user identity, clear login hints, and dispose the GraphQL session through its existing gate. Preserve session state during loading and transient failures. Add regression coverage and document signed-out verification.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/routes/use-sync-login-cookie.test.ts`

## Prior art

_not recorded_
