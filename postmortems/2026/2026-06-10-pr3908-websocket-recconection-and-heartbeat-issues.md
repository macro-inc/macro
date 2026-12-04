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
source: backfilled
---

# fix(ws/sync): websocket recconection and heartbeat issues

[#3908](https://github.com/macro-inc/macro/pull/3908), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- sync service websocket now uses exponential backoff instead of constant backoff. Ideally constant backoff would be more correct here, but since we have frequently encountered issues with fast failing recconect cycles, exponential backoff is safer.
- sync service websocket uses a buffer for message delivery. This might become obsolete once a teammate's changes make it in, since changes from the local wal should be flushed on recconect anyway.
- ack timeout bumped from 3s -> 5s. Give an update one retry attempt to be acknowledged before failing.
- recconect the sync service websocket on visibility changes if we were previously disconnected.
- **DO NOT** mark `closedByUser` for recconects. This could previously cause states were the websocket was connected, but messages sent to the websocket would not be delivered.
- Remove incremental snapshot broadcasts by the sync service. We previously broadcasted a new snapshot to all connected users every 5 seconds.
- Immediately acknowledge receipt of messages from the sync service, before broadcasting updates to other connected users.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/websocket/tests/websocket-heartbeat-repro.test.ts`
- `js/app/packages/websocket/tests/websocket-reconnect-if-disconnected.test.ts`
- `js/app/packages/websocket/tests/websocket-reconnect-repro.test.ts`

## Prior art

_not recorded_
