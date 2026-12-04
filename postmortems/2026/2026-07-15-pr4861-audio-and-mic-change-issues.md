---
pr: 4861
title: "fix(calls): audio and mic change issues"
date: 2026-07-15
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/latest-async-request-queue.ts"
  - "apps/web/src/features/channel/Call/tests/latest-async-request-queue.test.ts"
severity: user-facing
source: backfilled
---

# fix(calls): audio and mic change issues

[#4861](https://github.com/macro-inc/macro/pull/4861), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Serialize LiveKit audio input and output device changes so rapid selections cannot race, while coalescing pending changes to the latest requested device.
- Ignore duplicate or stale room requests, update device state only after successful switches, and reapply noise suppression without cycling microphone mute state.
- Add Vitest coverage for queue serialization, request replacement and deduplication, error recovery, and stale-request handling.

## How it was found

_not recorded_

## Prevention

- Not run (not provided).

## Prior art

_not recorded_
