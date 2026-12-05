---
pr: 12390
title: "fix(desktop): keep retrying the storage websocket after an API outage"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/websocket.ts"
severity: user-facing
source: enriched
---

# fix(desktop): keep retrying the storage websocket after an API outage

[#12390](https://github.com/macro-inc/macro/pull/12390), merged 2026-11-28.

## Symptom

The storage websocket stayed disconnected after an API outage of around 40 seconds while the device remained online.

## Root cause

The storage socket used a fixed retry budget of 20 attempts. Backend recovery alone did not fire the browser events that restarted it.

## Fix

In `service-storage/websocket.ts`, the reconnect policy removes the finite budget and uses exponential backoff. It continues trying until the API becomes available again.

## How it was found

A test reproduced a longer outage where the old socket never returned to Open.

## Prevention

`service-storage/websocket.test.ts` exercises recovery after 150 seconds of refused connections.

## Prior art

None found.
