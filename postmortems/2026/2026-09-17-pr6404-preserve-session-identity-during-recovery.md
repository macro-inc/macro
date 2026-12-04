---
pr: 6404
title: "fix(calls): preserve session identity during recovery"
date: 2026-09-17
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/LivekitJsCallController.ts"
severity: user-facing
source: backfilled
---

# fix(calls): preserve session identity during recovery

[#6404](https://github.com/macro-inc/macro/pull/6404), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A late recovery after a terminal disconnect can restore the connected state without restoring the call or channel ID. This leaves audio enabled while the channel still shows “A call is active in this channel” with a Join button.

Restore the current room's call identity atomically with its connection state, and ignore events and delayed join/cleanup work from obsolete rooms. Duplicate joins reuse a room only when both the channel and call IDs match.

Validation:

- All 66 call tests pass, including five new regression cases that fail against the original implementation.
- Frontend TypeScript checking and `just check` pass. The latter reports an existing warning about the media-setup `.catch()` chain.
- Isolated Chrome verification with the actual banner and audio-sink components confirms that the banner hides and the audio element returns after recovery. Room events and the audio track were simulated; no real call was placed.

Addresses MACRO-3410. This fixes the reproduced state-handling failure mode; the original incident's event sequence has not been confirmed from production logs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
