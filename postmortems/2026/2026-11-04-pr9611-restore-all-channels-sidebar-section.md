---
pr: 9611
title: "fix(channels): restore all channels sidebar section"
date: 2026-11-04
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/build-channel-rail-rows.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): restore all channels sidebar section

[#9611](https://github.com/macro-inc/macro/pull/9611), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Joined public and private channels need a complete browse list alongside custom sections, without requiring sidebar search.

## Fix

- Restore All channels at the bottom of the redesigned sidebar by default, while preserving saved section order.
- Keep channels listed when they also belong to manual or smart sections.
- Restore full-height scrolling when All channels is last, with saved manual heights and the usual cap when another section follows.
- Preserve the original sidebar, mobile feed, section actions, and existing TanStack virtualization.
- Update sidebar guidance and regression coverage for membership, ordering, sizing, and row identity.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts`

## Prior art

_not recorded_
