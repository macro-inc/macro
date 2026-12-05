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
source: enriched
---

# fix(auth): stop the jwt/refresh storm for anonymous visitors

[#5143](https://github.com/macro-inc/macro/pull/5143), merged 2026-07-23.

## Symptom

Opening a public link anonymously generated repeated failing `/jwt/refresh` requests.

## Root cause

`fetchWithToken.ts` deduplicated an in-flight refresh but forgot the unauthenticated failure after it completed. Websocket reconnect could also reset the refresh state.

## Fix

`fetchWithToken.ts` caches unauthenticated refresh failures until a session change. The websocket reconnect path preserves that state, so later unauthorized responses short-circuit.

## How it was found

A cookie-free development session reproduced the refresh failures and still rendered the public document after the change.

## Prevention

`apps/web/src/lib/core/util/fetchWithToken.spec.ts` tests repeated unauthorized requests, a successful authenticated refresh and retry, and that successful refreshes do not latch future failures.

## Prior art

None found.
