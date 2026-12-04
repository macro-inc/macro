---
pr: 10260
title: "fix(desktop): release stalled websocket channels instead of buffering forever"
date: 2026-11-11
area: "desktop"
crates:
  - "collaboration"
paths:
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): release stalled websocket channels instead of buffering forever

[#10260](https://github.com/macro-inc/macro/pull/10260), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Desktop app memory grew to several GB. Desktop runtime samples show the JS heap climbing steadily from about 400 MB to over 2 GB over a few hours of activity, regardless of how many views are open.

On desktop, every socket (gateway, GraphQL subscriptions, document sync) receives through a Tauri `Channel`. The Channel delivers in index order and holds every later message until a missing index arrives. When one message is lost (for example while the webview is suspended), it buffers all subsequent socket traffic for the rest of the session. `recover()` replays the missed messages but leaves the stalled Channel in place, and the Channel's own cleanup never runs because its end index is never reached.

## Fix

- When the socket closes, unregister the Channel's callback so its buffer can be collected.
- After `recover()` delivers messages the live Channel has not, give the Channel 5 seconds to catch up. If it hasn't, report `websocket.transport.failure` (`websocket.operation: channel_stall`) and reconnect, so upper layers resync.

Macro agent session: https://macro.com/app/agent/a2b88aa2-2caa-504e-90b7-19f940b40738

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/collaboration/src/websocket/platform/tauri-websocket.test.ts`

## Prior art

_not recorded_
