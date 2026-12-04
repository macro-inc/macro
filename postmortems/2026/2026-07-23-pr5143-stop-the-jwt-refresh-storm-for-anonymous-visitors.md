---
pr: 5143
title: "fix(auth): stop the jwt/refresh storm for anonymous visitors"
date: 2026-07-23
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/fetchWithToken.spec.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.ts"
  - "apps/web/src/lib/service-clients/service-connection/websocket.ts"
severity: user-facing
source: backfilled
---

# fix(auth): stop the jwt/refresh storm for anonymous visitors

[#5143](https://github.com/macro-inc/macro/pull/5143), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unauthenticated visitors on a public link fired ~15-20 doomed `POST /jwt/refresh` 400s per page view — every authenticated app-chrome query 401s and each independently re-fired a refresh, and the websocket reconnect loop kept re-triggering it. This caches the first unauthenticated refresh failure so later 401s short-circuit (cleared on login), and stops the websocket reconnect from clobbering that latch. Verified with a cookie-less dev viewer: refresh 400s drop from 5+ to exactly one and the doc still renders.

Heads up for a backend audit: the auth service sends `Set-Cookie` clearing the access token on a failed refresh that carried a cookie, so a doomed refresh must never be able to clear a real session that's racing a fresh login in another tab.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/fetchWithToken.spec.ts`

## Prior art

_not recorded_
