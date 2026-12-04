---
pr: 9055
title: "fix(calls): keep Call tab participants current after leaving"
date: 2026-11-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/lib/queries/call/call.test.ts"
  - "apps/web/src/lib/queries/call/call.ts"
severity: user-facing
source: backfilled
---

# fix(calls): keep Call tab participants current after leaving

[#9055](https://github.com/macro-inc/macro/pull/9055), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

After leaving a channel call, the channel's Call tab still showed "Call in
progress" with the user listed as a participant. The empty state reads
participants from the cached call record, which has a 60s stale time, no
polling, and was never invalidated on leave, so it kept the membership from
when the user was in the call. Others leaving went unnoticed the same way.

## Fix

- `refetchLeftCallRecord` (`lib/queries/call/call.ts`): on a successful leave,
  invalidate that call's record with `refetchType: 'all'`, so it refetches
  even when no reader is mounted. The call id is read from the channel's
  active-call cache before that cache is invalidated.
- `useLiveCallRecordQuery`: same key and fetch as `useCallRecordQuery`, but
  refetches on mount and polls every 15s, matching the active-call query.
  Participant joins and leaves have no websocket event.
- `ChannelCallTab`'s join empty state uses the live query. Other record readers
  (call block, share) keep the 60s stale time.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/call/call.test.ts`

## Prior art

_not recorded_
