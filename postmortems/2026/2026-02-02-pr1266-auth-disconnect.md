---
pr: 1266
title: "fix(ai): auth disconnect"
date: 2026-02-02
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-auth/fetch.ts"
  - "js/app/packages/service-clients/service-cognition/websocket.ts"
  - "js/app/packages/service-clients/service-connection/websocket.ts"
  - "js/app/scripts/generate-jwt-from-secrets.ts"
severity: user-facing
source: enriched
---

# fix(ai): auth disconnect

[#1266](https://github.com/macro-inc/macro/pull/1266), merged 2026-02-02.

## Symptom

The cognition and connection WebSockets could fail to reauthenticate on reconnect.

## Root cause

`getMacroApiToken` in `service-auth/fetch.ts` reused a cached token promise. Cookie-auth reconnects also reused the token promise through `fetchToken`.

## Fix

Request a fresh API token in `getMacroApiToken`. In both WebSocket clients, clear the cached cookie token promise with `unsetTokenPromise()` before refreshing the token.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
