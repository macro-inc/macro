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
source: enriched
---

# fix(desktop): keep retrying the connection gateway socket after long outages

[#12388](https://github.com/macro-inc/macro/pull/12388), merged 2026-11-28.

## Symptom

The connection gateway WebSocket stopped reconnecting after an outage of about two minutes.

## Root cause

In `service-connection/websocket.ts`, the linear backoff ended after 20 retries.

## Fix

Remove the retry count cap and limit the backoff delay to 30 seconds. The gateway continues attempting to reconnect through longer outages.

## How it was found

A fake-timer test observed no new attempts after the simulated API returned.

## Prevention

Add the long-outage recovery case in `lib/service-clients/service-connection/websocket.test.ts`.

## Prior art

None found.
