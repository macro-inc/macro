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
source: enriched
---

# fix(ws): don't cleanup on close

[#657](https://github.com/macro-inc/macro/pull/657), merged 2025-12-15.

## Symptom

Waiting for an event or message immediately after creating a WebSocket could reject during a connection race.

## Root cause

`untilEvent` and `untilMessage` installed close listeners that rejected the wait when a close arrived before the requested event or matching message.

## Fix

`until-event.ts` and `until-message.ts` remove the explicit close rejection and rely on the socket for close-time cleanup. Each helper removes its own listener when the requested event or matching message is received.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
