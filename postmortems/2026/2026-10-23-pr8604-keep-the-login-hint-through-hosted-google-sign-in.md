---
pr: 8604
title: "fix(auth): keep the login hint through hosted Google sign-in on the web"
date: 2026-10-23
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
severity: user-facing
source: enriched
---

# fix(auth): keep the login hint through hosted Google sign-in on the web

[#8604](https://github.com/macro-inc/macro/pull/8604), merged 2026-10-23.

## Symptom

Hosted Google sign-in could return users to the sign-in page after successful OAuth on Safari and Firefox.

## Root cause

The identity probe required a JavaScript-visible login hint. The hosted callback set only HttpOnly cookies, leaving fresh profiles without the hint.

## Fix

Call `syncLoginStorage(true)` in `useSsoLogin` before the hosted redirect so the return load probes the new session. Keep the session-code flow on its existing path.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/auth/useSsoLogin.test.ts` asserts the hosted redirect sets the hint and session-code redemption does not.

## Prior art

- [#8349](https://github.com/macro-inc/macro/pull/8349): It introduced the login hint gate on identity checks.
