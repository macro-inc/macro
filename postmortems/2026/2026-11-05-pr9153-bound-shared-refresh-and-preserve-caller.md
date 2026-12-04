---
pr: 9153
title: "fix(auth): bound shared refresh and preserve caller cancellation"
date: 2026-11-05
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/auth/session-refresh.ts"
  - "apps/web/src/lib/core/util/fetchWithToken-tracing.test.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.spec.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(auth): bound shared refresh and preserve caller cancellation

[#9153](https://github.com/macro-inc/macro/pull/9153), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

On native iOS, after the app resumes from suspension, a `/jwt/refresh`
request can stay pending forever. Every 401 waits on the one shared refresh
promise, and proactive socket setup (`ensureFreshSession`) returns the same
promise, so the whole app hangs until relaunch: requests keep failing with
401 while no refresh ever completes. Transient refresh failures must also stay
retryable: GraphQL callers currently get the original 401 back, which reads as
a dead session.

Refs MACRO-4848

## Fix

The shared refresh in `core/auth/session-refresh.ts` now settles within 12
seconds, or as soon as the native network path drops, even if the native
bridge ignores the abort. Callers wait on it through a per-caller signal, so
cancelling one request does not cancel the refresh for the others.

```
401 retries ──── fetchToken(signal) ──┐
socket setup ─── ensureFreshSession ──┴─> one shared /jwt/refresh
                                           settles within 12 s:
                                           ok │ rejected (latched) │ timed out (retryable)
```

A timed-out refresh clears itself under the existing generation guard, so the
next 401 starts a fresh refresh and an old refresh can never clear one started
after a reset. Timeouts are transient and never latch `refreshUnavailable`;
only definitive rejections do, as before.

Suspension can pause the deadline timer while the wall clock moves on. When
the app becomes visible again, a pending refresh that started more than 12
seconds ago is expired immediately, so requests after a resume start a fresh
refresh instead of waiting out the old one.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/fetchWithToken-tracing.test.ts`
- `apps/web/src/lib/core/util/fetchWithToken.spec.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
