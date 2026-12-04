---
pr: 12388
title: "fix(desktop): keep retrying the connection gateway socket after long outages"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-connection/websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-connection/websocket.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep retrying the connection gateway socket after long outages

[#12388](https://github.com/macro-inc/macro/pull/12388), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-46: Connection-gateway websocket stops reconnecting after an API outage longer than ~2 minutes

## Fix

The gateway socket used `withMaxRetries(20)` with a linear backoff, so it stopped retrying after about 105 s and never reconnected once the API came back. This removes the retry limit and caps the backoff at 30 s, so the socket keeps retrying through long outages like the Soup socket does.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-46/evidence/after-unit-test.log`: the same test passes; the socket retries through the outage and is open again within 90 s of the API returning.
- **Checks:** `just check`, `bun type-check` (apps/web), `bunx vitest run --project service-clients` (744 tests pass)

## Prior art

_not recorded_
