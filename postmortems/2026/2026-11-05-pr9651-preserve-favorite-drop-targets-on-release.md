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
source: backfilled
---

# fix(channels): preserve favorite drop targets on release

[#9651](https://github.com/macro-inc/macro/pull/9651), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A scroll update between pointer release and mouse release could erase the active Favorites drop target. The drag preview appeared, but the reorder was discarded.

## Fix

- Retain pointer coordinates until the drag sensor finishes, while preserving existing cancellation behavior.
- Cover valid and outside drops with the real mouse sensor, including a scroll update during release.
- Document Favorites release behavior in the web and channel guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx`

## Prior art

_not recorded_
