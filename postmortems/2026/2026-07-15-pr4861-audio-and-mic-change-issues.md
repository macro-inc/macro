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
source: enriched
---

# fix(calls): audio and mic change issues

[#4861](https://github.com/macro-inc/macro/pull/4861), merged 2026-07-15.

## Symptom

Quick changes to microphone or speaker selection during a call could race, leaving the active device out of sync with the selection.

## Root cause

The input and output switch handlers in `CallContext.tsx` could run concurrently without checking whether a queued request still belonged to the active room.

## Fix

Queue switches per device direction and keep only the latest pending request. Ignore stale rooms, update state after successful switches, and reapply noise suppression without toggling mute.

## How it was found

_not recorded_

## Prevention

`channel/Call/tests/latest-async-request-queue.test.ts` covers serialization, replacement, deduplication, error recovery, and stale requests.

## Prior art

None found.
