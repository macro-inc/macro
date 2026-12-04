---
pr: 8693
title: "fix(calls): open the record when the last participant leaves a channel call"
date: 2026-10-26
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
severity: user-facing
source: backfilled
---

# fix(calls): open the record when the last participant leaves a channel call

[#8693](https://github.com/macro-inc/macro/pull/8693), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Follow-up to #8305. On dev, leaving an inline channel call as the last participant stayed on Messages. The lifecycle disconnected from LiveKit before telling the server, so the `participant_left` webhook archived the call first and `DELETE /call/<channelId>` returned 404 without `callEnded`.

Task: MACRO-4053 (https://macro.com/app/task/01a16afe-5ff8-71e0-9848-e8f32e6bfab3)

## Fix

- Send the server leave before media teardown for explicit hangups, matching the meeting path. Native-end cleanup keeps its order, because a restored session can supersede it.
- Cover both orders in the lifecycle tests, and note the ordering in `apps/web/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts`

## Prior art

_not recorded_
