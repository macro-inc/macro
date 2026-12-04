---
pr: 3908
title: "fix(ws/sync): websocket recconection and heartbeat issues"
date: 2026-06-10
area: "ws/sync"
crates: []
paths:
  - "js/app/packages/core/collab/engine.ts"
  - "js/app/packages/service-clients/service-sync/source.ts"
  - "js/app/packages/websocket/core/websocket.ts"
  - "js/app/packages/websocket/tests/websocket-heartbeat-repro.test.ts"
  - "js/app/packages/websocket/tests/websocket-reconnect-if-disconnected.test.ts"
  - "js/app/packages/websocket/tests/websocket-reconnect-repro.test.ts"
  - "rust/sync-service/src/durable_object.rs"
  - "rust/sync-service/src/websocket.rs"
severity: user-facing
source: enriched
---

# fix(ws/sync): websocket recconection and heartbeat issues

[#3908](https://github.com/macro-inc/macro/pull/3908), merged 2026-06-10.

## Symptom

A disconnected document-sync WebSocket could enter repeated rapid reconnect cycles or fail to resume.

## Root cause

The sync source used constant backoff and lacked a visibility-triggered recovery path. The generic WebSocket could treat an internal reconnect as a user-requested close or start overlapping connection attempts.

## Fix

`service-sync/source.ts` uses exponential backoff, buffers outgoing updates, retries an acknowledgement timeout, and reconnects on visibility changes. `websocket.ts` tracks pending connections and preserves automatic recovery across internal reconnects.

## How it was found

_not recorded_

## Prevention

The files `websocket-heartbeat-repro.test.ts`, `websocket-reconnect-if-disconnected.test.ts`, and `websocket-reconnect-repro.test.ts` under `js/app/packages/websocket/tests` add heartbeat and reconnection coverage.

## Prior art

- [#1190](https://github.com/macro-inc/macro/pull/1190): previously adjusted document-sync heartbeat startup and thresholds.
- [#1453](https://github.com/macro-inc/macro/pull/1453): addressed duplicate listeners in the shared WebSocket.
