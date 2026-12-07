---
pr: 6839
title: "fix(channels): remove unread navigation section"
date: 2026-09-23
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailState.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): remove unread navigation section

[#6839](https://github.com/macro-inc/macro/pull/6839), merged 2026-09-23.

## Symptom

The Chat rail's All tab showed a separate Unread section alongside the normal channel groups.

## Root cause

The rail built and rendered unread channels as their own group and stored a separate expansion state.

## Fix

Remove the Unread group from `ChannelsRail.tsx`, the row builder and persisted rail state. Keep unread indicators on normal rows and update keyboard traversal to use Favorites, Channels and DMs.

## How it was found

_not recorded_

## Prevention

Adjust `channels-view-context.test.tsx` and `build-channel-rail-rows.test.ts` for the revised section structure.

## Prior art

None found.
