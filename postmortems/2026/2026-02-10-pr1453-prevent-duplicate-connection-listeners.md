---
pr: 1453
title: "fix(ws): prevent duplicate connection listeners"
date: 2026-02-10
area: "ws"
crates: []
paths:
  - "js/app/packages/websocket/core/websocket.ts"
  - "js/app/packages/websocket/tests/websocket-heartbeat.test.ts"
severity: user-facing
source: enriched
---

# fix(ws): prevent duplicate connection listeners

[#1453](https://github.com/macro-inc/macro/pull/1453), merged 2026-02-10.

## Symptom

Scheduling a WebSocket reconnect twice could produce two retries.

## Root cause

`scheduleConnectionRetryIfNeeded` in `websocket/core/websocket.ts` could schedule a timer while an earlier timer was still pending.

## Fix

Cancel the existing retry before scheduling another. This leaves a single pending reconnect timer.

## How it was found

_not recorded_

## Prevention

`websocket/tests/websocket-heartbeat.test.ts` calls the scheduler twice and asserts that the retry callback fires once.

## Prior art

None found.
