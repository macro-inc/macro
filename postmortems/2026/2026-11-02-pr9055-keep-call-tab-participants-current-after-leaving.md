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
source: enriched
---

# fix(calls): keep Call tab participants current after leaving

[#9055](https://github.com/macro-inc/macro/pull/9055), merged 2026-11-02.

## Symptom

After leaving a channel call, the Call tab could still say Call in progress and show the former participant list.

## Root cause

The tab read a cached call record without polling, and the successful leave path did not invalidate the record.

## Fix

The leave handler captures the call ID and refetches that record even without a mounted reader. `ChannelCallTab.tsx` uses a live record query that refetches on mount and polls every 15 seconds.

## How it was found

_not recorded_

## Prevention

`queries/call/call.test.ts` covers record refetch after leave and the live query behavior.

## Prior art

None found.
