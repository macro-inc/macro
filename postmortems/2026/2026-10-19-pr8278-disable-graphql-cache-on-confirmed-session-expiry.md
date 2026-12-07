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
source: enriched
---

# fix(auth): disable graphql cache on confirmed session expiry

[#8278](https://github.com/macro-inc/macro/pull/8278), merged 2026-10-19.

## Symptom

An expired session could retain its normalized GraphQL cache after an HTTP 401 confirmed sign-out.

## Root cause

The root login sync prioritized retained user identity and ignored the definitive unauthorized result.

## Fix

The root delegates to `use-sync-login-cookie.ts`, which handles confirmed 401s first, clears the login hint, and closes the cache through its existing gate. Loading and transient errors preserve session state.

## How it was found

_not recorded_

## Prevention

`routes/use-sync-login-cookie.test.ts` covers retained user data with an unauthorized result and transient failure handling.

## Prior art

- [#7923](https://github.com/macro-inc/macro/pull/7923): Introduced the GraphQL cache session gate.
