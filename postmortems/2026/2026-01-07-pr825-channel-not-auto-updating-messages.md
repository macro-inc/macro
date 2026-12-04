---
pr: 825
title: "fix(channel): channel not auto updating messages"
date: 2026-01-07
area: "channel"
crates: []
paths:
  - "js/app/packages/queries/channel/channel.ts"
severity: user-facing
source: enriched
---

# fix(channel): channel not auto updating messages

[#825](https://github.com/macro-inc/macro/pull/825), merged 2026-01-07.

## Symptom

Opening a channel block could show cached messages without fetching the latest messages.

## Root cause

`channelQueryOptions` in `js/app/packages/queries/channel/channel.ts` did not override the stale time, allowing cached results to remain fresh when the block mounted.

## Fix

`channelQueryOptions` sets `staleTime` to zero. This lets the query refetch on mount even when it has cached channel data.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
