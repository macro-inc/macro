---
pr: 9651
title: "fix(channels): preserve favorite drop targets on release"
date: 2026-11-05
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/ItemDragAndDrop.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): preserve favorite drop targets on release

[#9651](https://github.com/macro-inc/macro/pull/9651), merged 2026-11-05.

## Symptom

Dropping a channel favorite could discard the reorder even though the drag preview showed a valid destination.

## Root cause

`ItemDndProvider` cleared the last pointer coordinates on `pointerup`, before the mouse sensor completed on `mouseup`. A scroll update between them could erase the target.

## Fix

`ItemDragAndDrop.tsx` retains the pointer coordinates until the sensor completes and keeps the existing cancellation cleanup.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx` exercises valid and outside mouse drops, including a scroll during release.

## Prior art

None found.
