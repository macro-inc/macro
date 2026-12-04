---
pr: 2356
title: "fix(new-channels): notifications not marked as read from new channels"
date: 2026-04-02
area: "new-channels"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix(new-channels): notifications not marked as read from new channels

[#2356](https://github.com/macro-inc/macro/pull/2356), merged 2026-04-02.

## Symptom

Opening a channel in the new channel UI did not mark its notifications as read.

## Root cause

`NewChannelBlockAdapter.tsx` rendered the channel without a read marker wired to the global notification source.

## Fix

The adapter mounts `ChannelDebouncedNotificationReadMarker` with the open channel ID and global notification source. It uses a 500 ms debounce.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
