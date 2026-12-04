---
pr: 646
title: "fix: channel active message callout timeout directly after scroll"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: channel active message callout timeout directly after scroll

[#646](https://github.com/macro-inc/macro/pull/646), merged 2025-12-15.

## Symptom

The highlight for a targeted channel message could stay active when jumping to it did not move the list.

## Root cause

In `block-channel/component/MessageList/MessageList.tsx`, the highlight timeout was scheduled by `onScrollEnd`. A no-op `scrollToIndex` emits no scroll-end event.

## Fix

The target handler schedules the timeout immediately after requesting the scroll. The highlight clears after `TARGET_MESSAGE_ACTIVE_TIME` even when the viewport is already at the target.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#533](https://github.com/macro-inc/macro/pull/533): Updated the same virtualized channel list's target-message scroll.
