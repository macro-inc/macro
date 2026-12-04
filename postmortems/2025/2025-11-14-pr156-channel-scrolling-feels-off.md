---
pr: 156
title: "fix: channel scrolling feels off"
date: 2025-11-14
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: channel scrolling feels off

[#156](https://github.com/macro-inc/macro/pull/156), merged 2025-11-14.

## Symptom

Channel scrolling could reflect the transient position during the initial jump. The Jump to Latest control could also appear before that jump had finished.

## Root cause

`MessageList` in `js/app/packages/block-channel/component/MessageList/MessageList.tsx` initialized `isNearBottom` to false and processed virtual-list scroll events during positioning. It deferred scrolling to the last message or to a target index with a zero-delay timer.

## Fix

The two positioning branches call `scrollToIndex` directly. `MessageList` assumes it is near the bottom until the first scroll ends and suppresses scroll handling and Jump to Latest until then.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
