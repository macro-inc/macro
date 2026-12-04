---
pr: 657
title: "fix(ws): don't cleanup on close"
date: 2025-12-15
area: "ws"
crates: []
paths:
  - "js/app/packages/websocket/utils/until-event.ts"
  - "js/app/packages/websocket/utils/until-message.ts"
severity: user-facing
source: backfilled
---

# fix(ws): don't cleanup on close

[#657](https://github.com/macro-inc/macro/pull/657), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

race condition around connection when untilEvent and untilMessage being called immediately after creating a websocket.
We don't need to handle closing, socket should handle removing event listeners.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
