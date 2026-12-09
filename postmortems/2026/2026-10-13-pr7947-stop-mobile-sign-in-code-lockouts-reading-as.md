---
pr: 7947
title: "fix(auth): stop mobile sign-in code lockouts reading as \"Invalid code.\""
date: 2026-10-13
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/browser-test/README.md"
  - "apps/web/src/features/auth/browser-test/auth.browser.e2e.ts"
  - "apps/web/src/features/auth/browser-test/fixture.tsx"
  - "apps/web/src/features/auth/components/otp-input.tsx"
  - "apps/web/src/features/auth/context/auth-context.tsx"
  - "apps/web/src/features/auth/primitives/email-login.ts"
  - "apps/web/src/features/auth/queries/auth-requests.ts"
  - "apps/web/src/features/auth/tests/fake-auth-context.ts"
  - "apps/web/src/features/auth/views/auth-view.test.tsx"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: enriched
---

# fix(auth): stop mobile sign-in code lockouts reading as "Invalid code."

[#7947](https://github.com/macro-inc/macro/pull/7947), merged 2026-10-13.

## Symptom

On mobile signup, valid retries during a sign-in rate limit could show Invalid code. A rejected code could also remain available to resubmit.

## Root cause

The auth client mapped every non-success status to unauthorized, and auto-submit left rejected digits in the input for manual verification.

## Fix

`service-auth/client.ts` and `auth-requests.ts` distinguish rate limits from rejected codes. `email-login.ts` clears invalid digits, and `otp-input.tsx` restores focus so the user can retype.

## How it was found

A mobile session replay and authentication logs showed repeated rejected submissions and later HTTP 429 responses presented as invalid codes.

## Prevention

`auth.browser.e2e.ts` exercises correction after a delayed rejection. `auth-view.test.tsx` and `service-auth/client.test.ts` add coverage for code verification behavior and error mapping.

## Prior art

None found.
