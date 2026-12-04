---
pr: 6348
title: "fix(web): recover expired Macro API token cache"
date: 2026-09-14
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/fetch.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/fetch.ts"
severity: user-facing
source: backfilled
---

# fix(web): recover expired Macro API token cache

[#6348](https://github.com/macro-inc/macro/pull/6348), merged 2026-09-14.

## Symptom

JWT `exp` is expressed in seconds.

In `client.ts`, `getExpiresAt()` stored `payload.exp` directly, while `getAccessToken()` compares it with `Date.now()` in milliseconds. That makes a freshly issued access token appear expired immediately and causes unnecessary refresh attempts.

In `fetch.ts`, `isExpired()` multiplied `exp` by 1000 but compared it against `Date.now() / 1000`, mixing milliseconds and seconds in the opposite direction. That lets an expired Macro API token appear valid far longer than intended.

Separately, `getMacroApiToken()` caches the in-flight request promise globally. If that promise rejects, it stays cached, so every later caller receives the same rejection. This is particularly visible when a backgrounded tab wakes and the connection-gateway websocket needs to reconnect.

## Root cause

_not recorded_

## Fix

Fix three auth-token lifecycle bugs that can leave a long-lived web tab unable to reconnect after token expiry or a token fetch failure:

- store persisted access-token expiry in milliseconds so a freshly issued token is not treated as expired immediately;
- compare Macro API JWT expiry against `Date.now()` in the same unit;
- evict a rejected `macroApiTokenPromise` so later callers can retry instead of re-awaiting the same rejection forever.

## How it was found

_not recorded_

## Prevention

Focused Vitest coverage for:

- unexpired-token reuse;
- expired-token refresh;
- malformed array-valued `exp` refresh;
- concurrent empty-cache request deduplication;
- concurrent expired-cache refresh deduplication;
- recovery after a rejected token request.

## Prior art

_not recorded_
