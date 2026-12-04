---
pr: 1190
title: "fix(sync): change heartbeat config to be more lenient"
date: 2026-01-26
area: "sync"
crates: []
paths:
  - "js/app/packages/service-clients/service-sync/source.ts"
  - "js/app/packages/websocket/core/websocket-heartbeat-options.ts"
  - "js/app/packages/websocket/core/websocket.ts"
severity: user-facing
source: enriched
---

# fix(sync): change heartbeat config to be more lenient

[#1190](https://github.com/macro-inc/macro/pull/1190), merged 2026-01-26.

## Symptom

Markdown editing showed reconnecting states.

## Root cause

The sync socket started its heartbeat as soon as it opened, before initial document sync completed. It allowed one missed heartbeat with a one-second response timeout.

## Fix

`service-sync/source.ts` uses a three-second interval, a two-second timeout, and a two-miss limit. It disables automatic startup and calls `startHeartbeat()` after initial sync, using the new option in the reusable WebSocket.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
